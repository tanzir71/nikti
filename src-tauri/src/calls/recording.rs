use super::*;
use std::{
    io::{Seek, SeekFrom, Write},
    sync::{Arc, Mutex},
};

struct Session {
    id: Uuid,
    company: Option<String>,
    kind: String,
    audio: Option<fs::File>,
    engine: Option<voice::Engine>,
    frames: usize,
    channels: usize,
    consent: String,
    native: bool,
    page: u64,
    loopback: Option<capture::Loopback>,
}
static ACTIVE: Mutex<Option<Session>> = Mutex::new(None);
// A reload invalidates the old input immediately. The archive recovery
// path can then close the unfinished WAV without reopening any device.
pub(crate) fn page_closed() {
    capture::invalidate();
}
fn current() -> Result<std::sync::MutexGuard<'static, Option<Session>>, String> {
    let mut slot = ACTIVE.lock().map_err(err)?;
    if slot.as_ref().is_some_and(|s| s.page != capture::page()) {
        slot.take();
    }
    Ok(slot)
}
pub(crate) fn active() -> bool {
    ACTIVE.try_lock().map_or(true, |lock| {
        lock.as_ref().is_some_and(|s| s.page == capture::page())
    })
}

#[tauri::command]
pub async fn call_begin(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    id: Uuid,
    consent: bool,
    record: bool,
    windows_loopback: Option<bool>,
) -> Result<(), String> {
    state.require_portfolio()?;
    if !consent || window.label() != "main" {
        return Err("Confirm recording rights or everyone’s consent before starting.".into());
    }
    let native = windows_loopback.unwrap_or(false);
    let page = capture::page();
    let workspace_id = state.database.active_workspace();
    let dir = folder(&state, id)?;
    let db = state.database.clone();
    let (company,kind,title,plan_hash):(Option<String>,String,String,Option<String>)=db.with_connection(|conn|conn.query_row(
        "SELECT company,kind,title,plan_hash FROM calls WHERE id=?1 AND status='planned' AND kind IN ('listen','copilot')",
        [id.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))).map_err(err)?;
    if native {
        if kind != "listen" || !record || !cfg!(windows) || !window.is_focused().map_err(err)? {
            return Err("Choose a supported source in the main window.".into());
        }
        let parent = window.clone();
        let approved=tauri::async_runtime::spawn_blocking(move||{
            parent.dialog().message(format!("Record all audio playing on your default Windows output device, including other apps and notifications?\n\nThe recording and transcript stay in your workspace. No screen or microphone input is captured.\n\nSession: {title}"))
            .title("Record system audio").parent(&parent)
            .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom("Record system audio".into(),"Cancel".into()))
            .blocking_show()
        }).await.map_err(err)?;
        if !approved {
            return Err("Recording cancelled.".into());
        }
    }
    tauri::async_runtime::spawn_blocking(move||{
        let mut slot=current()?;
        if slot.is_some(){return Err("Finish the current session first.".into());}
        if page!=capture::page() || workspace_id!=db.active_workspace(){return Err("The workspace changed. Start again.".into());}
        let channels=if kind=="listen"{1}else{2};
        let engine=if record {Some(voice::load(&workspace::root()?.join("models/voice"),channels)?)}else{None};
        let loopback=if native {Some(capture::Loopback::prepare(page)?)}else{None};
        if page!=capture::page(){return Err("The session was closed.".into());}
        fs::create_dir_all(&dir).map_err(err)?;
        let audio=if record{
            let mut file=fs::File::create_new(dir.join("audio.wav")).map_err(err)?;
            if let Err(e)=file.write_all(&voice::wav_header(0,channels as u16)){
                drop(file);
                let _=fs::remove_file(dir.join("audio.wav"));
                return Err(err(e));
            }
            Some(file)
        }else{None};
        let consent_id=db.with_connection(|conn|{
            let tx=conn.transaction()?;
            let changed=tx.execute("UPDATE calls SET status='questions',started_at=unixepoch(),consent_at=unixepoch(),recording=?2
                WHERE id=?1 AND kind=?3 AND status='planned' AND started_at IS NULL AND plan_hash IS ?4",
                params![id.to_string(),record,kind,plan_hash])?;
            if changed!=1 {return Err(rusqlite::Error::InvalidParameterName("The plan changed. Review it before starting.".into()));}
            if kind=="listen" && record{
                tx.execute("INSERT OR REPLACE INTO app_metadata(key,value) VALUES('listen_notice','true')",[])?;
            }
            let event=Uuid::new_v4().to_string();
            let detail=if native{"Windows system audio"}else if record{"Recording enabled"}else{"Typed notes only"};
            tx.execute("INSERT INTO call_events VALUES(?1,?2,?3,unixepoch(),?4)",params![event,id.to_string(),
                if kind=="listen"{"rights_confirmed"}else{"consent"},detail])?;
            tx.commit()?;Ok(event)
        });
        let consent=match consent_id{
            Ok(value)=>value,
            Err(e)=>{
                if let Some(file)=audio {drop(file);let _=fs::remove_file(dir.join("audio.wav"));}
                return Err(err(e));
            }
        };
        *slot=Some(Session{id,company,kind,audio,engine,frames:0,channels,consent,loopback,page,native});
        Ok(())
    }).await.map_err(err)?
}

fn save_turn(
    db: &crate::Database,
    s: &Session,
    speaker: &str,
    from: usize,
    to: usize,
    text: &str,
) -> Result<(), String> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let declined = s.kind != "listen" && guard::sensitive(text);
    let line = if declined {
        guard::DECLINE
    } else {
        text.trim()
    };
    db.with_connection(|conn| {
        let claim = if declined {
            None
        } else {
            claims::catch_turn(conn, s.company.as_deref(), line)?
        };
        let marker = declined.then_some("Declined · possible inside information");
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO call_turns(id,call_id,speaker,start_ms,end_ms,text,marker,claim)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                Uuid::new_v4().to_string(),
                s.id.to_string(),
                speaker,
                from,
                to,
                line,
                marker,
                claim.map(|c| c.to_string())
            ],
        )?;
        tx.execute(
            "INSERT INTO call_events VALUES(?1,?2,?3,unixepoch(),?4)",
            params![
                Uuid::new_v4().to_string(),
                s.id.to_string(),
                if declined { "decline" } else { "turn" },
                from.to_string()
            ],
        )?;
        tx.commit()
    })
    .map_err(err)
}

fn process(
    db: &crate::Database,
    s: &mut Session,
    pcm: &[i16],
    finish: bool,
) -> Result<usize, String> {
    let Some(engine) = &mut s.engine else {
        return Ok(0);
    };
    let turns = engine.transcribe(pcm, finish)?;
    for turn in &turns {
        let speaker = if turn.channel == 1 {
            "You"
        } else if s.kind == "listen" {
            "Speaker"
        } else {
            "Other party"
        };
        save_turn(db, s, speaker, turn.start_ms, turn.end_ms, &turn.text)?;
    }
    Ok(turns.len())
}

fn consume_device(
    db: &crate::Database,
    session: &mut Session,
    action: capture::Action,
) -> Result<(usize, f32), String> {
    let pcm = session
        .loopback
        .as_mut()
        .ok_or("No Windows capture for this session.")?
        .step(action)?;
    let count = pcm.len();
    if count == 0 {
        return Ok((0, 0.));
    }
    let power = pcm
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>()
        / count as f64;
    let level = (power.sqrt() / 32768.) as f32;
    append(db, session, pcm).map(|turns| (turns, level))
}

#[tauri::command]
pub async fn call_capture_step(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    action: capture::Action,
) -> Result<(usize, f32), String> {
    if window.label() != "main"
        || (action == capture::Action::Resume && !window.is_focused().map_err(err)?)
    {
        return Err("Return to the Listen screen to resume.".into());
    }
    let db = state.database.clone();
    tauri::async_runtime::spawn_blocking(move||{
        let mut slot=current()?;
        let session=slot.as_mut().filter(|s|s.id==id && s.native).ok_or("No Windows capture for this session.")?;
        match consume_device(&db,session,action) {
            Ok(result)=>Ok(result),
            Err(reason)=>{
                session.loopback.take();
                db.with_connection(|conn|conn.execute(
                    "INSERT INTO call_events VALUES(?1,?2,'warning',unixepoch(),'Windows audio capture stopped')",
                    params![Uuid::new_v4().to_string(),id.to_string()])).map_err(err)?;
                Err(reason)
            }
        }
    }).await.map_err(err)?
}

fn push(db: Arc<crate::Database>, id: Uuid, pcm: Vec<i16>) -> Result<usize, String> {
    let mut slot = current()?;
    let session = slot
        .as_mut()
        .filter(|s| s.id == id)
        .ok_or("There is no active recording for this call.")?;
    if session.native {
        return Err("The Windows stream is already attached to this call.".into());
    }
    append(&db, session, pcm)
}

fn append(db: &crate::Database, session: &mut Session, pcm: Vec<i16>) -> Result<usize, String> {
    let bytes = pcm.len() * 2;
    if bytes > 128_000
        || !pcm.len().is_multiple_of(session.channels)
        || (session.frames * session.channels * 2 + bytes) > u32::MAX as usize - 36
    {
        return Err("Invalid or oversized audio frame.".into());
    }
    let file = session
        .audio
        .as_mut()
        .ok_or("Audio recording is disabled.")?;
    file.write_all(&pcm.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>())
        .map_err(err)?;
    session.frames += pcm.len() / session.channels;
    process(db, session, &pcm, false)
}

#[tauri::command]
pub async fn call_audio(
    state: State<'_, AppState>,
    id: Uuid,
    pcm: Vec<i16>,
) -> Result<usize, String> {
    let db = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || push(db, id, pcm))
        .await
        .map_err(err)?
}

#[tauri::command]
pub fn call_note(
    state: State<'_, AppState>,
    id: Uuid,
    speaker: String,
    text: String,
) -> Result<(), String> {
    if text.len() > 8000
        || speaker.len() > 120
        || speaker.trim().is_empty()
        || text.trim().is_empty()
    {
        return Err("Enter a short note.".into());
    }
    let lock = current()?;
    let s = lock
        .as_ref()
        .filter(|s| s.id == id)
        .ok_or("No active call.")?;
    let from = if s.audio.is_some() {
        // The WAV clock excludes paused time.
        s.frames / (voice::SAMPLE_RATE / 1000)
    } else {
        state
            .database
            .with_connection(|db| {
                db.query_row(
                    "SELECT max(0,unixepoch()-started_at)*1000 FROM calls WHERE id=?1",
                    [id.to_string()],
                    |r| r.get(0),
                )
            })
            .map_err(err)?
    };
    save_turn(&state.database, s, speaker.trim(), from, from, &text)
}

#[tauri::command]
pub async fn call_end(state: State<'_, AppState>, id: Uuid) -> Result<(), String> {
    let dir = folder(&state, id)?;
    let db = state.database.clone();
    let relative = db
        .workspace_relative_path(&PathBuf::from("calls").join(id.to_string()))
        .map_err(err)?;
    tauri::async_runtime::spawn_blocking(move||{
        let mut slot=current()?;
        let s=slot.as_mut().filter(|s|s.id==id).ok_or("No active call.")?;
        if s.loopback.is_some() {
            let tail=consume_device(&db,s,capture::Action::Pause);
            s.loopback.take();
            if tail.is_err(){
                db.with_connection(|conn|conn.execute("INSERT INTO call_events VALUES(?1,?2,'warning',unixepoch(),'Final audio packet unavailable')",
                    params![Uuid::new_v4().to_string(),id.to_string()])).map_err(err)?;
            }
        }
        if process(&db,s,&[],true).is_err(){
            db.with_connection(|conn|conn.execute("INSERT INTO call_events VALUES(?1,?2,'warning',unixepoch(),'Last audio segment could not be transcribed')",
                params![Uuid::new_v4().to_string(),id.to_string()])).map_err(err)?;
        }
        archive(&db,s,&dir,&relative,false)?;
        *slot=None;
        Ok(())
    }).await.map_err(err)?
}

fn archive(
    db: &crate::Database,
    s: &mut Session,
    dir: &std::path::Path,
    relative: &std::path::Path,
    recovered: bool,
) -> Result<(), String> {
    let id = s.id;
    let audio_hash = if let Some(audio) = s.audio.as_mut() {
        audio.seek(SeekFrom::Start(0)).map_err(err)?;
        audio
            .write_all(&voice::wav_header(
                (s.frames * s.channels * 2) as u32,
                s.channels as u16,
            ))
            .map_err(err)?;
        audio.sync_all().map_err(err)?;
        Some(file_hash(&dir.join("audio.wav"))?)
    } else {
        None
    };
    let (title,thread,transcript)=db.with_connection(|conn|{
            let (title,thread):(String,Option<String>)=conn.query_row("SELECT title,thread_id FROM calls WHERE id=?1",
                [id.to_string()],|r|Ok((r.get(0)?,r.get(1)?)))?;
            let mut q=conn.prepare("SELECT start_ms,speaker,text FROM call_turns WHERE call_id=?1 ORDER BY start_ms,rowid")?;
            let lines=q.query_map([id.to_string()],|r|{
                let at=r.get::<_,i64>(0)?/1000;
                Ok(format!("{:02}:{:02}  {}  {}",at/60,at%60,r.get::<_,String>(1)?,r.get::<_,String>(2)?))
            })?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok((title,thread,lines.join("\n")))
        }).map_err(err)?;
    let digest = hash(transcript.as_bytes());
    fs::write(dir.join("transcript.txt"), transcript.as_bytes()).map_err(err)?;
    db.with_connection(|conn|{
            let tx=conn.transaction()?;
            tx.execute("UPDATE calls SET status='ended',ended_at=CASE WHEN ?2 THEN
                coalesce((SELECT max(at) FROM call_events WHERE call_id=?1),started_at) ELSE unixepoch() END,recording=0 WHERE id=?1",
                params![id.to_string(),recovered])?;
            tx.execute("INSERT INTO call_events VALUES(?1,?2,'ended',unixepoch(),?3)",
                params![Uuid::new_v4().to_string(),id.to_string(),digest])?;
            if recovered{
                tx.execute("INSERT INTO call_events VALUES(?1,?2,'recovered',unixepoch(),'Recovered completed turns after interruption')",
                    params![Uuid::new_v4().to_string(),id.to_string()])?;
            }
            if let Some(audio)=&audio_hash{
                tx.execute("INSERT INTO call_recordings VALUES(?1,?2,?3,?4,?5,?6)",params![id.to_string(),
                    relative.join("audio.wav").display().to_string(),audio,digest,s.consent,s.channels])?;
            }
            if !transcript.is_empty(){
                let doc=format!("call/{id}");
                tx.execute("INSERT INTO documents(id,source,company_id,relative_path,content_hash,indexed_at,page_count)
                    VALUES(?1,'local',?2,?3,?4,unixepoch(),0)",params![doc,s.company,relative.join("transcript.txt").display().to_string(),digest])?;
                tx.execute("INSERT INTO library_files(document_id,title,origin,collection) VALUES(?1,?2,'Call',?3)",
                    params![doc,title,if s.kind=="listen"{"transcript"}else{"call"}])?;
                tx.execute("INSERT INTO chunks(document_id,ordinal,text,page,bbox,section,token_count,content_hash)
                    VALUES(?1,0,?2,1,?3,'Transcript',?4,?5)",params![doc,transcript,
                    r#"{"x1":0,"y1":0,"x2":1,"y2":1}"#,transcript.split_whitespace().count(),digest])?;
                if let Some(company)=&s.company{
                    claims::index(&tx,&id.to_string(),company,&doc,&digest)?;
                    crate::ledger::refresh_tracking(&tx)?;
                }
                if let Some(thread)=thread{
                    tx.execute("INSERT INTO thread_documents VALUES(?1,?2,unixepoch())",params![thread,doc])?;
                }
            }
            tx.commit()
        }).map_err(err)?;
    Ok(())
}

// Recover persisted turns and complete the WAV header without reopening any
// input source. A restart never implies consent to a new capture.
pub(super) fn recover(db: &crate::Database) -> Result<(), String> {
    let slot = current()?;
    if slot.is_some() {
        return Ok(());
    }
    let sessions=db.with_connection(|conn|{
        let mut query=conn.prepare("SELECT c.id,c.company,c.kind,c.recording,e.id
            FROM calls c JOIN call_events e ON e.call_id=c.id AND e.kind IN ('consent','rights_confirmed')
            WHERE c.status='questions' AND c.ended_at IS NULL AND c.kind IN ('listen','copilot')")?;
        let rows=query.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,
            r.get::<_,String>(2)?,r.get::<_,bool>(3)?,r.get::<_,String>(4)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    }).map_err(err)?;
    for (key, company, kind, recording, consent) in sessions {
        let id = Uuid::parse_str(&key).map_err(err)?;
        let channels = if kind == "listen" { 1 } else { 2 };
        let relative = db
            .workspace_relative_path(&PathBuf::from("calls").join(id.to_string()))
            .map_err(err)?;
        let dir = workspace::root()?.join(&relative);
        fs::create_dir_all(&dir).map_err(err)?;
        let path = dir.join("audio.wav");
        let mut session = Session {
            id,
            company,
            kind,
            consent,
            channels,
            frames: 0,
            audio: None,
            engine: None,
            native: false,
            page: capture::page(),
            loopback: None,
        };
        if recording
            && path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() >= 44 && m.len() <= u64::from(u32::MAX))
        {
            let file = fs::OpenOptions::new().write(true).open(path).map_err(err)?;
            session.frames = (file.metadata().map_err(err)?.len() as usize - 44) / (channels * 2);
            session.audio = Some(file);
        }
        archive(db, &mut session, &dir, &relative, true)?;
    }
    Ok(())
}

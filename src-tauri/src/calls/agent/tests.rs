use super::*;
use crate::calls::{Question, insert};

fn fixture() -> (Connection, String, DateTime<FixedOffset>) {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE threads(id TEXT PRIMARY KEY);")
        .unwrap();
    db.execute_batch(include_str!("../../../migrations/0006_portfolio.sql"))
        .unwrap();
    let now = DateTime::parse_from_rfc3339("2026-01-05T09:00:00+00:00").unwrap();
    let plan = Plan {
        title: "Public filing".into(),
        company: None,
        thread_id: None,
        number: "+1 (202) 555-0126".into(),
        source: "Published contact".into(),
        analyst: String::new(),
        callback: "+12025550145".into(),
        jurisdiction: "US".into(),
        questions: vec![Question {
            text: "When was the report published?".into(),
            expected: "A date".into(),
            origin: "Analyst".into(),
            question_id: None,
        }],
    };
    let id = insert(&db, &plan, "agent", Some(now.timestamp())).unwrap();
    (db, id, now)
}

// Only test fixtures seed an approval. Never exposed to the webview.
fn approved(db: &Connection, id: &str) {
    db.execute("UPDATE calls SET status='approved' WHERE id=?1", [id])
        .unwrap();
    db.execute(
        "INSERT INTO call_approvals(call_id,plan_hash,approved_at,scheduled_at)
                SELECT id,plan_hash,scheduled_at-1,scheduled_at FROM calls WHERE id=?1",
        [id],
    )
    .unwrap();
}

pub(super) fn session() -> (Connection, Session) {
    let (mut db, id, now) = fixture();
    approved(&db, &id);
    let agent = Session::begin(&mut db, &id, now).unwrap();
    (db, agent)
}

fn disclose(agent: &mut Session, db: &mut Connection) {
    let opening = guard::opening(&agent.plan);
    assert_eq!(
        agent.receive(db, Input::Pickup).unwrap(),
        Action::Speak(opening)
    );
    assert!(agent.recording_permit().is_none());
    assert_eq!(
        agent.receive(db, Input::SpeechFinished).unwrap(),
        Action::Wait
    );
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn approval_is_bound_to_the_time_plan_and_single_attempt() {
    let (mut db, id, now) = fixture();
    assert!(Session::begin(&mut db, &id, now).is_err());
    approved(&db, &id);
    db.execute("UPDATE calls SET scheduled_at=scheduled_at+30", [])
        .unwrap();
    assert!(Session::begin(&mut db, &id, now).is_err());
    db.execute("UPDATE calls SET scheduled_at=scheduled_at-30", [])
        .unwrap();
    db.execute("UPDATE calls SET plan=plan||' '", []).unwrap();
    assert!(Session::begin(&mut db, &id, now).is_err());
    db.execute("UPDATE calls SET plan=rtrim(plan)", []).unwrap();
    assert!(Session::begin(&mut db, &id, now).is_ok());
    assert!(Session::begin(&mut db, &id, now).is_err());
}

#[test]
fn voicemail_and_time_limit_suppress_all_speech() {
    let (mut db, mut agent) = session();
    assert_eq!(
        agent.receive(&mut db, Input::Voicemail).unwrap(),
        Action::HangUp
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_events WHERE kind='disclosure'"
        ),
        0
    );
    let (mut db, mut agent) = session();
    disclose(&mut agent, &mut db);
    assert_eq!(
        agent
            .advance(&mut db, Input::Timer, Duration::from_secs(480))
            .unwrap(),
        Action::HangUp
    );
    assert!(agent.recording_permit().is_none());
}

#[test]
fn refusal_and_ambiguity_leave_no_recording_or_transcript() {
    for decision in [Decision::No, Decision::Unclear] {
        let (mut db, mut agent) = session();
        disclose(&mut agent, &mut db);
        assert_eq!(
            agent.receive(&mut db, Input::Consent(decision)).unwrap(),
            Action::Speak(OFFER.into())
        );
        agent.receive(&mut db, Input::SpeechFinished).unwrap();
        agent
            .receive(&mut db, Input::Consent(Decision::Yes))
            .unwrap();
        assert!(agent.recording_permit().is_none());
        agent.receive(&mut db, Input::SpeechFinished).unwrap();
        agent.receive(&mut db, Input::UnrecordedTurn).unwrap();
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM calls WHERE recording=1 OR consent_at IS NOT NULL"
            ),
            0
        );
        assert_eq!(count(&db, "SELECT count(*) FROM call_turns"), 0);
        assert_eq!(count(&db, "SELECT count(*) FROM call_recordings"), 0);
    }
}

#[test]
fn decline_records_the_moment_and_never_the_content() {
    let (mut db, mut agent) = session();
    disclose(&mut agent, &mut db);
    agent
        .receive(&mut db, Input::Consent(Decision::Yes))
        .unwrap();
    assert!(agent.recording_permit().is_some());
    agent.receive(&mut db, Input::SpeechFinished).unwrap();
    let action = agent
        .advance(
            &mut db,
            Input::Answer {
                start: Duration::from_secs(30),
                end: Duration::from_secs(33),
                text: "Between us, the pending deal is tomorrow.",
                flagged: false,
            },
            Duration::from_secs(34),
        )
        .unwrap();
    assert_eq!(action, Action::Speak(guard::DECLINE.into()));
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_events WHERE kind='decline' AND detail='30000'"
        ),
        1
    );
    assert_eq!(count(&db, "SELECT count(*) FROM claim_sources_person"), 0);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_turns WHERE text LIKE '%tomorrow%'"
        ),
        0
    );
}

#[test]
fn a_recorded_answer_is_a_statement_from_a_person() {
    let (mut db, mut agent) = session();
    disclose(&mut agent, &mut db);
    agent
        .receive(&mut db, Input::Consent(Decision::Yes))
        .unwrap();
    agent.receive(&mut db, Input::SpeechFinished).unwrap();
    agent
        .advance(
            &mut db,
            Input::Answer {
                start: Duration::from_secs(30),
                end: Duration::from_secs(33),
                text: "On 1 January.",
                flagged: false,
            },
            Duration::from_secs(34),
        )
        .unwrap();
    assert_eq!(count(&db,"SELECT count(*) FROM claim_sources_person p JOIN call_turns t ON p.turn_id=t.id
        WHERE p.verdict='unverified' AND p.answer='On 1 January.' AND t.start_ms=30000 AND t.end_ms=33000"),1);
}

#[test]
fn opt_out_cancels_another_approval_despite_different_number_formatting() {
    let (mut db, mut agent) = session();
    let mut plan = agent.plan.clone();
    plan.number = "+12025550126".into();
    let other = insert(&db, &plan, "agent", Some(10)).unwrap();
    approved(&db, &other);
    assert_eq!(
        agent.receive(&mut db, Input::OptOut).unwrap(),
        Action::ConfirmAndHangUp(CONFIRM)
    );
    let rows = restrictions::list(&db).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].number, plan.number);
    assert!(restrictions::check_schedule(&db, &plan).is_err());
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_approvals WHERE attempt_at IS NULL"
        ),
        0
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM calls WHERE status='planned' AND scheduled_at IS NULL"
        ),
        1
    );
}

struct FixedVoice;
impl crate::voice::Speech for FixedVoice {
    fn render(&self, line: &str) -> Result<Vec<i16>, String> {
        let code = if line.starts_with("Hello, this is an automated assistant") {
            1
        } else {
            2
        };
        let mut sound = vec![code; media::FRAME];
        sound.extend([3; media::FRAME]);
        Ok(sound)
    }
}

#[test]
fn the_prompt_bank_requires_approval_and_rechecks_the_plan_before_dial() {
    let (mut db, id, now) = fixture();
    assert!(media::Prepared::render(&db, &id, &FixedVoice).is_err());
    approved(&db, &id);
    let script = media::Prepared::render(&db, &id, &FixedVoice).unwrap();
    // Even an independently reapproved revision cannot use stale audio.
    let new: String = db
        .query_row(
            "SELECT json_set(plan,'$.title','Revised') FROM calls WHERE id=?1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    let hash = super::super::hash(new.as_bytes());
    db.execute(
        "UPDATE calls SET plan=?2,plan_hash=?3 WHERE id=?1",
        rusqlite::params![id, new, hash],
    )
    .unwrap();
    db.execute(
        "UPDATE call_approvals SET plan_hash=?2 WHERE call_id=?1",
        rusqlite::params![id, hash],
    )
    .unwrap();
    assert!(media::Media::begin(&mut db, script, now).is_err());
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_approvals WHERE attempt_at IS NOT NULL"
        ),
        0
    );
}

#[test]
fn disclosure_is_the_first_audio_and_barge_in_restarts_it() {
    let (mut db, id, now) = fixture();
    approved(&db, &id);
    let script = media::Prepared::render(&db, &id, &FixedVoice).unwrap();
    let mut audio = media::Media::begin(&mut db, script, now).unwrap();
    let mut frame = [42i16; media::FRAME];
    assert_eq!(audio.output(&mut frame), media::Frame::Quiet);
    assert!(frame.iter().all(|v| *v == 0));
    let action = audio.session.receive(&mut db, Input::Pickup).unwrap();
    audio.apply(&action).unwrap();
    assert_eq!(audio.output(&mut frame), media::Frame::Speaking);
    assert!(frame.iter().all(|v| *v == 1));
    audio.playback.interrupt();
    assert_eq!(audio.output(&mut frame), media::Frame::Quiet);
    assert!(frame.iter().all(|v| *v == 0));
    assert!(audio.permit().is_none());
    audio.playback.resume();
    assert_eq!(audio.output(&mut frame), media::Frame::Speaking);
    assert!(frame.iter().all(|v| *v == 1));
    assert_eq!(audio.output(&mut frame), media::Frame::Last);
    assert!(frame.iter().all(|v| *v == 3));
    assert!(audio.permit().is_none());
}

#[test]
fn timing_belongs_to_a_complete_spoken_reply() {
    let (mut db, mut agent) = session();
    disclose(&mut agent, &mut db);
    agent
        .receive(&mut db, Input::Consent(Decision::Yes))
        .unwrap();
    agent.speech_start = Some(Duration::from_secs(1));
    agent
        .advance(&mut db, Input::SpeechFinished, Duration::from_secs(3))
        .unwrap();
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_turns WHERE speaker='Agent' AND start_ms=1000 AND end_ms=3000"
        ),
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_events WHERE kind='reply_timing'"
        ),
        0
    );
    agent
        .advance(
            &mut db,
            Input::Answer {
                start: Duration::from_secs(4),
                end: Duration::from_secs(5),
                text: "January",
                flagged: false,
            },
            Duration::from_secs(6),
        )
        .unwrap();
    let reply = media::Reply {
        end: Duration::from_secs(5),
        recognized: Duration::from_millis(5500),
        queued: Duration::from_secs(6),
    };
    assert!(reply.measure(Duration::from_secs(5)).is_none());
    agent.speech_start = Some(Duration::from_millis(6100));
    agent.reply = Some(reply);
    agent
        .advance(&mut db, Input::SpeechFinished, Duration::from_secs(8))
        .unwrap();
    assert_eq!(count(&db,"SELECT count(*) FROM call_events WHERE kind='reply_timing'
      AND json_extract(detail,'$.hearing')=0.5 AND json_extract(detail,'$.thinking')=0.5 AND json_extract(detail,'$.speaking')=0.1"),1);
}

#[test]
fn withdrawal_ends_capture_without_an_answer_or_a_number_block() {
    for input in [
        Input::WithdrawConsent,
        Input::Answer {
            start: Duration::from_secs(4),
            end: Duration::from_secs(5),
            text: "Please, don't record me.",
            flagged: false,
        },
    ] {
        let (mut db, mut agent) = session();
        disclose(&mut agent, &mut db);
        agent
            .receive(&mut db, Input::Consent(Decision::Yes))
            .unwrap();
        agent.receive(&mut db, Input::SpeechFinished).unwrap();
        assert!(agent.recording_permit().is_some());
        assert_eq!(
            agent
                .advance(&mut db, input, Duration::from_secs(6))
                .unwrap(),
            Action::HangUp
        );
        assert!(agent.recording_permit().is_none());
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM calls WHERE status='ended' AND recording=0"
            ),
            1
        );
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM call_events WHERE kind='consent_withdrawn'"
            ),
            1
        );
        assert_eq!(count(&db, "SELECT count(*) FROM call_turns"), 0);
        assert_eq!(count(&db, "SELECT count(*) FROM do_not_call"), 0);
    }
}

#[test]
fn opt_out_also_blocks_when_the_speaker_withdraws_consent() {
    let (mut db, mut agent) = session();
    disclose(&mut agent, &mut db);
    agent
        .receive(&mut db, Input::Consent(Decision::Yes))
        .unwrap();
    agent.receive(&mut db, Input::SpeechFinished).unwrap();
    let input = Input::Answer {
        start: Duration::from_secs(2),
        end: Duration::from_secs(5),
        text: "Stop recording and do not call me again.",
        flagged: false,
    };
    assert_eq!(
        agent
            .advance(&mut db, input, Duration::from_secs(6))
            .unwrap(),
        Action::ConfirmAndHangUp(CONFIRM)
    );
    assert!(agent.recording_permit().is_none());
    assert_eq!(count(&db, "SELECT count(*) FROM do_not_call"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM call_turns"), 0);
}

#[test]
fn unrecorded_decline_has_an_event_and_no_transcript() {
    let (mut db, mut agent) = session();
    disclose(&mut agent, &mut db);
    agent
        .receive(&mut db, Input::Consent(Decision::No))
        .unwrap();
    agent.receive(&mut db, Input::SpeechFinished).unwrap();
    agent
        .receive(&mut db, Input::Consent(Decision::Yes))
        .unwrap();
    agent.receive(&mut db, Input::SpeechFinished).unwrap();
    let input = Input::Protected {
        start: Duration::from_secs(5),
    };
    assert_eq!(
        agent
            .advance(&mut db, input, Duration::from_secs(8))
            .unwrap(),
        Action::Speak(guard::DECLINE.to_owned())
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM call_events WHERE kind='decline' AND detail='5000'"
        ),
        1
    );
    assert_eq!(count(&db, "SELECT count(*) FROM call_turns"), 0);
    assert!(agent.recording_permit().is_none());
}

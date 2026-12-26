//! Prepared audio for one approved plan. All synthesizer work is done before
//! consuming the single dial attempt. Only the policy can select a line.
use super::{Action, CONFIRM, GOODBYE, OFFER, Plan, err, guard};
use crate::voice::{SAMPLE_RATE, Segment, Speech, TurnDetection, VoiceDetection};
use rusqlite::Connection;
use std::collections::HashMap;

pub(in crate::calls) const FRAME: usize = SAMPLE_RATE / 50; // 20 ms
const MAX_SAMPLES: usize = SAMPLE_RATE * guard::LIMIT_SECONDS as usize;
const CHANGED: &str = "The approved call plan changed. Prepare its audio again.";

// References come from the immutable script bank, never text supplied by
// a caller, a transcription or an IPC command.
pub(in crate::calls) struct Prepared {
    pub(in crate::calls) id: String,
    pub(in crate::calls) hash: String,
    bank: HashMap<String, Vec<i16>>,
}

#[cfg(test)]
impl Prepared {
    pub(in crate::calls) fn render(
        db: &Connection,
        id: &str,
        speaker: &impl Speech,
    ) -> Result<Self, String> {
        Script::read(db, id)?.render(speaker)
    }
}
struct Script {
    id: String,
    hash: String,
    plan: Plan,
}
impl Script {
    fn read(db: &Connection, id: &str) -> Result<Self, String> {
        let (encoded,expected):(String,String)=db.query_row(
            "SELECT c.plan,c.plan_hash FROM calls c JOIN call_approvals a ON a.call_id=c.id
             WHERE c.id=?1 AND c.kind='agent' AND c.status='approved' AND a.attempt_at IS NULL
             AND c.started_at IS NULL AND a.plan_hash=c.plan_hash AND a.scheduled_at=c.scheduled_at",
            [id],|r| Ok((r.get(0)?,r.get(1)?))).map_err(|_|CHANGED)?;
        let hash = super::super::hash(encoded.as_bytes());
        if hash != expected {
            return Err(CHANGED.into());
        }
        let plan: Plan = serde_json::from_str(&encoded).map_err(err)?;
        if plan.questions.is_empty()
            || plan.questions.len() > 100
            || plan
                .questions
                .iter()
                .any(|q| q.text.trim().is_empty() || guard::sensitive(&q.text))
            || guard::number(&plan.callback).is_none()
            || guard::number(&plan.number).is_none()
        {
            return Err("Review the contact and public questions.".into());
        }
        Ok(Self {
            id: id.to_owned(),
            hash,
            plan,
        })
    }
    fn render(self, speaker: &impl Speech) -> Result<Prepared, String> {
        let Self { id, hash, plan } = self;
        let opening = guard::opening(&plan);
        let mut bank = HashMap::new();
        let mut total = 0usize;
        for line in [opening.as_str(), OFFER, guard::DECLINE, GOODBYE, CONFIRM]
            .into_iter()
            .chain(plan.questions.iter().map(|q| q.text.as_str()))
        {
            if bank.contains_key(line) {
                continue;
            }
            let audio = speaker.render(line)?;
            total = total.saturating_add(audio.len());
            if audio.is_empty() || !audio.iter().any(|s| *s != 0) || total > MAX_SAMPLES {
                return Err("Missing or excessive voice output. Shorten the call plan.".into());
            }
            bank.insert(line.to_owned(), audio);
        }
        Ok(Prepared { id, hash, bank })
    }
}

#[derive(Default)]
pub(in crate::calls) struct Playout {
    bank: HashMap<String, Vec<i16>>,
    line: Option<String>,
    cursor: usize,
    hang_up: bool,
    interrupted: bool,
}

#[derive(Debug, PartialEq)]
pub(in crate::calls) enum Frame {
    Quiet,
    Speaking,
    Last,
    Disconnect,
}

impl Playout {
    pub(in crate::calls) fn new(script: Prepared) -> Self {
        Self {
            bank: script.bank,
            ..Default::default()
        }
    }
    pub(in crate::calls) fn apply(&mut self, action: &Action) -> Result<(), String> {
        let (line, hang_up) = match action {
            Action::Wait => return Ok(()),
            Action::Speak(text) => (Some(text.clone()), false),
            Action::ConfirmAndHangUp(text) => (Some((*text).to_owned()), true),
            Action::HangUp | Action::Manual => (None, false),
        };
        self.clear();
        if line.as_ref().is_some_and(|s| !self.bank.contains_key(s)) {
            return Err(CHANGED.into());
        }
        self.line = line;
        self.hang_up = hang_up;
        Ok(())
    }
    pub(in crate::calls) fn clear(&mut self) {
        self.line = None;
        self.cursor = 0;
        self.hang_up = false;
        self.interrupted = false;
    }
    pub(in crate::calls) fn queued(&self) -> bool {
        self.line.is_some()
    }

    // A remote talker always has priority. On interruption, a mandatory
    // disclosure or refusal must start from the beginning after the turn.
    pub(in crate::calls) fn interrupt(&mut self) -> bool {
        if self.interrupted || !self.queued() {
            return false;
        }
        self.interrupted = true;
        self.cursor = 0;
        true
    }
    pub(in crate::calls) fn resume(&mut self) {
        self.interrupted = false;
    }
    pub(in crate::calls) fn frame(&mut self, out: &mut [i16; FRAME]) -> Frame {
        out.fill(0);
        let Some(line) = self.line.as_ref() else {
            return Frame::Quiet;
        };
        if self.interrupted {
            return Frame::Quiet;
        }
        let audio = &self.bank[line];
        let n = FRAME.min(audio.len() - self.cursor);
        out[..n].copy_from_slice(&audio[self.cursor..self.cursor + n]);
        self.cursor += n;
        if self.cursor < audio.len() {
            return Frame::Speaking;
        }
        let terminal = self.hang_up;
        self.clear();
        if terminal {
            Frame::Disconnect
        } else {
            Frame::Last
        }
    }
}

// Silero determines whether speech is active. Only run the end-of-turn
// model at a silence boundary. Keep unfinished context in memory and never
// infer a positive consent response from a pause.
#[derive(Default)]
pub(in crate::calls) struct Turns {
    pending: Option<Segment>,
    quiet_samples: usize,
}
impl Turns {
    pub(in crate::calls) fn receive(
        &mut self,
        vad: &mut dyn VoiceDetection,
        end: &mut dyn TurnDetection,
        input: &[i16; FRAME],
        playback: &mut Playout,
    ) -> Result<Option<Segment>, String> {
        let pcm = input.map(|s| s as f32 / 32768.);
        let parts = vad.accept(&pcm, false);
        let active = vad.detected();
        if active || !parts.is_empty() {
            playback.interrupt();
            self.quiet_samples = 0;
        }
        let boundary = !parts.is_empty();
        for part in parts {
            if let Some(buffer) = &mut self.pending {
                let offset = part
                    .start
                    .checked_sub(buffer.start)
                    .ok_or("The voice clock changed.")?;
                if offset.saturating_add(part.samples.len()) > SAMPLE_RATE * 45 {
                    return Err("The speaker turn is too long. Hand the call back.".into());
                }
                if offset > buffer.samples.len() {
                    buffer.samples.resize(offset, 0.);
                }
                let overlap = (buffer.samples.len() - offset).min(part.samples.len());
                buffer.samples.extend_from_slice(&part.samples[overlap..]);
            } else {
                self.pending = Some(part);
            }
        }
        if active {
            return Ok(None);
        }
        if let Some(segment) = &self.pending {
            self.quiet_samples += FRAME;
            if (boundary && end.end(&segment.samples)?) || self.quiet_samples >= SAMPLE_RATE * 2 {
                self.quiet_samples = 0;
                return Ok(self.pending.take());
            }
        } else if !boundary {
            self.quiet_samples += FRAME;
            // Release a false VAD start for which no segment was emitted.
            if self.quiet_samples >= SAMPLE_RATE / 2 {
                playback.resume();
            }
        }
        Ok(None)
    }
    pub(in crate::calls) fn reset(&mut self) {
        if let Some(pending) = self.pending.as_mut() {
            pending.samples.fill(0.);
        }
        self.pending = None;
        self.quiet_samples = 0;
    }
}

// Decide what may leave the temporary audio buffer before transcription.
// No text or samples are carried by a control input.
enum Route {
    Handle(super::Input<'static>),
    Transcribe,
    Resume,
}
fn route(
    session: &super::Session,
    start: std::time::Duration,
    control: crate::voice::controls::Control,
) -> Route {
    use super::{Decision, Input, Phase};
    use crate::voice::controls::Control;
    if control == Control::OptOut {
        return Route::Handle(Input::OptOut);
    }
    if control == Control::Withdraw && session.consent.is_some() {
        return Route::Handle(Input::WithdrawConsent);
    }
    // In particular, a "yes" starting during the disclosure cannot count.
    if start < session.last {
        return Route::Resume;
    }
    match session.phase {
        Phase::Consent | Phase::UnrecordedConsent => Route::Handle(Input::Consent(match control {
            Control::Yes => Decision::Yes,
            Control::No | Control::Withdraw => Decision::No,
            _ => Decision::Unclear,
        })),
        Phase::Waiting(_) if control == Control::Private => {
            Route::Handle(Input::Protected { start })
        }
        Phase::Waiting(_) if session.consent.is_none() => Route::Handle(Input::UnrecordedTurn),
        Phase::Waiting(_) if session.recording_permit().is_some() => Route::Transcribe,
        _ => Route::Resume,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Reply {
    pub(super) end: std::time::Duration,
    pub(super) recognized: std::time::Duration,
    pub(super) queued: std::time::Duration,
}
impl Reply {
    pub(super) fn measure(self, first_frame: std::time::Duration) -> Option<serde_json::Value> {
        // All timestamps are monotonic offsets from the same call. A missing
        // or inconsistent clock is not an instantaneous reply.
        Some(serde_json::json!({
            "hearing":self.recognized.checked_sub(self.end)?.as_secs_f64(),
            "thinking":self.queued.checked_sub(self.recognized)?.as_secs_f64(),
            "speaking":first_frame.checked_sub(self.queued)?.as_secs_f64(),
        }))
    }
}

pub(in crate::calls) struct Media {
    pub(super) session: super::Session,
    pub(super) playback: Playout,
    turns: Turns,
    muted: bool,
    awaiting_delivery: bool,
    media_start: Option<std::time::Duration>,
}

impl Media {
    pub(in crate::calls) fn begin(
        db: &mut Connection,
        script: Prepared,
        now: chrono::DateTime<chrono::FixedOffset>,
    ) -> Result<Self, String> {
        let session = super::Session::begin_prepared(db, &script.id, now, &script.hash)?;
        Ok(Self {
            session,
            playback: Playout::new(script),
            turns: Turns::default(),
            muted: false,
            awaiting_delivery: false,
            media_start: None,
        })
    }
    pub(in crate::calls) fn deadline(&self) -> std::time::Instant {
        self.session.deadline()
    }
    pub(in crate::calls) fn permit(&self) -> Option<&str> {
        self.session.recording_permit()
    }
    pub(in crate::calls) fn mute(&mut self, on: bool) {
        self.muted = on;
    }

    // Consume at most one 20 ms frame. A terminal frame may contain the
    // opt-out confirmation. A hard deadline always sends silence instead.
    pub(in crate::calls) fn output(&mut self, frame: &mut [i16; FRAME]) -> Frame {
        frame.fill(0);
        if std::time::Instant::now() >= self.deadline() {
            self.playback.clear();
            return Frame::Disconnect;
        }
        if self.muted || self.awaiting_delivery {
            return Frame::Quiet;
        }
        let state = self.playback.frame(frame);
        if matches!(state, Frame::Speaking | Frame::Last) && self.session.speech_start.is_none() {
            self.session.speech_start = Some(self.session.began.elapsed());
        }
        self.awaiting_delivery = state == Frame::Last;
        state
    }

    pub(super) fn apply(&mut self, action: &Action) -> Result<(), String> {
        if !matches!(action, Action::Wait) {
            self.awaiting_delivery = false;
            self.playback.apply(action)?;
            self.turns.reset();
        }
        Ok(())
    }
    pub(in crate::calls) async fn handle(
        &mut self,
        state: &crate::AppState,
        input: super::Input<'_>,
    ) -> Result<Action, String> {
        // Only acknowledge the end of a line after the transport submitted
        // its last frame. Nothing on the page can synthesize this transition.
        if matches!(input, super::Input::SpeechFinished) {
            if !self.awaiting_delivery {
                return Err("The spoken line has not finished.".into());
            }
            self.awaiting_delivery = false;
        }
        let action = self.session.react(state, input).await?;
        self.apply(&action)?;
        Ok(action)
    }

    // Called with the decoded far-end channel, never the mixed call audio.
    // A barge-in interrupts playback even if the turn detector needs more
    // speech. The caller must disconnect on any error.
    async fn remote(
        &mut self,
        state: &crate::AppState,
        vad: &mut dyn VoiceDetection,
        end: &mut dyn TurnDetection,
        input: &[i16; FRAME],
        controls: &dyn crate::voice::controls::Recognizer,
        recognition: &dyn crate::voice::Transcription,
    ) -> Result<Action, String> {
        use super::Input;
        if std::time::Instant::now() >= self.deadline() {
            return self.handle(state, Input::Timer).await;
        }
        let epoch = *self.media_start.get_or_insert_with(|| {
            self.session
                .began
                .elapsed()
                .saturating_sub(std::time::Duration::from_millis(20))
        });
        let turn = self.turns.receive(vad, end, input, &mut self.playback)?;
        if self.playback.interrupted {
            self.session.speech_start = None;
            // An interrupted utterance does not describe normal reply time.
            self.session.reply = None;
        }
        let Some(mut turn) = turn else {
            return Ok(Action::Wait);
        };
        let start =
            epoch + std::time::Duration::from_secs_f64(turn.start as f64 / SAMPLE_RATE as f64);
        let decision = controls.classify(&turn.samples);
        let path = decision.map(|control| route(&self.session, start, control));
        if !matches!(path, Ok(Route::Transcribe)) {
            turn.samples.fill(0.);
        }
        match path? {
            Route::Handle(event) => return self.handle(state, event).await,
            Route::Resume => {
                self.playback.resume();
                return Ok(Action::Wait);
            }
            Route::Transcribe => {}
        }
        let end = (start
            + std::time::Duration::from_secs_f64(turn.samples.len() as f64 / SAMPLE_RATE as f64))
        .min(self.session.began.elapsed());
        if end < start || self.permit().is_none() {
            turn.samples.fill(0.);
            return Err("The audio is outside the permitted call interval.".into());
        }
        let result = recognition.text(&turn.samples);
        let recognized = self.session.began.elapsed();
        turn.samples.fill(0.);
        let text = result?;
        if text.trim().is_empty() {
            return Ok(Action::Wait);
        }
        let action = self
            .handle(
                state,
                Input::Answer {
                    start,
                    end,
                    text: &text,
                    flagged: false,
                },
            )
            .await?;
        if matches!(action, Action::Speak(_)) {
            self.session.reply = Some(Reply {
                end,
                recognized,
                queued: self.session.began.elapsed(),
            });
        }
        Ok(action)
    }
}

// The native worker owns these for a single call. No device, transport or
// IPC command is opened by preparing models or rendering a script.
#[cfg(feature = "agent-voice")]
pub(in crate::calls) struct Ready {
    line: crate::egress::sip::audit::Line,
    script: Prepared,
    voice: u32,
    input: LocalInput,
}
#[cfg(feature = "agent-voice")]
struct LocalInput {
    vad: Box<dyn VoiceDetection + Send>,
    recognition: Box<dyn crate::voice::Transcription + Send>,
    end: crate::voice::speaking::SmartTurn,
    controls: crate::voice::controls::Spotter,
}
#[cfg(feature = "agent-voice")]
pub(in crate::calls) struct Local {
    audit: crate::egress::sip::audit::Attempt,
    pub(in crate::calls) media: Media,
    input: LocalInput,
}
#[cfg(feature = "agent-voice")]
impl Ready {
    pub(in crate::calls) fn prepare(state: &crate::AppState, id: &str) -> Result<Self, String> {
        use crate::{
            calls::preview,
            voice::{self, controls, speaking},
        };
        state.require_primary_workspace()?;
        let count = preview::voices();
        if count == 0 {
            return Err("Install speaking and turn detection in Voice settings.".into());
        }
        let (plan, voice) = state
            .database
            .with_connection(|db| Ok((Script::read(db, id), preview::selected(db, count)?)))
            .map_err(err)?;
        let plan = plan?;
        let line = crate::egress::sip::audit::Line::selected()?;
        let dir = crate::workspace::root()?.join("models");
        let speaking = dir.join("agent-voice");
        // Release the database lock for all model and synthesis work.
        let script = plan.render(&speaking::Kokoro::load(&speaking, voice as i32)?)?;
        let controls = controls::Spotter::load(&dir.join("call-controls"))?;
        let end = speaking::SmartTurn::load(&speaking)?;
        let mut engine = voice::load(&dir.join("voice"), 1)?;
        let vad = engine
            .channels
            .pop()
            .ok_or("The call has no voice detector.")?;
        state.require_primary_workspace()?;
        Ok(Self {
            line,
            script,
            voice,
            input: LocalInput {
                vad,
                recognition: engine.recognition,
                end,
                controls,
            },
        })
    }

    // An approved plan is re-read in take_attempt. A change while preparing
    // the audio invalidates it without consuming the attempt.
    pub(in crate::calls) fn begin(
        self,
        state: &crate::AppState,
        now: chrono::DateTime<chrono::FixedOffset>,
    ) -> Result<Local, String> {
        use crate::calls::preview;
        state.require_primary_workspace()?;
        let count = preview::voices();
        let (media, audit) = self.line.call(|| {
            state
                .database
                .with_connection(|db| {
                    if count == 0 || preview::selected(db, count)? != self.voice {
                        return Ok(Err(
                            "The chosen voice changed. Prepare the call again.".to_owned()
                        ));
                    }
                    Ok(Media::begin(db, self.script, now))
                })
                .map_err(err)?
        })?;
        Ok(Local {
            audit,
            media,
            input: self.input,
        })
    }
}
#[cfg(feature = "agent-voice")]
impl Local {
    // The future carrier must call this before signalling and on its own
    // timer even when no remote audio arrives. Any error closes the line.
    pub(in crate::calls) fn check_connection(&self) -> Result<(), String> {
        if std::time::Instant::now() >= self.media.deadline() {
            return Err("Call time limit reached.".into());
        }
        self.audit.check()
    }

    pub(in crate::calls) async fn disconnected(
        mut self,
        state: &crate::AppState,
        sip_status: u16,
    ) -> Result<(), String> {
        // Stop the network clock before waiting on local storage.
        let log = self.audit.finish(sip_status);
        self.media.turns.reset();
        self.media.playback.clear();
        self.media.handle(state, super::Input::HangUp).await?;
        log
    }

    pub(in crate::calls) async fn receive(
        &mut self,
        state: &crate::AppState,
        frame: &[i16; FRAME],
    ) -> Result<Action, String> {
        let LocalInput {
            vad,
            end,
            controls,
            recognition,
        } = &mut self.input;
        self.media
            .remote(
                state,
                vad.as_mut(),
                end,
                frame,
                controls,
                recognition.as_ref(),
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::{Route, route};
    use crate::{
        calls::agent::{Decision, Input, Phase, tests::session},
        voice::controls::Control,
    };
    use std::time::Duration;

    #[test]
    fn only_consented_answers_may_reach_transcription() {
        let (_, mut call) = session();
        let at = Duration::from_secs(6);
        call.last = at;
        call.phase = Phase::Disclosure;
        assert!(matches!(route(&call, at, Control::Yes), Route::Resume));
        call.phase = Phase::Consent;
        assert!(matches!(
            route(&call, Duration::from_secs(5), Control::Yes),
            Route::Resume
        ));
        assert!(matches!(
            route(&call, at, Control::Yes),
            Route::Handle(Input::Consent(Decision::Yes))
        ));
        assert!(matches!(
            route(&call, at, Control::Unclear),
            Route::Handle(Input::Consent(Decision::Unclear))
        ));
        call.phase = Phase::Waiting(0);
        assert!(matches!(
            route(&call, at, Control::Yes),
            Route::Handle(Input::UnrecordedTurn)
        ));
        call.consent = Some("fixture".into());
        assert!(matches!(route(&call, at, Control::No), Route::Transcribe));
        assert!(matches!(
            route(&call, at, Control::Private),
            Route::Handle(Input::Protected { .. })
        ));
        assert!(matches!(
            route(&call, Duration::ZERO, Control::Withdraw),
            Route::Handle(Input::WithdrawConsent)
        ));
        assert!(matches!(
            route(&call, Duration::ZERO, Control::OptOut),
            Route::Handle(Input::OptOut)
        ));
    }
}

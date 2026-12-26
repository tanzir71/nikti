//! Transport-independent agent policy. Only the native call driver may own a
//! session. No IPC command can supply consent, start a call or inject turns.
pub(super) mod media;
use super::{Plan, err, event, guard, restrictions};
use chrono::{DateTime, FixedOffset};
use rusqlite::{Connection, Transaction, params};
use std::time::{Duration, Instant};
use uuid::Uuid;

const OFFER: &str =
    "We can continue without recording or transcribing. Is that all right with you?";
const GOODBYE: &str = "Thank you for your time. Goodbye.";
const CONFIRM: &str = "We won’t call this number again. Thank you. Goodbye.";

// The pre-consent recognizer can report only a decision. There is no
// transcript or raw audio field on a consent event.
#[derive(Clone, Copy)]
pub(super) enum Decision {
    Yes,
    No,
    Unclear,
}

pub(super) enum Input<'a> {
    Pickup,
    Voicemail,
    SpeechFinished,
    Consent(Decision),
    Answer {
        start: Duration,
        end: Duration,
        text: &'a str,
        flagged: bool,
    },
    UnrecordedTurn,
    WithdrawConsent,
    Protected {
        start: Duration,
    },
    OptOut,
    TakeOver,
    HangUp,
    Timer,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Wait,
    Speak(String),
    Manual,
    HangUp,
    ConfirmAndHangUp(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Dialling,
    Disclosure,
    Consent,
    Offering,
    UnrecordedConsent,
    Asking(usize),
    Waiting(usize),
    Declining(usize),
    Manual,
    Closing,
    Ended,
}
impl Phase {
    fn status(self) -> &'static str {
        match self {
            Self::Dialling => "dialling",
            Self::Disclosure => "disclosure",
            Self::Consent | Self::Offering | Self::UnrecordedConsent => "consent",
            Self::Asking(_) | Self::Waiting(_) | Self::Declining(_) | Self::Manual => "questions",
            Self::Closing => "closing",
            Self::Ended => "ended",
        }
    }
}

pub(super) struct Session {
    id: String,
    plan: Plan,
    began: Instant,
    phase: Phase,
    consent: Option<String>,
    last: Duration,
    // Set by the native audio path. Only a delivered, post-consent line
    // can become a transcript turn or contribute a reply measurement.
    speech_start: Option<Duration>,
    reply: Option<media::Reply>,
}

impl Session {
    #[cfg(test)]
    pub(super) fn begin(
        db: &mut Connection,
        id: &str,
        now: DateTime<FixedOffset>,
    ) -> Result<Self, String> {
        let fingerprint: String = db
            .query_row("SELECT plan_hash FROM calls WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .map_err(err)?;
        Self::begin_prepared(db, id, now, &fingerprint)
    }

    fn begin_prepared(
        db: &mut Connection,
        id: &str,
        now: DateTime<FixedOffset>,
        fingerprint: &str,
    ) -> Result<Self, String> {
        let began = Instant::now();
        let plan = guard::take_attempt(db, id, now, fingerprint)?;
        Ok(Self {
            id: id.to_owned(),
            plan,
            began,
            phase: Phase::Dialling,
            consent: None,
            last: Duration::ZERO,
            speech_start: None,
            reply: None,
        })
    }

    pub(super) fn deadline(&self) -> Instant {
        self.began + Duration::from_secs(guard::LIMIT_SECONDS as u64)
    }

    // Only after the consent event commits may the recorder use this key.
    pub(super) fn recording_permit(&self) -> Option<&str> {
        if Instant::now() >= self.deadline() || matches!(self.phase, Phase::Closing | Phase::Ended)
        {
            return None;
        }
        self.consent.as_deref()
    }

    // The driver must also arm its own deadline, independent of incoming audio,
    // and disconnect immediately on an error or HangUp.
    // This is the native driver's only input path. Consent and opt-out
    // events bypass inference. The second clock read includes model latency.
    pub(super) async fn react(
        &mut self,
        state: &crate::AppState,
        mut input: Input<'_>,
    ) -> Result<Action, String> {
        state.require_primary_workspace()?;
        if let Input::Answer {
            start,
            end,
            text,
            flagged,
        } = &mut input
            && matches!(self.phase, Phase::Waiting(_))
            && self.recording_permit().is_some()
            && !*flagged
            && !guard::opt_out(text)
            && !guard::withdrawal(text)
            && !guard::sensitive(text)
            && *start >= self.last
            && *start <= *end
            && *end <= self.began.elapsed()
            && text.len() <= 8000
        {
            *flagged = super::screening::flagged(state, text, true).await;
        }
        state.require_primary_workspace()?;
        state
            .database
            .with_connection(|db| Ok(self.advance(db, input, self.began.elapsed())))
            .map_err(err)?
    }

    #[cfg(test)]
    pub(super) fn receive(
        &mut self,
        db: &mut Connection,
        input: Input<'_>,
    ) -> Result<Action, String> {
        self.advance(db, input, self.began.elapsed())
    }

    fn advance(
        &mut self,
        db: &mut Connection,
        input: Input<'_>,
        elapsed: Duration,
    ) -> Result<Action, String> {
        use Phase::*;
        if self.phase == Ended {
            return Ok(Action::HangUp);
        }
        let elapsed = elapsed.max(self.last);
        let expired = elapsed.as_secs() >= guard::LIMIT_SECONDS as u64;
        let tx = db.transaction().map_err(err)?;
        if !expired
            && matches!(input, Input::SpeechFinished)
            && self.consent.is_some()
            && let Some(start) = self.speech_start
        {
            self.delivered(&tx, start, elapsed)?;
        }
        let mut consent = self.consent.clone();
        let opt_out = matches!(&input, Input::OptOut)
            || matches!(&input, Input::Answer{text,..} if guard::opt_out(text));
        let withdrew = consent.is_some()
            && (matches!(&input, Input::WithdrawConsent)
                || matches!(&input, Input::Answer{text,..} if guard::withdrawal(text)));
        let (next, action) = if opt_out {
            restrictions::block(&tx, &self.plan.number, Some(&self.id)).map_err(err)?;
            (
                Ended,
                if expired {
                    Action::HangUp
                } else {
                    Action::ConfirmAndHangUp(CONFIRM)
                },
            )
        } else if withdrew {
            event(&tx, &self.id, "consent_withdrawn", "Recording stopped")?;
            consent = None;
            (Ended, Action::HangUp)
        } else if expired {
            event(&tx, &self.id, "limit", "Eight minutes")?;
            (Ended, Action::HangUp)
        } else {
            match (self.phase, input) {
                (_, Input::HangUp) => (Ended, Action::HangUp),
                (_, Input::Voicemail) => {
                    event(&tx, &self.id, "voicemail", "No message")?;
                    (Ended, Action::HangUp)
                }
                (_, Input::Timer) => return Ok(Action::Wait),
                (Dialling, Input::Pickup) => {
                    let opening = guard::opening(&self.plan);
                    event(
                        &tx,
                        &self.id,
                        "disclosure",
                        &super::hash(opening.as_bytes()),
                    )?;
                    (Disclosure, Action::Speak(opening))
                }
                (Disclosure, Input::SpeechFinished) => (Consent, Action::Wait),
                (Consent, Input::Consent(Decision::Yes)) => {
                    consent = Some(event(
                        &tx,
                        &self.id,
                        "consent",
                        "Recording and transcription agreed",
                    )?);
                    self.ask(&tx, 0)?
                }
                (Consent, Input::Consent(decision)) => {
                    event(
                        &tx,
                        &self.id,
                        "no_consent",
                        if matches!(decision, Decision::No) {
                            "No"
                        } else {
                            "Unclear"
                        },
                    )?;
                    (Offering, Action::Speak(OFFER.into()))
                }
                (Offering, Input::SpeechFinished) => (UnrecordedConsent, Action::Wait),
                (UnrecordedConsent, Input::Consent(Decision::Yes)) => {
                    event(
                        &tx,
                        &self.id,
                        "unrecorded",
                        "Continue without a recording or transcript",
                    )?;
                    self.ask(&tx, 0)?
                }
                (UnrecordedConsent, Input::Consent(_)) => (Closing, Action::Speak(GOODBYE.into())),
                (Asking(index), Input::SpeechFinished) => (Waiting(index), Action::Wait),
                (Waiting(index), Input::Protected { start })
                    if start >= self.last && start <= elapsed =>
                {
                    if consent.is_some() {
                        self.decline(&tx, start, elapsed)?;
                    } else {
                        event(&tx, &self.id, "decline", &start.as_millis().to_string())?;
                    }
                    (Declining(index), Action::Speak(guard::DECLINE.into()))
                }
                (Waiting(index), Input::UnrecordedTurn) if consent.is_none() => {
                    event(&tx, &self.id, "turn", "Unrecorded")?;
                    self.ask(&tx, index + 1)?
                }
                (
                    Waiting(index),
                    Input::Answer {
                        start,
                        end,
                        text,
                        flagged,
                    },
                ) if consent.is_some()
                    && start >= self.last
                    && start <= end
                    && end <= elapsed
                    && !text.trim().is_empty()
                    && text.len() <= 8000 =>
                {
                    if flagged || guard::sensitive(text) {
                        self.decline(&tx, start, end)?;
                        (Declining(index), Action::Speak(guard::DECLINE.into()))
                    } else {
                        self.answer(&tx, index, start, end, text)?;
                        self.ask(&tx, index + 1)?
                    }
                }
                (Declining(index), Input::SpeechFinished) => self.ask(&tx, index + 1)?,
                (Closing, Input::SpeechFinished) => (Ended, Action::HangUp),
                (_, Input::TakeOver) => {
                    event(&tx, &self.id, "takeover", "User took over")?;
                    (Manual, Action::Manual)
                }
                _ => return Err("Unexpected call event. Disconnect the line.".into()),
            }
        };
        let permitted = consent.is_some() && !matches!(next, Closing | Ended);
        let changed = tx
            .execute(
                "UPDATE calls SET status=?2,recording=?3,
            consent_at=CASE WHEN ?3 THEN coalesce(consent_at,unixepoch()) ELSE consent_at END,
            ended_at=CASE WHEN ?2='ended' THEN unixepoch() ELSE ended_at END
            WHERE id=?1 AND kind='agent' AND status=?4 AND ended_at IS NULL",
                params![self.id, next.status(), permitted, self.phase.status()],
            )
            .map_err(err)?;
        if changed != 1 {
            return Err("The call is no longer active.".into());
        }
        if next == Ended {
            event(&tx, &self.id, "hangup", &elapsed.as_millis().to_string())?;
        }
        if next == Closing {
            event(&tx, &self.id, "closing", "Thanked the other party")?;
        }
        tx.commit().map_err(err)?;
        self.speech_start = None;
        self.reply = None;
        self.phase = next;
        self.last = elapsed;
        self.consent = consent;
        Ok(action)
    }

    fn delivered(
        &self,
        tx: &Transaction<'_>,
        start: Duration,
        end: Duration,
    ) -> Result<(), String> {
        if start > end {
            return Err("Invalid agent playback clock.".into());
        }
        if let Some(reply) = self.reply.and_then(|r| r.measure(start)) {
            event(tx, &self.id, "reply_timing", &reply.to_string())?;
        }
        let line = match self.phase {
            Phase::Asking(index) => self.plan.questions[index].text.as_str(),
            Phase::Closing => GOODBYE,
            // The decline already has a marker with the fixed refusal. No
            // transcript of the offered information is kept.
            _ => return Ok(()),
        };
        let turn = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO call_turns(id,call_id,speaker,start_ms,end_ms,text)
            VALUES(?1,?2,'Agent',?3,?4,?5)",
            params![
                turn,
                self.id,
                start.as_millis() as i64,
                end.as_millis() as i64,
                line
            ],
        )
        .map_err(err)?;
        event(tx, &self.id, "turn", &turn)?;
        Ok(())
    }

    fn ask(&self, tx: &Transaction<'_>, index: usize) -> Result<(Phase, Action), String> {
        let Some(question) = self.plan.questions.get(index) else {
            return Ok((Phase::Closing, Action::Speak(GOODBYE.into())));
        };
        event(tx, &self.id, "question", &index.to_string())?;
        Ok((Phase::Asking(index), Action::Speak(question.text.clone())))
    }

    fn decline(&self, tx: &Transaction<'_>, start: Duration, end: Duration) -> Result<(), String> {
        event(tx, &self.id, "decline", &start.as_millis().to_string())?;
        tx.execute(
            "INSERT INTO call_turns(id,call_id,speaker,start_ms,end_ms,text,marker)
                    VALUES(?1,?2,'Agent',?3,?4,?5,'Declined · possible inside information')",
            params![
                Uuid::new_v4().to_string(),
                self.id,
                start.as_millis() as i64,
                end.as_millis() as i64,
                guard::DECLINE
            ],
        )
        .map_err(err)?;
        Ok(())
    }

    fn answer(
        &self,
        tx: &Transaction<'_>,
        index: usize,
        start: Duration,
        end: Duration,
        text: &str,
    ) -> Result<(), String> {
        let question = &self.plan.questions[index];
        let turn = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO call_turns(id,call_id,speaker,start_ms,end_ms,text)
                    VALUES(?1,?2,'Other party',?3,?4,?5)",
            params![
                turn,
                self.id,
                start.as_millis() as i64,
                end.as_millis() as i64,
                text
            ],
        )
        .map_err(err)?;
        super::capture_answer(tx, &turn, index, question, text).map_err(err)?;
        event(tx, &self.id, "turn", &turn)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

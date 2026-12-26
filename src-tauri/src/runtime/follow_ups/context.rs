use std::collections::BTreeMap;

use uuid::Uuid;

use crate::{
    contracts::{Artifact, ThreadMessage, TurnOutcome},
    index::database::Database,
    opendata::FetchReport,
    runtime::{run::PersistedRunStep, terminal::TerminalBlock},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AnchorKind {
    Answer,
    Gap,
    General,
    Error,
    Terminal,
    Skill,
    Document,
    RunStep,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Subject {
    pub entities: Vec<EntitySubject>,
    pub metrics: Vec<String>,
    pub periods: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EntitySubject {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub(super) struct TurnContext {
    pub anchor_id: String,
    pub thread_id: Option<Uuid>,
    pub kind: AnchorKind,
    pub subject: Subject,
    pub verified_cards: usize,
    pub terminal_rows: usize,
    pub failed: bool,
    pub is_revision: bool,
}

impl TurnContext {
    pub fn message(message: &ThreadMessage) -> Self {
        let grounding = message.grounding.as_ref();
        let subject = grounding.map_or_else(Subject::default, |answer| {
            let mut entities = BTreeMap::<String, (String, usize)>::new();
            let mut metrics = BTreeMap::<String, usize>::new();
            let mut periods = BTreeMap::<String, (i64, usize)>::new();
            for card in &answer.cards {
                let Some(key) = &card.series_key else {
                    continue;
                };
                let entity = entities
                    .entry(key.entity_id.clone())
                    .or_insert_with(|| (key.entity_name.clone(), 0));
                entity.1 += 1;
                *metrics.entry(key.metric.clone()).or_default() += 1;
                let period = periods
                    .entry(key.period.clone())
                    .or_insert((key.period_ordinal, 0));
                period.1 += 1;
            }
            let mut entities = entities.into_iter().collect::<Vec<_>>();
            entities.sort_by(|left, right| right.1.1.cmp(&left.1.1).then(left.0.cmp(&right.0)));
            let mut metrics = metrics.into_iter().collect::<Vec<_>>();
            metrics.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
            let mut periods = periods.into_iter().collect::<Vec<_>>();
            periods.sort_by(|left, right| left.1.0.cmp(&right.1.0).then(left.0.cmp(&right.0)));
            Subject {
                entities: entities
                    .into_iter()
                    .map(|(id, (name, _))| EntitySubject { id, name })
                    .collect(),
                metrics: metrics.into_iter().map(|(metric, _)| metric).collect(),
                periods: periods.into_iter().map(|(period, _)| period).collect(),
            }
        });
        // Failure is typed in ThreadState::TurnOutcome after completion. Never
        // infer it from prose: answers may legitimately discuss errors.
        let failed = false;
        let verified_cards = grounding.map_or(0, |answer| {
            answer
                .cards
                .iter()
                .filter(|card| card.citation.is_some())
                .count()
        });
        let kind = if failed {
            AnchorKind::Error
        } else if grounding.is_some_and(|answer| !answer.cards.is_empty()) {
            AnchorKind::Answer
        } else {
            AnchorKind::General
        };
        Self {
            anchor_id: message.id.to_string(),
            thread_id: Some(message.thread_id),
            kind,
            subject,
            verified_cards,
            terminal_rows: 0,
            failed,
            is_revision: false,
        }
    }

    pub fn fill_from_thread_state(&mut self, database: &Database) {
        let Some(thread_id) = self.thread_id else {
            return;
        };
        let Ok(state) = crate::runtime::thread_state::current(database, thread_id) else {
            return;
        };
        let subject = crate::runtime::thread_state::effective_subject(&state);
        if self.subject.entities.is_empty() {
            self.subject.entities = subject
                .entities
                .into_iter()
                .map(|slot| EntitySubject {
                    id: slot.value.id.unwrap_or_else(|| slot.value.name.clone()),
                    name: slot.value.name,
                })
                .collect();
        }
        if self.subject.metrics.is_empty() {
            self.subject.metrics = subject.metrics.into_iter().map(|slot| slot.value).collect();
        }
        if self.subject.periods.is_empty() {
            self.subject.periods = subject.periods.into_iter().map(|slot| slot.value).collect();
        }
        if let Some(last) = state.turns.last() {
            self.failed = matches!(last.outcome, TurnOutcome::Error);
            self.kind = match last.outcome {
                TurnOutcome::Answered { .. } => AnchorKind::Answer,
                TurnOutcome::Gap => AnchorKind::Gap,
                TurnOutcome::General | TurnOutcome::Clarified => AnchorKind::General,
                TurnOutcome::Error | TurnOutcome::Cancelled => AnchorKind::Error,
            };
        }
    }

    pub fn terminal(thread_id: Uuid, block: &TerminalBlock) -> Self {
        Self {
            anchor_id: block.id.to_string(),
            thread_id: Some(thread_id),
            kind: AnchorKind::Terminal,
            subject: Subject::default(),
            verified_cards: block.citations.len(),
            terminal_rows: block.output.rows.len(),
            failed: false,
            is_revision: false,
        }
    }

    pub fn gap(message: &ThreadMessage, report: &FetchReport) -> Self {
        let mut context = Self::message(message);
        context.kind = AnchorKind::Gap;
        if context.subject.entities.is_empty() {
            context.subject.entities = report
                .frame
                .entities
                .iter()
                .map(|name| EntitySubject {
                    id: name.clone(),
                    name: name.clone(),
                })
                .collect();
        }
        if context.subject.metrics.is_empty() {
            context.subject.metrics = report
                .frame
                .metrics
                .iter()
                .filter_map(|metric| {
                    serde_json::to_value(metric)
                        .ok()?
                        .as_str()
                        .map(str::to_owned)
                })
                .collect();
        }
        if context.subject.periods.is_empty() {
            context.subject.periods = report.frame.periods.clone();
        }
        context
    }

    pub fn skill(artifact: &Artifact) -> Self {
        Self::artifact(artifact, AnchorKind::Skill, false)
    }

    pub fn document(artifact: &Artifact, is_revision: bool) -> Self {
        Self::artifact(artifact, AnchorKind::Document, is_revision)
    }

    fn artifact(artifact: &Artifact, kind: AnchorKind, is_revision: bool) -> Self {
        let mut subject = Subject::default();
        for card in &artifact.dataset.provenance {
            let Some(key) = &card.series_key else {
                continue;
            };
            if !subject
                .entities
                .iter()
                .any(|entity| entity.id == key.entity_id)
            {
                subject.entities.push(EntitySubject {
                    id: key.entity_id.clone(),
                    name: key.entity_name.clone(),
                });
            }
            if !subject.metrics.contains(&key.metric) {
                subject.metrics.push(key.metric.clone());
            }
            if !subject.periods.contains(&key.period) {
                subject.periods.push(key.period.clone());
            }
        }
        Self {
            anchor_id: artifact.id.to_string(),
            thread_id: Some(artifact.thread_id),
            kind,
            subject,
            verified_cards: artifact.dataset.provenance.len(),
            terminal_rows: 0,
            failed: false,
            is_revision,
        }
    }

    pub fn run_step(thread_id: Option<Uuid>, step: &PersistedRunStep) -> Self {
        Self {
            anchor_id: step.id.to_string(),
            thread_id,
            kind: if step.error.is_some() {
                AnchorKind::Error
            } else {
                AnchorKind::RunStep
            },
            subject: Subject::default(),
            verified_cards: 0,
            terminal_rows: 0,
            failed: step.error.is_some(),
            is_revision: false,
        }
    }

    pub fn primary_entity(&self) -> Option<&EntitySubject> {
        self.subject.entities.first()
    }

    pub fn primary_metric(&self) -> Option<&str> {
        self.subject.metrics.first().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{ResponseContext, ThreadMessageRole};
    use chrono::Utc;

    #[test]
    fn financial_error_language_is_not_a_runtime_failure() {
        let message = ThreadMessage {
            id: Uuid::new_v4(),
            thread_id: Uuid::new_v4(),
            role: ThreadMessageRole::Assistant,
            content: "The audit errors were corrected in the filing.".into(),
            grounding: None,
            response_context: Some(ResponseContext {
                mode: crate::contracts::QuestionMode::General,
                discovery: None,
            }),
            follow_ups: Vec::new(),
            via_follow_up: false,
            created_at: Utc::now(),
        };
        let context = TurnContext::message(&message);
        assert!(!context.failed);
        assert_eq!(context.kind, AnchorKind::General);
    }
}

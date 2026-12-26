//! Cached playbooks read only the independent reference store. Never
//! substitute portfolio claims for an unavailable public observation.
use super::draft::Draft;
use crate::{Database, contracts::WorkspaceId, playbooks};
use serde_json::{Value, json};

pub(super) fn reference<'a>(
    db: &Database,
    reference: Option<&'a Database>,
) -> Option<&'a Database> {
    reference
        .filter(|other| db.active_workspace() != WorkspaceId::Sample && !std::ptr::eq(db, *other))
}

pub(super) fn periods(db: Option<&Database>) -> Vec<String> {
    db.and_then(|db| {
        db.with_connection(|conn| {
            let mut q = conn.prepare(
                "SELECT DISTINCT period FROM pack_observations ORDER BY period DESC LIMIT 120",
            )?;
            q.query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()
        })
        .ok()
    })
    .unwrap_or_default()
}

fn load(
    db: Option<&Database>,
    draft: &Draft,
    id: &str,
    period: Option<&str>,
) -> Result<(Vec<Value>, Vec<String>), String> {
    let db = db.ok_or("Public observations are unavailable in this workspace.")?;
    let input = draft
        .input
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if matches!(id, "concept_answer" | "facet_breakdown" | "concept_compare")
        && input.and_then(crate::concepts::get).is_none()
    {
        return Err("Choose an indicator for this playbook.".into());
    }
    if id == "regulation_lookup" && input.is_none() {
        return Err("Enter the regulation or provision to look up.".into());
    }
    let spec = playbooks::bind::playbook(id, input, period.map(|_| 120), false)?;
    let report = playbooks::execute(db, &spec)?;
    let mut rows = Vec::new();
    let mut missing = report.gaps;
    for answer in &report.answers {
        let (value, as_of) = if let Some(p) = period {
            let Some(point) = answer.points.iter().find(|v| v.period == p) else {
                missing.push(format!("No cached value for {} in {p}.", answer.label));
                continue;
            };
            (&point.value, p)
        } else {
            (&answer.value, answer.period.as_str())
        };
        rows.push(
            json!({"label":answer.label,"period":as_of,"value":value.display,"exact":value.exact,
            "unit":value.unit_label,"source":answer.source_line,"stale":answer.stale}),
        );
        if answer.stale {
            missing.push(format!(
                "The cached source for {} is out of date.",
                answer.label
            ));
        }
    }
    if report.answers.is_empty() {
        for card in &report.grounding.cards {
            if let Some(p) = period
                && !card.series_key.as_ref().is_some_and(|key| key.period == p)
            {
                continue;
            }
            rows.push(json!({"label":card.label, "period":card.series_key.as_ref().map(|k|&k.period),
                "value":card.summary,"source":card.citation.as_ref().map(|c|format!("{} · page {}",c.document_id,c.page))
                .unwrap_or_else(||report.title.clone())}));
        }
    }
    if rows.is_empty() && missing.is_empty() {
        missing.push("No matching source was found for this period.".into());
    }
    Ok((rows, missing))
}

pub(super) fn output(
    db: Option<&Database>,
    draft: &Draft,
    id: &str,
    period: Option<&str>,
) -> Value {
    let (rows, missing) = load(db, draft, id, period).unwrap_or_else(|error| (vec![], vec![error]));
    let gaps = missing
        .iter()
        .map(|q| json!({"company":draft.title,"question":q,"nearest":[]}))
        .collect::<Vec<_>>();
    let mut questions = draft.questions.clone();
    questions.extend(missing);
    json!({"title":draft.title,"period":period,"questions":questions,
        "answers":[],"differences":[],"publicRows":rows,"gaps":gaps,"notify":false,
        "uncertain":!gaps.is_empty(),"steps":[]})
}

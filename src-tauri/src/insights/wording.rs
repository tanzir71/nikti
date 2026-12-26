//! Optional, import-time excerpt selection. The deterministic insight is
//! committed first. A model can only point at a complete source sentence.
use crate::{
    AppState,
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::InferenceState,
        prompts,
    },
};
use rusqlite::{OptionalExtension, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

const SLOT: &str = "{figure}";

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Selection {
    sentence: String,
}

struct Passage {
    hash: String,
    page: i64,
    figure: String,
    original: String,
    text: String,
}

fn finish(ch: char) -> bool {
    matches!(ch, '.' | '?' | '!' | '。' | '؟')
}

fn bind(text: &str, figure: &str, template: &str) -> Option<String> {
    let template = template.trim();
    if template.len() > 420
        || template.matches(SLOT).count() != 1
        || template.chars().any(|c| c.is_numeric() || c.is_control())
        || !template.ends_with(finish)
        || template.chars().filter(|c| c.is_alphabetic()).count() < 10
    {
        return None;
    }
    let bound = template.replace(SLOT, figure);
    // Reject a verbatim fragment that could omit a qualifier or negation.
    let body = template.trim_end_matches(finish);
    if body.contains(finish) {
        return None;
    }
    let (i, original) = text.match_indices(&bound).next()?;
    let prefix = text[..i].trim_end();
    if !prefix.is_empty() && !prefix.ends_with(finish) {
        return None;
    }
    let tail = &text[i + bound.len()..];
    if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
        return None;
    }
    Some(original.to_owned())
}

pub(super) async fn refine(state: &AppState, id: &str) {
    let status = state.inference.status();
    if state.require_primary_workspace().is_err()
        || status.state != InferenceState::Ready
        || status.provider_tier.as_deref() != Some("local")
        || !(status.json_schema_available || status.tool_calling_available)
    {
        return;
    }
    let Ok(_permit) = state.inference_queue.try_acquire() else {
        return;
    };
    let Ok(Some(passage)) = state.database.with_connection(|db| {
        db.query_row(
            "SELECT f.content_hash,f.page,f.figure,f.sentence,c.text FROM file_insights f
            JOIN documents d ON d.id=f.document_id AND f.content_hash=d.content_hash
            JOIN chunks c ON c.document_id=f.document_id AND c.page=f.page
            WHERE f.document_id=?1 AND d.stale=0 AND f.page>0 AND f.figure IS NOT NULL
              AND f.magnitude='0' AND instr(c.text,f.sentence)>0 AND length(c.text)<=1600
              AND (c.extraction_method<>'ocr' OR c.ocr_confidence>=0.8)
            ORDER BY c.ordinal LIMIT 1",
            [id],
            |r| {
                Ok(Passage {
                    hash: r.get(0)?,
                    page: r.get(1)?,
                    figure: r.get(2)?,
                    original: r.get(3)?,
                    text: r.get(4)?,
                })
            },
        )
        .optional()
    }) else {
        return;
    };
    if passage.text.contains(SLOT) || passage.text.matches(&passage.figure).count() != 1 {
        return;
    }
    let prompt = prompts::for_site(CallSite::FileInsight);
    let messages = vec![
        ChatMessage {
            role: "system".into(),
            content: prompt.system.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: passage.text.replace(&passage.figure, SLOT),
        },
    ];
    let cancel = CancellationToken::new();
    let Ok(answer) = state
        .inference
        .execute_required_tool::<Selection>(
            &state.database,
            None,
            CallSite::FileInsight,
            DataClass::Confidential,
            messages,
            "select_file_sentence",
            "Copy one complete sentence containing the figure placeholder.",
            &cancel,
        )
        .await
    else {
        return;
    };
    let Some(sentence) = bind(&passage.text, &passage.figure, &answer.output.sentence) else {
        return;
    };
    if sentence == passage.original || state.require_primary_workspace().is_err() {
        return;
    }
    // A concurrent re-index or undo invalidates the suggestion. Never replace
    // the page, location, reported value or ranking calculated by the core.
    let _ = state.database.with_connection(|db| {
        db.execute(
            "UPDATE file_insights SET sentence=?1
         WHERE document_id=?2 AND content_hash=?3 AND page=?4 AND figure=?5 AND sentence=?6
           AND EXISTS(SELECT 1 FROM documents d JOIN chunks c ON c.document_id=d.id
             WHERE d.id=?2 AND d.content_hash=?3 AND d.stale=0 AND c.page=?4 AND instr(c.text,?1)>0
             AND (c.extraction_method<>'ocr' OR c.ocr_confidence>=0.8))",
            params![
                sentence,
                id,
                passage.hash,
                passage.page,
                passage.figure,
                passage.original
            ],
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposed_text_cannot_change_a_figure_or_drop_a_qualification() {
        let text = "Quarterly update. Revenue rose by 12.5%. More details follow.";
        assert_eq!(
            bind(text, "12.5%", "Revenue rose by {figure}.").as_deref(),
            Some("Revenue rose by 12.5%.")
        );
        assert!(bind(text, "12.5%", "Revenue rose by 12.5%.").is_none());
        assert!(bind(text, "12.5%", "Revenue fell by {figure}.").is_none());
        assert!(bind(text, "12.5%", "Revenue rose by {figure} in 2024.").is_none());
        assert!(
            bind(
                "Forecast revenue rose by 12.5%.",
                "12.5%",
                "revenue rose by {figure}."
            )
            .is_none()
        );
        assert!(bind(text, "2.5%", "Revenue rose by {figure}.").is_none());
    }
}

//! Small-model limits are expressed in tokens. The runtime uses the configured
//! tokenizer when available and a conservative byte-based estimate otherwise.
use super::{
    client::{ChatMessage, ClientError, PreparedRequest},
    policy::CallSite,
};
use serde_json::Value;

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub input: usize,
    pub output: u32,
}

pub const RETRY_RESERVE: usize = 150;

pub fn effective_input_limit(request: &PreparedRequest) -> Result<usize, ClientError> {
    let caps = budget(request.call_site)?;
    Ok(request.context_length.map_or(caps.input, |window| {
        caps.input.min(
            window
                .saturating_sub(request.body.max_tokens as usize)
                .saturating_sub(RETRY_RESERVE),
        )
    }))
}
pub fn budget(site: CallSite) -> Result<Budget, ClientError> {
    match site {
        CallSite::Resolve => Ok(Budget {
            input: 900,
            output: 96,
        }),
        CallSite::CallScreen | CallSite::PilotPlanning => Ok(Budget { input: 2_000, output: 64 }),
        CallSite::FileInsight | CallSite::ClaimExtraction | CallSite::RelationshipExtraction => Ok(Budget {
            input: 2_000,
            output: 512,
        }),
        CallSite::FindingNarration | CallSite::ProviderPreflight | CallSite::SkillSelection => {
            Ok(Budget {
                input: 1_000,
                output: if site == CallSite::SkillSelection {
                    128
                } else {
                    256
                },
            })
        }
        CallSite::Grounding => Ok(Budget {
            input: 4_000,
            output: 768,
        }),
        CallSite::SkillPlanning => Ok(Budget {
            input: 3_000,
            output: 512,
        }),
        CallSite::SkillNarration => Ok(Budget {
            input: 2_500,
            output: 512,
        }),
        CallSite::DocumentSlot => Ok(Budget {
            input: 3_000,
            output: 400,
        }),
        CallSite::Choose => Ok(Budget {
            input: 600,
            output: 8,
        }),
        CallSite::Phrase => Ok(Budget {
            input: 1_500,
            output: 320,
        }),
        CallSite::ThreadConversation => Ok(Budget {
            input: 4_000,
            output: 1_024,
        }),
        CallSite::EntailmentJudgement | CallSite::PortfolioMembership => Err(ClientError::Limits(
            "Verifier and Analyst are deterministic and cannot call a model".into(),
        )),
    }
}

pub fn flat_schema(schema: &Value) -> Result<(), ClientError> {
    let properties = schema
        .get("properties")
        .and_then(Value::as_object)
        .ok_or_else(|| ClientError::Limits("Response schema must be a flat object".into()))?;
    if properties.len() > 6 {
        return Err(ClientError::Limits(
            "Response schema exceeds six fields".into(),
        ));
    }
    for (name, field) in properties {
        let field = if let Some(reference) = field.get("$ref").and_then(Value::as_str) {
            schema
                .pointer(reference.strip_prefix('#').unwrap_or(""))
                .ok_or_else(|| ClientError::Limits(format!("Unresolved schema for {name}")))?
        } else {
            field
        };
        if !matches!(
            field.get("type").and_then(Value::as_str),
            Some("string" | "boolean" | "integer" | "number")
        ) {
            return Err(ClientError::Limits(format!(
                "Field {name} must be scalar; nested objects, arrays, and unions are not allowed"
            )));
        }
    }
    Ok(())
}

fn document_slot_schema(schema: &Value) -> Result<(), ClientError> {
    fn resolve<'a>(root: &'a Value, value: &'a Value) -> Result<&'a Value, ClientError> {
        if let Some(reference) = value.get("$ref").and_then(Value::as_str) {
            return root
                .pointer(reference.strip_prefix('#').unwrap_or(""))
                .ok_or_else(|| ClientError::Limits("Unresolved document-slot schema".into()));
        }
        Ok(value)
    }
    fn check(root: &Value, value: &Value, depth: usize) -> Result<(), ClientError> {
        if depth > 4 {
            return Err(ClientError::Limits(
                "Document-slot response schema is too deeply nested".into(),
            ));
        }
        let value = resolve(root, value)?;
        match value.get("type").and_then(Value::as_str) {
            Some("string" | "boolean" | "integer" | "number") => Ok(()),
            Some("array") => check(
                root,
                value
                    .get("items")
                    .ok_or_else(|| ClientError::Limits("Array schema is missing items".into()))?,
                depth + 1,
            ),
            Some("object") => {
                let properties = value
                    .get("properties")
                    .and_then(Value::as_object)
                    .ok_or_else(|| {
                        ClientError::Limits("Object schema is missing properties".into())
                    })?;
                if properties.len() > 4 {
                    return Err(ClientError::Limits(
                        "Document-slot schema exceeds four fields per object".into(),
                    ));
                }
                for field in properties.values() {
                    check(root, field, depth + 1)?;
                }
                Ok(())
            }
            _ => Err(ClientError::Limits(
                "Document-slot schema contains an unsupported union or type".into(),
            )),
        }
    }

    check(schema, schema, 0)
}

pub fn input_upper_bound(request: &PreparedRequest) -> usize {
    let messages = request
        .body
        .messages
        .iter()
        .map(|message| super::tokens::count(&message.content) + 8)
        .sum::<usize>();
    let tools = serde_json::to_string(&request.body.tools)
        .map(|value| super::tokens::count(&value))
        .unwrap_or(usize::MAX / 4);
    let schema = request.body.response_format.as_ref().map_or(0, |format| {
        serde_json::to_string(&format.json_schema.schema)
            .map(|value| super::tokens::count(&value))
            .unwrap_or(usize::MAX / 4)
    });
    16 + messages + tools + schema
}

pub fn validate(request: &PreparedRequest) -> Result<(), ClientError> {
    let caps = budget(request.call_site)?;
    let input_limit = effective_input_limit(request)?;
    if request.body.tools.len() > 3 {
        return Err(ClientError::Limits(
            "At most three tools may be exposed in a call".into(),
        ));
    }
    if let Some(response_format) = request.body.response_format.as_ref() {
        if matches!(
            request.call_site,
            CallSite::DocumentSlot | CallSite::Grounding
        ) {
            document_slot_schema(&response_format.json_schema.schema)?;
        } else {
            flat_schema(&response_format.json_schema.schema)?;
        }
    }
    for tool in &request.body.tools {
        let schema = tool
            .pointer("/function/parameters")
            .ok_or_else(|| ClientError::Limits("Tool schema missing".into()))?;
        if matches!(
            request.call_site,
            CallSite::DocumentSlot | CallSite::Grounding
        ) {
            document_slot_schema(schema)?;
        } else {
            flat_schema(schema)?;
        }
    }
    let input = input_upper_bound(request);
    if input > input_limit {
        return Err(ClientError::Limits(format!(
            "Input estimate {input} tokens exceeds the effective role cap {input_limit}. Select a smaller evidence excerpt.",
        )));
    }
    if request.body.max_tokens > caps.output || request.body.seed != 42 {
        return Err(ClientError::Limits(
            "Output cap or deterministic decoding settings were changed".into(),
        ));
    }
    Ok(())
}

/// Select a UTF-8 safe excerpt before constructing a prompt. Never silently
/// truncate a prepared request, which would change its instructions or schema.
pub fn excerpt(text: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let safe = &text[..end];
    if end == text.len() {
        return safe;
    }
    let boundary = safe
        .char_indices()
        .filter_map(|(index, character)| {
            matches!(character, '.' | '!' | '?' | '\n').then_some(index + character.len_utf8())
        })
        .filter(|index| *index >= end / 2)
        .next_back();
    boundary.map_or(safe, |boundary| &safe[..boundary])
}

pub fn feedback(request: &mut PreparedRequest, reason: &str) -> Result<(), ClientError> {
    request.body.messages.push(ChatMessage {
        role: "user".into(),
        content: format!(
            "Validation failed: {reason}\nReturn only the required valid tool arguments."
        ),
    });
    validate(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{
        client::{ProviderConfig, prepare_chat_request},
        policy::{CloudPolicy, DataClass},
    };
    use url::Url;
    #[test]
    fn schemas_and_roles_have_closed_limits() {
        assert_eq!(budget(CallSite::ClaimExtraction).unwrap().input, 2000);
        assert_eq!(budget(CallSite::ClaimExtraction).unwrap().output, 512);
        assert_eq!(budget(CallSite::FindingNarration).unwrap().input, 1000);
        assert_eq!(budget(CallSite::FindingNarration).unwrap().output, 256);
        assert_eq!(budget(CallSite::DocumentSlot).unwrap().input, 3_000);
        assert_eq!(budget(CallSite::DocumentSlot).unwrap().output, 400);
        assert!(budget(CallSite::EntailmentJudgement).is_err());
        assert!(budget(CallSite::PortfolioMembership).is_err());
        let nested = serde_json::json!({"type":"object","properties":{"items":{"type":"array","items":{"type":"object"}}}});
        assert!(flat_schema(&nested).is_err());
        let seven = serde_json::json!({"type":"object","properties":{"a":{"type":"string"},"b":{"type":"string"},"c":{"type":"string"},"d":{"type":"string"},"e":{"type":"string"},"f":{"type":"string"},"g":{"type":"string"}}});
        assert!(flat_schema(&seven).is_err());
        let union =
            serde_json::json!({"type":"object","properties":{"a":{"type":["string","null"]}}});
        assert!(flat_schema(&union).is_err());
        assert_eq!(excerpt("معلومة", 3), "م");
    }

    #[test]
    fn provider_window_reserves_output_and_schema_retry_room() {
        let provider = ProviderConfig {
            label: "local".into(),
            base_url: Url::parse("http://127.0.0.1:1234/v1").unwrap(),
            model: "fixture".into(),
            api_key: None,
            openrouter_pin: None,
        };
        let mut request = prepare_chat_request(
            &provider,
            &CloudPolicy::default(),
            DataClass::Confidential,
            CallSite::Grounding,
            Vec::new(),
            768,
        )
        .unwrap();
        request.context_length = Some(4_096);
        assert_eq!(effective_input_limit(&request).unwrap(), 3_178);
    }
}

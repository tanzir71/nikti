use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{
    contracts::{BlindSpot, ComposedText, Finding},
    index::database::{Database, DatabaseError},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AgentRole {
    Extractor,
    Verifier,
    Composer,
    /// The grounded conversation path may read local data and ask Rust to do
    /// exact arithmetic/comparison, but cannot emit findings or mutate state.
    Chat,
    Analyst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionClass {
    Read,
    Write,
    Destructive,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "tool", content = "arguments", rename_all = "snake_case")]
pub enum ToolCall {
    IntegrityQuery {
        command: super::terminal::TerminalCommand,
    },
    QueryFacts {
        entity: String,
        metric: String,
        period: String,
    },
    QueryGraph {
        entities: Vec<String>,
        edge_kinds: Vec<String>,
        period: Option<String>,
    },
    RunDetector {
        detector_id: String,
        scope: String,
        params: BTreeMap<String, String>,
    },
    SearchIndex {
        query: String,
    },
    ResolveEntity {
        name_or_id: String,
    },
    BuildEvidenceTable {
        rows: Vec<String>,
        columns: Vec<String>,
    },
    Compute {
        expression: ArithmeticExpression,
    },
    Compare {
        left: String,
        right: String,
        tolerance: Option<String>,
    },
    EmitFinding {
        finding: Box<Finding>,
    },
    EmitInterpretation {
        finding_fingerprint: String,
        interpretation: ComposedText,
    },
    EmitSection {
        heading: String,
    },
    EmitBlindSpot {
        blind_spot: BlindSpot,
    },
}

impl ToolCall {
    pub fn permission_class(&self) -> PermissionClass {
        match self {
            Self::EmitFinding { .. }
            | Self::EmitInterpretation { .. }
            | Self::EmitSection { .. }
            | Self::EmitBlindSpot { .. } => PermissionClass::Write,
            _ => PermissionClass::Read,
        }
    }
}

pub fn authorize_tool(role: AgentRole, call: &ToolCall) -> Result<(), ToolError> {
    let allowed = match role {
        AgentRole::Extractor => matches!(
            call,
            ToolCall::SearchIndex { .. } | ToolCall::ResolveEntity { .. }
        ),
        AgentRole::Verifier => matches!(
            call,
            ToolCall::QueryFacts { .. }
                | ToolCall::QueryGraph { .. }
                | ToolCall::SearchIndex { .. }
                | ToolCall::ResolveEntity { .. }
                | ToolCall::Compute { .. }
                | ToolCall::Compare { .. }
        ),
        AgentRole::Composer => matches!(
            call,
            ToolCall::BuildEvidenceTable { .. }
                | ToolCall::Compute { .. }
                | ToolCall::Compare { .. }
                | ToolCall::EmitFinding { .. }
                | ToolCall::EmitInterpretation { .. }
                | ToolCall::EmitSection { .. }
                | ToolCall::EmitBlindSpot { .. }
        ),
        AgentRole::Chat => matches!(
            call,
            ToolCall::QueryFacts { .. }
                | ToolCall::QueryGraph { .. }
                | ToolCall::SearchIndex { .. }
                | ToolCall::ResolveEntity { .. }
                | ToolCall::BuildEvidenceTable { .. }
                | ToolCall::Compute { .. }
                | ToolCall::Compare { .. }
        ),
        AgentRole::Analyst => !matches!(call.permission_class(), PermissionClass::Destructive),
    };
    if allowed {
        Ok(())
    } else {
        Err(ToolError::PermissionDenied {
            role,
            tool: tool_name(call),
        })
    }
}

fn tool_name(call: &ToolCall) -> &'static str {
    match call {
        ToolCall::IntegrityQuery { .. } => "integrity_query",
        ToolCall::QueryFacts { .. } => "query_facts",
        ToolCall::QueryGraph { .. } => "query_graph",
        ToolCall::RunDetector { .. } => "run_detector",
        ToolCall::SearchIndex { .. } => "search_index",
        ToolCall::ResolveEntity { .. } => "resolve_entity",
        ToolCall::BuildEvidenceTable { .. } => "build_evidence_table",
        ToolCall::Compute { .. } => "compute",
        ToolCall::Compare { .. } => "compare",
        ToolCall::EmitFinding { .. } => "emit_finding",
        ToolCall::EmitInterpretation { .. } => "emit_interpretation",
        ToolCall::EmitSection { .. } => "emit_section",
        ToolCall::EmitBlindSpot { .. } => "emit_blind_spot",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum ArithmeticExpression {
    Add {
        values: Vec<String>,
    },
    Subtract {
        left: String,
        right: String,
    },
    Multiply {
        left: String,
        right: String,
    },
    Divide {
        numerator: String,
        denominator: String,
    },
}

pub fn evaluate(expression: &ArithmeticExpression) -> Result<String, ToolError> {
    let decimal = parse_exact_decimal;
    let result = match expression {
        ArithmeticExpression::Add { values } => values.iter().try_fold(
            Decimal::ZERO,
            |total, value| -> Result<Decimal, ToolError> { Ok(total + decimal(value)?) },
        )?,
        ArithmeticExpression::Subtract { left, right } => decimal(left)? - decimal(right)?,
        ArithmeticExpression::Multiply { left, right } => decimal(left)? * decimal(right)?,
        ArithmeticExpression::Divide {
            numerator,
            denominator,
        } => {
            let denominator = decimal(denominator)?;
            if denominator == Decimal::ZERO {
                return Err(ToolError::DivisionByZero);
            }
            decimal(numerator)? / denominator
        }
    };
    Ok(result.normalize().to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExactComparison {
    Less,
    Equal,
    Greater,
}

/// Compare exact financial strings in Rust. Currency/unit suffixes and
/// accounting parentheses are accepted, but no rounding or normalization is
/// applied to the stored values.
pub fn compare_exact(
    left: &str,
    right: &str,
    tolerance: Option<&str>,
) -> Result<ExactComparison, ToolError> {
    let left_value = parse_exact_decimal(left)?;
    let right_value = parse_exact_decimal(right)?;
    let tolerance = tolerance
        .map(parse_exact_decimal)
        .transpose()?
        .unwrap_or(Decimal::ZERO)
        .abs();
    if (left_value - right_value).abs() <= tolerance {
        Ok(ExactComparison::Equal)
    } else if left_value < right_value {
        Ok(ExactComparison::Less)
    } else {
        Ok(ExactComparison::Greater)
    }
}

pub(super) fn parse_exact_decimal(value: &str) -> Result<Decimal, ToolError> {
    let trimmed = value.trim();
    let parenthesized = trimmed.starts_with('(') && trimmed.contains(')');
    let numeric = trimmed
        .chars()
        .skip_while(|character| {
            !character.is_ascii_digit() && !matches!(character, '+' | '-' | '.')
        })
        .take_while(|character| {
            character.is_ascii_digit() || matches!(character, '+' | '-' | '.' | ',')
        })
        .collect::<String>()
        .replace(',', "");
    let mut decimal = numeric
        .parse::<Decimal>()
        .map_err(|_| ToolError::InvalidNumber(value.into()))?;
    if parenthesized {
        decimal = -decimal.abs();
    }
    Ok(decimal)
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum DocumentBlock {
    Finding(Finding),
    Interpretation {
        finding_fingerprint: String,
        interpretation: ComposedText,
    },
    Section {
        heading: String,
    },
    BlindSpot(BlindSpot),
    EvidenceTable {
        rows: Vec<String>,
        columns: Vec<String>,
    },
}

#[derive(Debug, Default)]
pub struct DocumentBuilder {
    blocks: Vec<DocumentBlock>,
}

impl DocumentBuilder {
    pub fn apply_model_response(
        &mut self,
        role: AgentRole,
        response_text: &str,
        tool_calls: Vec<ToolCall>,
    ) -> Result<(), ToolError> {
        let _discarded_reasoning = response_text;
        for call in tool_calls {
            authorize_tool(role, &call)?;
            match call {
                ToolCall::EmitFinding { finding } => {
                    if let Some(interpretation) = &finding.interpretation {
                        ComposedText::new(interpretation.as_str())?;
                    }
                    self.blocks.push(DocumentBlock::Finding(*finding));
                }
                ToolCall::EmitInterpretation {
                    finding_fingerprint,
                    interpretation,
                } => {
                    ComposedText::new(interpretation.as_str())?;
                    self.blocks.push(DocumentBlock::Interpretation {
                        finding_fingerprint,
                        interpretation,
                    });
                }
                ToolCall::EmitSection { heading } => {
                    self.blocks.push(DocumentBlock::Section { heading });
                }
                ToolCall::EmitBlindSpot { blind_spot } => {
                    self.blocks.push(DocumentBlock::BlindSpot(blind_spot));
                }
                ToolCall::BuildEvidenceTable { rows, columns } => {
                    self.blocks
                        .push(DocumentBlock::EvidenceTable { rows, columns });
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn blocks(&self) -> &[DocumentBlock] {
        &self.blocks
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEntity {
    pub id: String,
    pub canonical_name: String,
}

/// Resolve entity IDs, canonical names, and confirmed aliases against a piece
/// of user text. This is the executable counterpart of `ResolveEntity`; it is
/// deterministic and only reads the local registry.
pub fn resolve_entity(
    database: &Database,
    name_or_id: &str,
) -> Result<Vec<ResolvedEntity>, ToolError> {
    let call = ToolCall::ResolveEntity {
        name_or_id: name_or_id.to_owned(),
    };
    authorize_tool(AgentRole::Chat, &call)?;
    let needle = name_or_id.trim();
    if needle.is_empty() {
        return Ok(Vec::new());
    }
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT DISTINCT entity.id, entity.canonical_name
                 FROM entities entity
                 LEFT JOIN alias_decisions alias ON alias.entity_id = entity.id
                 WHERE lower(?1) = lower(entity.id)
                    OR instr(lower(?1), lower(entity.canonical_name)) > 0
                    OR EXISTS (
                        SELECT 1
                        FROM json_each(
                            CASE WHEN json_valid(entity.aliases)
                                 THEN entity.aliases ELSE '[]' END
                        ) stored_alias
                        WHERE instr(
                            lower(?1),
                            lower(CAST(stored_alias.value AS TEXT))
                        ) > 0
                    )
                    OR (alias.alias IS NOT NULL
                        AND instr(lower(?1), lower(alias.alias)) > 0)
                 ORDER BY entity.id COLLATE BINARY",
            )?;
            statement
                .query_map([needle], |row| {
                    Ok(ResolvedEntity {
                        id: row.get(0)?,
                        canonical_name: row.get(1)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(ToolError::from)
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("role {role:?} cannot call {tool}")]
    PermissionDenied { role: AgentRole, tool: &'static str },
    #[error("invalid exact decimal value: {0}")]
    InvalidNumber(String),
    #[error("division by zero")]
    DivisionByZero,
    #[error(transparent)]
    ComposedText(#[from] crate::contracts::ComposedTextError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_prose_without_emit_call_produces_empty_document() {
        let mut document = DocumentBuilder::default();
        document
            .apply_model_response(
                AgentRole::Composer,
                "The portfolio contains a circular structure worth 412 million.",
                vec![],
            )
            .unwrap();
        assert!(document.blocks().is_empty());
    }

    #[test]
    fn composer_cannot_run_detector() {
        let call = ToolCall::RunDetector {
            detector_id: "circular_revenue".into(),
            scope: "northern".into(),
            params: BTreeMap::new(),
        };
        assert!(matches!(
            authorize_tool(AgentRole::Composer, &call),
            Err(ToolError::PermissionDenied { .. })
        ));
    }

    #[test]
    fn arithmetic_is_exact_and_not_model_derived() {
        assert_eq!(
            evaluate(&ArithmeticExpression::Subtract {
                left: "4,183,000".into(),
                right: "4,182,993".into(),
            })
            .unwrap(),
            "7"
        );
    }

    #[test]
    fn chat_can_compare_exact_financial_strings_but_cannot_run_detectors() {
        let comparison = ToolCall::Compare {
            left: "(4,183.25) SAR".into(),
            right: "-4,183.25 SAR".into(),
            tolerance: None,
        };
        authorize_tool(AgentRole::Chat, &comparison).unwrap();
        assert_eq!(
            compare_exact("(4,183.25) SAR", "-4,183.25 SAR", None).unwrap(),
            ExactComparison::Equal
        );
        let detector = ToolCall::RunDetector {
            detector_id: "coverage".into(),
            scope: "portfolio".into(),
            params: BTreeMap::new(),
        };
        assert!(authorize_tool(AgentRole::Chat, &detector).is_err());
    }

    #[test]
    fn stored_multilingual_alias_resolves_from_user_text() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, aliases, in_portfolio)
                     VALUES ('baan', 'company', 'BAAN Holding Group Co.',
                             '[\"BAAN Holding Group Co.\",\"شركة مجموعة بان القابضة\"]', 0)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let resolved = resolve_entity(
            &database,
            "what can you tell me about شركة مجموعة بان القابضة",
        )
        .unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].id, "baan");
        assert_eq!(resolved[0].canonical_name, "BAAN Holding Group Co.");
    }
}

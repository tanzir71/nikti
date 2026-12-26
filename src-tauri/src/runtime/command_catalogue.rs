use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CommandDescriptor {
    pub mnemonic: String,
    pub syntax: String,
    pub description: String,
    pub example: String,
}

pub fn catalogue() -> Vec<CommandDescriptor> {
    [
        (
            "DATASET",
            "<scope> DATASET <import-id>",
            "Retained analyst CSV records",
            "{scope} DATASET 00000000-0000-4000-8000-000000000001",
        ),
        (
            "DES",
            "<entity> DES",
            "Indexed entity description",
            "{scope} DES",
        ),
        (
            "FA",
            "<entity> FA [period]",
            "Exact financial claims",
            "{scope} FA",
        ),
        (
            "CP",
            "<entity> CP",
            "Cited counterparties and accounting parents",
            "{scope} CP",
        ),
        (
            "VS",
            "<entity> VS <entity>",
            "Compare financial facts",
            "{scope} VS SECOND_ENTITY",
        ),
        (
            "CYCLE",
            "<portfolio> CYCLE",
            "Circular revenue findings",
            "{scope} CYCLE",
        ),
        (
            "CONC",
            "<portfolio> CONC [--threshold value]",
            "Concentration findings",
            "{scope} CONC",
        ),
        (
            "COVERAGE",
            "<scope> COVERAGE",
            "Check coverage and cached graph coverage",
            "{scope} COVERAGE",
        ),
        (
            "REPORT",
            "<portfolio> REPORT [period]",
            "Completed surveillance findings",
            "{scope} REPORT",
        ),
        (
            "DOC",
            "<entity> DOC <document> [P<number>]",
            "Indexed source passages",
            "{scope} DOC DOCUMENT_ID P1",
        ),
        (
            "CHECK",
            "<scope> CHECK [suite]",
            "Run a deterministic integrity suite",
            "{scope} CHECK quarterly_close",
        ),
        (
            "RECON",
            "<entity> RECON <model> [period]",
            "Every claim with authority and resolution",
            "{scope} RECON income_statement.revenue",
        ),
        (
            "SOURCES",
            "<scope> SOURCES",
            "Declared model coverage and observed claims",
            "{scope} SOURCES",
        ),
        (
            "TRACE",
            "TRACE <claim-id> [--run <saved-run-id>]",
            "Full value lineage and check history",
            "TRACE CLAIM_ID",
        ),
        (
            "FRESH",
            "<scope> FRESH",
            "Source freshness thresholds and availability",
            "{scope} FRESH",
        ),
        (
            "DIFF",
            "DIFF <run-a> <run-b>",
            "Fact and finding changes between saved snapshots",
            "DIFF 00000000-0000-0000-0000-000000000000 00000000-0000-0000-0000-000000000001",
        ),
        (
            "WHY",
            "WHY <finding-fingerprint> [--run <saved-run-id>]",
            "Evidence chain and benign explanations",
            "WHY FINDING_FINGERPRINT",
        ),
        (
            "VERIFY",
            "<document-id> VERIFY",
            "Deterministic checks of extracted document claims",
            "DOCUMENT_ID VERIFY",
        ),
    ]
    .into_iter()
    .map(
        |(mnemonic, syntax, description, example)| CommandDescriptor {
            mnemonic: mnemonic.into(),
            syntax: syntax.into(),
            description: description.into(),
            example: example.into(),
        },
    )
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue_examples_match_the_one_parser() {
        for entry in catalogue() {
            let command = entry.example.replace("{scope}", "PORTFOLIO");
            let parsed = super::super::terminal::parse(&command).unwrap();
            assert_eq!(
                super::super::terminal::parse(&parsed.canonical_text).unwrap(),
                parsed
            );
        }
    }
}

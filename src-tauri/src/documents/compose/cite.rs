use std::collections::BTreeMap;

use crate::contracts::{EvidenceCard, SourceKind};

use super::super::contracts::SourceEntry;

#[derive(Debug, Default)]
pub struct CitationRegistry {
    numbers: BTreeMap<String, u32>,
    sources: Vec<SourceEntry>,
}

impl CitationRegistry {
    pub fn cite(&mut self, card: &EvidenceCard) -> u32 {
        if let Some(number) = self.numbers.get(&card.id) {
            return *number;
        }
        let number = self.sources.len() as u32 + 1;
        self.numbers.insert(card.id.clone(), number);
        self.sources.push(source_entry(number, card));
        number
    }

    pub fn cite_id(&mut self, card_id: &str, cards: &[EvidenceCard]) -> Option<u32> {
        cards
            .iter()
            .find(|card| card.id == card_id)
            .map(|card| self.cite(card))
    }

    pub fn into_sources(self) -> Vec<SourceEntry> {
        self.sources
    }
}

fn source_entry(number: u32, card: &EvidenceCard) -> SourceEntry {
    let (document_title, locator, link) = card.citation.as_ref().map_or_else(
        || {
            (
                source_kind_label(card.source_kind).to_owned(),
                source_kind_label(card.source_kind).to_owned(),
                None,
            )
        },
        |citation| {
            let mut link = url::Url::parse(crate::brand::EVIDENCE_URL).expect("static URL is valid");
            link.query_pairs_mut()
                .append_pair("documentId", &citation.document_id)
                .append_pair("recordId", &citation.backend_record_id)
                .append_pair("page", &citation.page.to_string());
            (
                source_kind_label(card.source_kind).to_owned(),
                format!("p. {}", citation.page),
                Some(link.into()),
            )
        },
    );
    let retrieved = card.as_of.format("%d %b %Y");
    SourceEntry {
        number,
        label: format!("{} · {} · retrieved {retrieved}", card.label, locator),
        document_title,
        locator,
        retrieved_at: card.as_of,
        link,
        card_id: card.id.clone(),
    }
}

fn source_kind_label(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::LocalDocument => "Local document",
        SourceKind::Derived => "Derived from cited values",
        SourceKind::PublicDataset => "Public dataset",
    }
}

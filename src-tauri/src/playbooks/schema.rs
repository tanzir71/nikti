use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookTitle {
    pub en: String,
    pub ar: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookDefinition {
    pub id: String,
    pub title: PlaybookTitle,
    pub kind: String,
    pub min_follow_ups: u8,
}

pub fn catalogue() -> &'static [PlaybookDefinition] {
    static CATALOGUE: OnceLock<Vec<PlaybookDefinition>> = OnceLock::new();
    CATALOGUE.get_or_init(|| {
        [
            include_str!("catalogue/concept_answer.json"),
            include_str!("catalogue/macro_snapshot.json"),
            include_str!("catalogue/concept_compare.json"),
            include_str!("catalogue/facet_breakdown.json"),
            include_str!("catalogue/sector_environment.json"),
            include_str!("catalogue/growth_vs_sector.json"),
            include_str!("catalogue/rate_environment.json"),
            include_str!("catalogue/fiscal_tracker.json"),
            include_str!("catalogue/government_exposure.json"),
            include_str!("catalogue/auditor_check.json"),
            include_str!("catalogue/counterparty_licences.json"),
            include_str!("catalogue/regulation_lookup.json"),
            include_str!("catalogue/what_changed.json"),
        ]
        .into_iter()
        .map(|encoded| serde_json::from_str(encoded).expect("bundled playbook must be valid"))
        .collect()
    })
}

pub fn get(id: &str) -> Option<&'static PlaybookDefinition> {
    catalogue().iter().find(|playbook| playbook.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalogue_entry_has_a_follow_up_floor() {
        assert!(
            catalogue()
                .iter()
                .all(|playbook| playbook.min_follow_ups >= 2)
        );
    }
}

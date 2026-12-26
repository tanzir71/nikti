use crate::{
    contracts::EvidenceCard,
    index::database::Database,
    library::search::{self, LibraryFilter},
};

pub fn passages(
    reference: &Database,
    query: &str,
    filter: &LibraryFilter,
) -> Result<Vec<EvidenceCard>, String> {
    search::search(reference, query, filter, 5)
        .map(|hits| hits.iter().map(search::evidence_card).collect())
}

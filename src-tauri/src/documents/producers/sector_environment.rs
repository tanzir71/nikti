use crate::{
    contracts::SkillDataset,
    index::database::Database,
    playbooks::{bind, run},
};

/// Adds the stable local sector proxies. Company-to-sector binding remains a
/// deterministic caller concern; this producer never asks a model to map it.
pub fn append(
    dataset: &mut SkillDataset,
    reference: &Database,
    concepts: &[&str],
) -> Result<usize, String> {
    let mut added = 0usize;
    for concept in concepts.iter().copied().take(5) {
        let result = run::execute(reference, &bind::concept_answer(concept, None, false)?)?;
        added += super::saudi_macro_context::merge_result(dataset, result)?;
    }
    Ok(added)
}

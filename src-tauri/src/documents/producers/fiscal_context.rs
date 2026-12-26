use crate::{
    contracts::SkillDataset,
    index::database::Database,
    playbooks::{bind, run},
};

pub fn append(dataset: &mut SkillDataset, reference: &Database) -> Result<usize, String> {
    let mut added = 0;
    for concept in [
        "gov_revenue",
        "gov_expenditure",
        "fiscal_balance",
        "gov_debt_total",
    ] {
        added += super::saudi_macro_context::merge_result(
            dataset,
            run::execute(reference, &bind::concept_answer(concept, None, false)?)?,
        )?;
    }
    Ok(added)
}

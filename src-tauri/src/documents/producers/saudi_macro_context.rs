use std::collections::BTreeSet;

use crate::{
    contracts::{CellValue, DataGap, SkillDataset},
    index::database::Database,
    playbooks::{
        bind,
        run::{self, PlaybookResult},
    },
};

pub fn append(dataset: &mut SkillDataset, reference: &Database) -> Result<usize, String> {
    let result = run::execute(reference, &bind::macro_snapshot(false))?;
    merge_result(dataset, result)
}

pub(crate) fn merge_result(
    dataset: &mut SkillDataset,
    result: PlaybookResult,
) -> Result<usize, String> {
    let mut seen = dataset
        .provenance
        .iter()
        .map(|card| card.id.clone())
        .collect::<BTreeSet<_>>();
    let mut added = 0usize;
    for card in result.grounding.cards {
        if seen.insert(card.id.clone()) {
            dataset.rows.push(vec![
                CellValue::Text {
                    value: card.label.clone(),
                },
                CellValue::Text {
                    value: card.summary.clone(),
                },
            ]);
            dataset.provenance.push(card);
            added += 1;
        }
    }
    for chart in result.grounding.charts {
        if !dataset
            .charts
            .iter()
            .any(|existing| existing.id() == chart.id())
        {
            dataset.charts.push(chart);
        }
    }
    if added == 0 {
        dataset.gaps.push(DataGap {
            key: "saudi_data".into(),
            reason: "Refresh Saudi data".into(),
        });
    }
    Ok(added)
}

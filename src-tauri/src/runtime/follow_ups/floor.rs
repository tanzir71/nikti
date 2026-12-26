use crate::{
    contracts::{
        FollowUp, FollowUpAction, FollowUpCategory, FollowUpCost, FollowUpReadiness, Surface,
    },
    opendata::NextAction,
};

use super::build;
use super::context::TurnContext;

pub(super) fn fill_context(planned: &mut Vec<FollowUp>, context: &TurnContext) {
    let content_items = planned
        .iter()
        .filter(|item| !item.template_id.starts_with("floor."))
        .count();
    if content_items >= 2 {
        return;
    }
    let entity_id = context.primary_entity().map(|entity| entity.id.clone());
    for item in floor(&context.anchor_id, entity_id) {
        if planned.len() >= 5 {
            break;
        }
        if !planned.iter().any(|existing| {
            existing.template_id == item.template_id || existing.action == item.action
        }) {
            planned.push(item);
        }
    }
}

pub(super) fn for_start(anchor_id: &str) -> Vec<FollowUp> {
    floor(anchor_id, None)
}

fn floor(anchor_id: &str, entity_id: Option<String>) -> Vec<FollowUp> {
    vec![
        build(
            anchor_id,
            concat!("Show what ", crate::brand::product_name!(), " can reach now"),
            "Open the local coverage view without fetching data or using the model.",
            FollowUpCategory::Explore,
            FollowUpAction::Open {
                surface: Surface::Coverage { entity_id },
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "floor.coverage",
        ),
        build(
            anchor_id,
            "Paste a table to check",
            "Open the paste surface and keep every supplied value addressable as evidence.",
            FollowUpCategory::Verify,
            FollowUpAction::Open {
                surface: Surface::PasteTable,
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "floor.paste_table",
        ),
        build(
            anchor_id,
            "Add a filing or workbook",
            "Open the attachment picker and index a local filing or workbook.",
            FollowUpCategory::Unblock,
            FollowUpAction::Next {
                action: NextAction::AttachFiling,
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Local,
            "floor.attach",
        ),
        build(
            anchor_id,
            "Explore the sample workspace",
            "Open the separate bundled sample workspace without changing your own data.",
            FollowUpCategory::Explore,
            FollowUpAction::Open {
                surface: Surface::SampleWorkspace,
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "floor.sample",
        ),
        build(
            anchor_id,
            concat!("See what ", crate::brand::product_name!(), " can do"),
            "Open the capability catalogue without running a model or network request.",
            FollowUpCategory::Explore,
            FollowUpAction::Open {
                surface: Surface::Catalogue,
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "floor.catalogue",
        ),
    ]
}

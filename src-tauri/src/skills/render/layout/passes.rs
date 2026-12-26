use std::collections::BTreeMap;

use crate::contracts::SkillDataset;

use super::{
    chrome,
    doc::Document,
    flow,
    font::FontEngine,
    paginate::{self, FragmentKind, PlacedPage},
};

pub fn resolve(
    document: &Document,
    dataset: &SkillDataset,
    fonts: &mut FontEngine,
) -> Vec<PlacedPage> {
    let base_items = flow::flow(document, fonts);
    let pass_one = paginate::paginate(base_items.clone(), document);
    let first_pages = heading_pages(&pass_one);
    let mut pass_two_items = if document.has_page_refs() {
        flow::flow_resolved(document, &first_pages, fonts)
    } else {
        base_items.clone()
    };
    flow::resolve_toc_pages(&mut pass_two_items, document, &first_pages);
    let pass_two = paginate::paginate(pass_two_items, document);
    let second_pages = heading_pages(&pass_two);
    let mut pages = if first_pages != second_pages {
        // TOC and PageRef movement is bounded to a third pass. Accept it even if
        // an unusually long heading would move again; unbounded fixed points can
        // oscillate around a page boundary.
        let mut pass_three_items = if document.has_page_refs() {
            flow::flow_resolved(document, &second_pages, fonts)
        } else {
            base_items
        };
        flow::resolve_toc_pages(&mut pass_three_items, document, &second_pages);
        paginate::paginate(pass_three_items, document)
    } else {
        pass_two
    };
    chrome::apply(
        &mut pages,
        &chrome::Chrome {
            title: &document.title,
            context: &document.context,
            generated_at: dataset.computed_at,
            classification: &document.classification,
            run_label: document.run_label.as_deref(),
        },
    );
    pages
}

fn heading_pages(pages: &[PlacedPage]) -> BTreeMap<String, u32> {
    pages
        .iter()
        .flat_map(|page| page.fragments.iter())
        .filter(|fragment| fragment.kind == FragmentKind::Heading)
        .map(|fragment| (fragment.block_id.clone(), fragment.page))
        .collect()
}

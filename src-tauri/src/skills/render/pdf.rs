use lopdf::{Dictionary, Document as LoDocument, Object, ObjectId, StringFormat};
use printpdf::{Mm, Op, ParsedFont, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, TextItem};

use crate::contracts::{ChartSpec, SkillDataset};
use crate::documents::ComposedDocument;

use super::layout;

pub fn render(title: &str, dataset: &SkillDataset) -> Result<Vec<u8>, String> {
    let semantic = layout::doc::Document::from_dataset(title, dataset);
    render_semantic(title, dataset, &semantic)
}

pub fn render_document(document: &ComposedDocument) -> Result<Vec<u8>, String> {
    let dataset = document.as_dataset();
    let semantic = layout::doc::Document::from_composed(document);
    render_semantic(&document.masthead.title, &dataset, &semantic)
}

fn render_semantic(
    title: &str,
    dataset: &SkillDataset,
    semantic: &layout::doc::Document,
) -> Result<Vec<u8>, String> {
    let mut document = PdfDocument::new(title);
    let mut font_engine = layout::font::FontEngine::bundled()?;
    let placed = layout::layout_document_with_fonts(semantic, dataset, &mut font_engine);
    let font_handles = embedded_font_handles(&mut document)?;
    let pages = placed
        .iter()
        .map(|page| {
            let operations =
                layout::paint::paint_page_with_fonts(page, &mut font_engine, &font_handles);
            PdfPage::new(Mm(210.0), Mm(297.0), operations)
        })
        .collect::<Vec<_>>();
    document.with_pages(pages);
    let mut warnings = Vec::new();
    let mut encoded = document.to_lopdf_document(&PdfSaveOptions::default(), &mut warnings);
    attach_structure_tree(&mut encoded, &placed)?;
    let mut bytes = Vec::new();
    encoded
        .save_to(&mut bytes)
        .map_err(|error| format!("tagged PDF serialization failed: {error}"))?;
    if bytes.starts_with(b"%PDF-") {
        Ok(bytes)
    } else {
        Err("PDF serializer returned invalid bytes".into())
    }
}

pub(crate) fn render_chart(chart: &ChartSpec) -> Result<Vec<u8>, String> {
    const PAGE_WIDTH_MM: f32 = 282.22223;
    const PAGE_HEIGHT_MM: f32 = 98.77778;
    let mut document = PdfDocument::new(chart.title());
    let mut font_engine = layout::font::FontEngine::bundled()?;
    let font_handles = embedded_font_handles(&mut document)?;
    let placed = layout::PlacedPage {
        number: 1,
        fragments: vec![layout::PlacedFragment {
            block_id: chart.id().to_owned(),
            page: 1,
            x: layout::Fixed::from_mm(8),
            y: layout::Fixed::from_mm(8),
            width: layout::Fixed::from_mm_f32(PAGE_WIDTH_MM - 16.0),
            height: layout::Fixed::from_mm_f32(PAGE_HEIGHT_MM - 16.0),
            kind: layout::FragmentKind::Chart,
            text: chart.title().to_owned(),
            size_tenths: 90,
            align: layout::TextAlign::Start,
            link: None,
            chart: Some(chart.clone()),
        }],
    };
    let mut operations =
        layout::paint::paint_page_with_fonts(&placed, &mut font_engine, &font_handles);
    prefer_unicode_text_for_rasterizers(&mut operations);
    document.with_pages(vec![PdfPage::new(
        Mm(PAGE_WIDTH_MM),
        Mm(PAGE_HEIGHT_MM),
        operations,
    )]);
    let mut warnings = Vec::new();
    let bytes = document.save(&PdfSaveOptions::default(), &mut warnings);
    if bytes.starts_with(b"%PDF-") {
        Ok(bytes)
    } else {
        Err("chart PDF serializer returned invalid bytes".into())
    }
}

fn prefer_unicode_text_for_rasterizers(operations: &mut [Op]) {
    for operation in operations {
        let Op::ShowText { items } = operation else {
            continue;
        };
        for item in items {
            let TextItem::GlyphIds(codepoints) = item else {
                continue;
            };
            let text = codepoints
                .iter()
                .filter_map(|codepoint| codepoint.cid.as_deref())
                .collect::<String>();
            if !text.is_empty() {
                *item = TextItem::Text(text);
            }
        }
    }
}

fn embedded_font_handles(document: &mut PdfDocument) -> Result<layout::paint::FontHandles, String> {
    let parsed = ParsedFont::from_bytes(layout::font::FONT_BYTES, 0, &mut Vec::new())
        .ok_or_else(|| "bundled artifact font could not be parsed".to_owned())?;
    let fallback = ParsedFont::from_bytes(layout::font::FALLBACK_FONT_BYTES, 0, &mut Vec::new())
        .ok_or_else(|| "bundled fallback font could not be parsed".to_owned())?;
    let primary_bold = ParsedFont::from_bytes(layout::font::BOLD_FONT_BYTES, 0, &mut Vec::new())
        .ok_or_else(|| "bundled bold artifact font could not be parsed".to_owned())?;
    let fallback_bold =
        ParsedFont::from_bytes(layout::font::FALLBACK_BOLD_FONT_BYTES, 0, &mut Vec::new())
            .ok_or_else(|| "bundled bold fallback font could not be parsed".to_owned())?;
    Ok(layout::paint::FontHandles {
        primary: PdfFontHandle::External(document.add_font(&parsed)),
        primary_bold: PdfFontHandle::External(document.add_font(&primary_bold)),
        fallback: PdfFontHandle::External(document.add_font(&fallback)),
        fallback_bold: PdfFontHandle::External(document.add_font(&fallback_bold)),
    })
}

fn attach_structure_tree(
    document: &mut LoDocument,
    pages: &[layout::PlacedPage],
) -> Result<(), String> {
    let page_ids = document.get_pages().into_values().collect::<Vec<_>>();
    if page_ids.len() != pages.len() {
        return Err("tagged PDF page map does not match the placed document".into());
    }
    let root_id = document.new_object_id();
    let parent_tree_id = document.new_object_id();
    let mut root_children = Vec::new();
    let mut parent_tree_numbers = Vec::new();

    for (page_index, (page, page_id)) in pages.iter().zip(page_ids).enumerate() {
        document
            .get_object_mut(page_id)
            .and_then(Object::as_dict_mut)
            .map_err(|error| format!("tagged PDF page dictionary was unavailable: {error}"))?
            .set("StructParents", page_index as i64);

        let semantic = page
            .fragments
            .iter()
            .filter(|fragment| !fragment.text.is_empty())
            .collect::<Vec<_>>();
        let mut mcid_parents = Vec::with_capacity(semantic.len());
        let mut index = 0_usize;
        while index < semantic.len() {
            if is_table_fragment(semantic[index].kind) {
                let table_id = document.new_object_id();
                let mut rows = Vec::new();
                while index < semantic.len() && is_table_fragment(semantic[index].kind) {
                    let row_id = document.new_object_id();
                    let cell_id = add_structure_element(
                        document,
                        table_cell_tag(semantic[index].kind),
                        row_id,
                        page_id,
                        Object::Integer(index as i64),
                    );
                    document.objects.insert(
                        row_id,
                        Object::Dictionary(structure_dictionary(
                            "TR",
                            table_id,
                            Some(page_id),
                            Object::Reference(cell_id),
                        )),
                    );
                    rows.push(Object::Reference(row_id));
                    mcid_parents.push(Object::Reference(cell_id));
                    index += 1;
                }
                document.objects.insert(
                    table_id,
                    Object::Dictionary(structure_dictionary(
                        "Table",
                        root_id,
                        Some(page_id),
                        Object::Array(rows),
                    )),
                );
                root_children.push(Object::Reference(table_id));
                continue;
            }

            let element_id = add_structure_element(
                document,
                structure_tag(semantic[index].kind),
                root_id,
                page_id,
                Object::Integer(index as i64),
            );
            root_children.push(Object::Reference(element_id));
            mcid_parents.push(Object::Reference(element_id));
            index += 1;
        }
        parent_tree_numbers.push(Object::Integer(page_index as i64));
        parent_tree_numbers.push(Object::Array(mcid_parents));
    }

    document.objects.insert(
        parent_tree_id,
        Object::Dictionary(Dictionary::from_iter([(
            b"Nums".to_vec(),
            Object::Array(parent_tree_numbers),
        )])),
    );
    let mut root = Dictionary::new();
    root.set("Type", Object::Name(b"StructTreeRoot".to_vec()));
    root.set("K", Object::Array(root_children));
    root.set("ParentTree", Object::Reference(parent_tree_id));
    root.set("ParentTreeNextKey", pages.len() as i64);
    document.objects.insert(root_id, Object::Dictionary(root));

    let catalog = document
        .catalog_mut()
        .map_err(|error| format!("tagged PDF catalog was unavailable: {error}"))?;
    catalog.set("StructTreeRoot", Object::Reference(root_id));
    catalog.set(
        "MarkInfo",
        Object::Dictionary(Dictionary::from_iter([(
            b"Marked".to_vec(),
            Object::Boolean(true),
        )])),
    );
    catalog.set(
        "Lang",
        Object::String(b"en-US".to_vec(), StringFormat::Literal),
    );
    Ok(())
}

fn add_structure_element(
    document: &mut LoDocument,
    tag: &str,
    parent: ObjectId,
    page: ObjectId,
    child: Object,
) -> ObjectId {
    document.add_object(Object::Dictionary(structure_dictionary(
        tag,
        parent,
        Some(page),
        child,
    )))
}

fn structure_dictionary(
    tag: &str,
    parent: ObjectId,
    page: Option<ObjectId>,
    child: Object,
) -> Dictionary {
    let mut dictionary = Dictionary::new();
    dictionary.set("Type", Object::Name(b"StructElem".to_vec()));
    dictionary.set("S", Object::Name(tag.as_bytes().to_vec()));
    dictionary.set("P", Object::Reference(parent));
    if let Some(page) = page {
        dictionary.set("Pg", Object::Reference(page));
    }
    dictionary.set("K", child);
    dictionary
}

fn is_table_fragment(kind: layout::FragmentKind) -> bool {
    matches!(
        kind,
        layout::FragmentKind::TableHeader
            | layout::FragmentKind::TableRow
            | layout::FragmentKind::TableFooter
    )
}

fn table_cell_tag(kind: layout::FragmentKind) -> &'static str {
    if kind == layout::FragmentKind::TableHeader {
        "TH"
    } else {
        "TD"
    }
}

fn structure_tag(kind: layout::FragmentKind) -> &'static str {
    match kind {
        layout::FragmentKind::Heading => "H1",
        layout::FragmentKind::Paragraph
        | layout::FragmentKind::Callout
        | layout::FragmentKind::Toc
        | layout::FragmentKind::Footnote => "P",
        layout::FragmentKind::Chart | layout::FragmentKind::Figure => "Figure",
        layout::FragmentKind::Header | layout::FragmentKind::Footer => "Artifact",
        layout::FragmentKind::TableHeader
        | layout::FragmentKind::TableRow
        | layout::FragmentKind::TableFooter => "TD",
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use printpdf::{PdfDocument, PdfParseOptions};

    use super::*;
    use crate::contracts::{CellValue, DatasetColumn};

    #[test]
    fn pdf_embeds_shaped_arabic_with_logical_extraction_text() {
        let dataset = SkillDataset {
            columns: vec![DatasetColumn {
                id: "metric".into(),
                label: "البند".into(),
                unit: None,
            }],
            rows: vec![vec![CellValue::Text {
                value: "صافي الربح 123".into(),
            }]],
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "Al Noor Cement → Gulf Bulk Logistics · تقرير مالي محدد".into(),
        };
        let bytes = render("النتائج المالية", &dataset).unwrap();
        let parsed = PdfDocument::parse(&bytes, &PdfParseOptions::default(), &mut Vec::new())
            .expect("rendered PDF parses");
        let extracted = parsed
            .extract_text()
            .into_iter()
            .flatten()
            .collect::<String>();
        assert!(extracted.contains("النتائج المالية"), "{extracted:?}");
        assert!(extracted.contains("صافي الربح 123"), "{extracted:?}");
        assert!(
            extracted.contains("Al Noor Cement → Gulf Bulk Logistics"),
            "{extracted:?}"
        );
    }

    #[test]
    fn pdf_has_mcid_backed_structure_tree_and_table_hierarchy() {
        let dataset = SkillDataset {
            columns: vec![DatasetColumn {
                id: "metric".into(),
                label: "Metric".into(),
                unit: None,
            }],
            rows: vec![vec![CellValue::Text {
                value: "Revenue".into(),
            }]],
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "Exact local evidence".into(),
        };
        let bytes = render("Tagged report", &dataset).unwrap();
        let parsed = LoDocument::load_mem(&bytes).expect("tagged PDF parses");
        let catalog = parsed.catalog().expect("PDF catalog");
        assert!(catalog.get(b"StructTreeRoot").is_ok());
        assert!(
            catalog
                .get(b"MarkInfo")
                .and_then(Object::as_dict)
                .and_then(|mark| mark.get(b"Marked"))
                .and_then(Object::as_bool)
                .expect("marked PDF flag")
        );
        let page_id = *parsed.get_pages().values().next().expect("one page");
        assert!(
            parsed
                .get_dictionary(page_id)
                .expect("page dictionary")
                .get(b"StructParents")
                .is_ok()
        );
        let content = parsed.get_page_content(page_id);
        assert!(String::from_utf8_lossy(&content).contains("/MCID"));
        let tags = parsed
            .objects
            .values()
            .filter_map(|object| object.as_dict().ok())
            .filter_map(|dictionary| dictionary.get(b"S").ok())
            .filter_map(|object| object.as_name().ok())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect::<std::collections::BTreeSet<_>>();
        for required in ["H1", "P", "Table", "TR", "TH", "TD"] {
            assert!(tags.contains(required), "missing {required} from {tags:?}");
        }
    }
}

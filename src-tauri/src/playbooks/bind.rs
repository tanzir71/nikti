use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::concepts;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BoundPlaybook {
    pub id: String,
    pub concept_id: Option<String>,
    pub window: u32,
    pub arabic: bool,
    pub defaults_used: Vec<String>,
}

pub fn concept_answer(
    concept_id: &str,
    window: Option<u32>,
    arabic: bool,
) -> Result<BoundPlaybook, String> {
    let concept =
        concepts::get(concept_id).ok_or_else(|| format!("unknown Saudi concept {concept_id}"))?;
    let defaulted = window.is_none();
    Ok(BoundPlaybook {
        id: "concept_answer".into(),
        concept_id: Some(concept_id.into()),
        window: window.unwrap_or(concept.default_window).clamp(2, 120),
        arabic,
        defaults_used: defaulted
            .then(|| format!("Last {} periods", concept.default_window))
            .into_iter()
            .collect(),
    })
}

pub fn macro_snapshot(arabic: bool) -> BoundPlaybook {
    BoundPlaybook {
        id: "macro_snapshot".into(),
        concept_id: None,
        window: 12,
        arabic,
        defaults_used: Vec::new(),
    }
}

pub fn playbook(
    id: &str,
    concept_id: Option<&str>,
    window: Option<u32>,
    arabic: bool,
) -> Result<BoundPlaybook, String> {
    let definition = super::schema::get(id).ok_or_else(|| format!("unknown playbook {id}"))?;
    let default_window = concept_id
        .and_then(concepts::get)
        .map_or(12, |concept| concept.default_window);
    Ok(BoundPlaybook {
        id: definition.id.clone(),
        concept_id: concept_id.map(str::to_owned),
        window: window.unwrap_or(default_window).clamp(2, 120),
        arabic,
        defaults_used: window
            .is_none()
            .then(|| format!("Last {default_window} periods"))
            .into_iter()
            .collect(),
    })
}

pub fn matches_macro_snapshot(input: &str) -> bool {
    let normalized = concepts::lexicon::normalize(input);
    [
        "how is the saudi economy doing",
        "saudi economy",
        "saudi macro snapshot",
        "economic outlook saudi",
        "وضع الاقتصاد السعودي",
        "كيف حال الاقتصاد السعودي",
        "الاقتصاد السعودي",
    ]
    .iter()
    .any(|phrase| concepts::lexicon::contains_phrase(&normalized, phrase))
}

pub fn matched_playbook(input: &str) -> Option<&'static str> {
    let normalized = concepts::lexicon::normalize(input);
    let has = |phrases: &[&str]| {
        phrases
            .iter()
            .any(|phrase| concepts::lexicon::contains_phrase(&normalized, phrase))
    };
    if has(&[
        "check the auditor",
        "auditor registration",
        "is the auditor registered",
        "تحقق من المراجع",
        "تسجيل المراجع",
    ]) {
        return Some("auditor_check");
    }
    if has(&[
        "counterparty licence",
        "counterparty license",
        "licences of counterparties",
        "licenses of counterparties",
        "تراخيص الاطراف",
        "ترخيص الطرف المقابل",
    ]) {
        return Some("counterparty_licences");
    }
    if has(&[
        "growing faster than its sector",
        "growth versus sector",
        "growth vs sector",
        "النمو مقارنة بالقطاع",
    ]) {
        return Some("growth_vs_sector");
    }
    if has(&[
        "government dependence",
        "government exposure",
        "التعرض الحكومي",
        "الاعتماد على الحكومة",
    ]) {
        return Some("government_exposure");
    }
    if has(&[
        "interest costs vs saibor",
        "interest cost versus saibor",
        "rate environment",
        "بيئة اسعار الفائدة",
        "تكلفة الفائدة مقابل سايبور",
    ]) {
        return Some("rate_environment");
    }
    if has(&[
        "operating environment",
        "sector environment",
        "market and sector context",
        "سياق السوق والقطاع",
        "بيئة التشغيل",
    ]) {
        return Some("sector_environment");
    }
    if has(&[
        "government budget",
        "budget deficit",
        "government spending",
        "fiscal tracker",
        "عجز الميزانية",
        "الانفاق الحكومي",
        "المالية العامة",
    ]) {
        return Some("fiscal_tracker");
    }
    if has(&[
        "what does the companies law say",
        "companies law",
        "regulation lookup",
        "what do the regulations say",
        "ماذا يقول نظام الشركات",
        "متطلبات الافصاح",
        "البحث في الانظمة",
    ]) {
        return Some("regulation_lookup");
    }
    if has(&[
        "what changed",
        "what is new in official data",
        "new official data",
        "ما الجديد في البيانات الرسمية",
        "ما الذي تغير",
    ]) {
        return Some("what_changed");
    }
    if has(&[
        "by category",
        "by region",
        "breakdown",
        "حسب الفئة",
        "حسب المنطقة",
        "تفصيل المؤشر",
    ]) {
        return Some("facet_breakdown");
    }
    if has(&[" versus ", " vs ", "compare", "مقارنة", " مقابل "]) {
        return Some("concept_compare");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_playbook_triggers_are_bilingual_and_specific() {
        assert_eq!(
            matched_playbook("What does the Companies Law say about related parties?"),
            Some("regulation_lookup")
        );
        assert_eq!(matched_playbook("عجز الميزانية"), Some("fiscal_tracker"));
        assert_eq!(matched_playbook("Saudi inflation"), None);
    }
}

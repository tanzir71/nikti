use crate::{
    concepts,
    contracts::{FollowUp, FollowUpAction, FollowUpCategory, FollowUpCost, FollowUpReadiness},
};

pub fn candidate_follow_ups(
    selected: &str,
    candidates: &[crate::concepts::resolve::ConceptCandidate],
    arabic: bool,
) -> Vec<FollowUp> {
    candidates
        .iter()
        .filter(|candidate| candidate.id != selected)
        .take(4)
        .map(|candidate| FollowUp {
            id: format!("playbook:{selected}:alternative:{}", candidate.id),
            label: candidate.label.clone(),
            detail: if arabic {
                "استخدم هذا المعنى بدلاً من الافتراضي".into()
            } else {
                "Use this interpretation instead".into()
            },
            category: FollowUpCategory::Explore,
            action: FollowUpAction::Ask {
                text: candidate.label.clone(),
                frame: None,
            },
            readiness: FollowUpReadiness::Ready {
                expected: Some(if arabic {
                    "فوري · بيانات محلية".into()
                } else {
                    "Instant · local data".into()
                }),
            },
            cost: FollowUpCost::Instant,
            template_id: "saudi.alternative_concept".into(),
        })
        .collect()
}

pub fn concept_follow_ups(concept_id: &str, arabic: bool) -> Vec<FollowUp> {
    let Some(concept) = concepts::get(concept_id) else {
        return Vec::new();
    };
    let mut ids = concept
        .related
        .iter()
        .filter_map(|id| concepts::get(id))
        .take(3)
        .collect::<Vec<_>>();
    if ids.is_empty() && concept_id != "inflation_cpi" {
        if let Some(inflation) = concepts::get("inflation_cpi") {
            ids.push(inflation);
        }
    }
    let mut follow_ups = ids
        .into_iter()
        .map(|related| FollowUp {
            id: format!("playbook:{concept_id}:{}", related.id),
            label: if arabic {
                related.label_ar.clone()
            } else {
                related.label_en.clone()
            },
            detail: if arabic {
                "اعرض السلسلة المرتبطة".into()
            } else {
                "Open the related official series".into()
            },
            category: FollowUpCategory::Explore,
            action: FollowUpAction::Ask {
                text: if arabic {
                    related.label_ar.clone()
                } else {
                    related.label_en.clone()
                },
                frame: None,
            },
            readiness: FollowUpReadiness::Ready {
                expected: Some("Instant · local data".into()),
            },
            cost: FollowUpCost::Instant,
            template_id: "saudi.related_concept".into(),
        })
        .collect::<Vec<_>>();
    follow_ups.push(FollowUp {
        id: format!("playbook:{concept_id}:longer"),
        label: if arabic {
            "فترة أطول".into()
        } else {
            "Last 10 years".into()
        },
        detail: if arabic {
            "اعرض فترة زمنية أطول".into()
        } else {
            "Show a longer history from the same source".into()
        },
        category: FollowUpCategory::Deepen,
        action: FollowUpAction::Ask {
            text: format!("{} last 10 years", concept.label_en),
            frame: None,
        },
        readiness: FollowUpReadiness::Ready {
            expected: Some("Instant · local data".into()),
        },
        cost: FollowUpCost::Instant,
        template_id: "saudi.longer_window".into(),
    });
    follow_ups.truncate(5);
    follow_ups
}

pub fn generic_follow_ups(playbook_id: &str, arabic: bool) -> Vec<FollowUp> {
    [
        (
            "macro_snapshot",
            if arabic {
                "لمحة عن الاقتصاد السعودي"
            } else {
                "Saudi macro snapshot"
            },
        ),
        (
            "inflation_cpi",
            if arabic {
                "التضخم"
            } else {
                "Saudi inflation"
            },
        ),
    ]
    .into_iter()
    .map(|(target, label)| FollowUp {
        id: format!("playbook:{playbook_id}:{target}"),
        label: label.into(),
        detail: if arabic {
            "متاح فوراً من البيانات المحلية".into()
        } else {
            "Available instantly from local data".into()
        },
        category: FollowUpCategory::Explore,
        action: FollowUpAction::Ask {
            text: label.into(),
            frame: None,
        },
        readiness: FollowUpReadiness::Ready {
            expected: Some(if arabic {
                "فوري · بيانات محلية".into()
            } else {
                "Instant · local data".into()
            }),
        },
        cost: FollowUpCost::Instant,
        template_id: format!("saudi.{target}"),
    })
    .collect()
}

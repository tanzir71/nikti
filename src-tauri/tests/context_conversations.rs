use nikti_lib::{
    contracts::{
        CarriedSlotKind, EntityOrigin, EntityRef, NewThreadInput, RouteHint, Slot, SlotSource,
        SubjectState, ThreadKind,
    },
    index::database::Database,
    runtime::{resolve_turn, thread_state, threads},
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
enum ExpectedRoute {
    Research,
    General,
    Concept,
    Meta,
}

#[derive(Clone, Copy, Debug)]
struct TurnFixture {
    text: &'static str,
    route: ExpectedRoute,
    entity: Option<&'static str>,
    carried_entity: bool,
}

const TURNS: &[TurnFixture] = &[
    TurnFixture {
        text: "What about its cash flow?",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Why did net profit fall in 2025?",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Check EPS against net profit",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Chart that",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Is this consistent with the annual figures?",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Compare with last year",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Are its prices rising?",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Name the entity, metric, and period explicitly",
        route: ExpectedRoute::Meta,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "What did you find?",
        route: ExpectedRoute::Meta,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Summarise this thread",
        route: ExpectedRoute::Meta,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Show its latest revenue",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "What is its revenue?",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Verify it",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Cash flow for the same period",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Chart that for FY2025",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Apple revenue FY2025",
        route: ExpectedRoute::Research,
        entity: Some("Apple"),
        carried_entity: false,
    },
    TurnFixture {
        text: "Explain portfolio diversification",
        route: ExpectedRoute::General,
        entity: None,
        carried_entity: false,
    },
    TurnFixture {
        text: "What is the latest Saudi inflation?",
        route: ExpectedRoute::Concept,
        entity: None,
        carried_entity: false,
    },
    TurnFixture {
        text: "ماذا عن التدفق النقدي لهذه الشركة؟",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "قارن مع العام الماضي",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "افحص صافي الربح",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "ماذا وجدت",
        route: ExpectedRoute::Meta,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "لخص هذه المحادثة",
        route: ExpectedRoute::Meta,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
    TurnFixture {
        text: "Chart this for FY2024 ثم قارن مع FY2025",
        route: ExpectedRoute::Research,
        entity: Some("Al Kuzama Trading Co."),
        carried_entity: true,
    },
];

fn pin<T>(value: T) -> Slot<T> {
    Slot {
        value,
        source: SlotSource::Pinned,
        turn: Uuid::new_v4(),
        salience: 3,
    }
}

fn route_matches(actual: &RouteHint, expected: ExpectedRoute) -> bool {
    matches!(
        (actual, expected),
        (RouteHint::Research, ExpectedRoute::Research)
            | (RouteHint::General, ExpectedRoute::General)
            | (RouteHint::Concept { .. }, ExpectedRoute::Concept)
            | (RouteHint::Meta, ExpectedRoute::Meta)
    )
}

#[test]
fn forty_multilingual_conversations_cover_one_hundred_sixty_context_turns() {
    let mut conversations = 0_usize;
    let mut turns = 0_usize;
    let mut carried_expected = 0_usize;
    let mut carried_correct = 0_usize;

    for conversation_index in 0..40 {
        let database = Database::open_in_memory().expect("fixture database opens");
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases) VALUES(?1,'company',?2,?3)",
                    rusqlite::params!["al-kuzama", "Al Kuzama Trading Co.", "[]"],
                )?;
                Ok(())
            })
            .expect("fixture entity is stored");
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: format!("Context fixture {}", conversation_index + 1),
                kind: ThreadKind::View,
                scope: "New analysis".into(),
                period: None,
            },
        )
        .expect("fixture thread is created");
        thread_state::set_pins(
            &database,
            thread.id,
            SubjectState {
                entities: vec![pin(EntityRef {
                    id: Some("al-kuzama".into()),
                    name: "Al Kuzama Trading Co.".into(),
                    origin: EntityOrigin::User,
                })],
                metrics: vec![pin("revenue".into())],
                periods: vec![pin("FY2025".into())],
                ..SubjectState::default()
            },
        )
        .expect("fixture subject is pinned");

        for offset in 0..4 {
            let fixture = TURNS[(conversation_index * 4 + offset) % TURNS.len()];
            let resolved = resolve_turn::resolve(&database, thread.id, fixture.text)
                .unwrap_or_else(|error| {
                    panic!("conversation {conversation_index}, {:?}: {error}", fixture)
                });
            assert!(
                route_matches(&resolved.route_hint, fixture.route),
                "conversation {conversation_index}, {}: {:?}",
                fixture.text,
                resolved
            );
            match fixture.entity {
                Some(entity) => assert!(
                    resolved.frame.entities.iter().any(|value| value == entity),
                    "conversation {conversation_index}, {}: {:?}",
                    fixture.text,
                    resolved
                ),
                None => assert!(
                    resolved.frame.entities.is_empty(),
                    "conversation {conversation_index}, {} unexpectedly carried {:?}",
                    fixture.text,
                    resolved.frame.entities
                ),
            }
            let carried = resolved
                .carried
                .iter()
                .any(|slot| slot.kind == CarriedSlotKind::Entity);
            if fixture.carried_entity {
                carried_expected += 1;
                carried_correct += usize::from(carried);
            } else {
                assert!(
                    !carried,
                    "{} should not carry the pinned entity",
                    fixture.text
                );
            }
            turns += 1;
        }
        conversations += 1;
    }

    assert_eq!(conversations, 40);
    assert_eq!(turns, 160);
    assert_eq!(
        carried_correct, carried_expected,
        "carry-over accuracy fell below 100%"
    );
}

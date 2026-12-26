use rusqlite::OptionalExtension;
use uuid::Uuid;

use crate::{
    contracts::{
        DiscoveryKind, Intent, IntentFrame, MetricId, QuestionMode, RoutedInput,
        SurveillanceAction, ThreadKind,
    },
    index::database::Database,
    skills,
};

use super::{terminal, threads};

const MNEMONICS: &[&str] = &[
    "DATASET", "DES", "FA", "CP", "VS", "CYCLE", "CONC", "COVERAGE", "REPORT", "DOC", "CHECK",
    "RECON", "SOURCES", "TRACE", "FRESH", "DIFF", "WHY", "VERIFY",
];

pub fn route(database: &Database, thread_id: Uuid, text: &str) -> Result<RoutedInput, String> {
    route_with_catalogue(database, None, thread_id, text)
}

pub fn route_with_catalogue(
    database: &Database,
    catalogue_database: Option<&Database>,
    thread_id: Uuid,
    text: &str,
) -> Result<RoutedInput, String> {
    let thread = threads::get(database, thread_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "thread was not found".to_owned())?;
    let input = text.trim();
    if input.is_empty() {
        return Err("input cannot be empty".into());
    }

    if let Some(command) = explicit_terminal(input) {
        let parsed = terminal::parse(&command).map_err(|error| error.to_string())?;
        return Ok(RoutedInput::Terminal { parsed });
    }

    if let Some((skill_id, request)) = slash_skill(input) {
        let plan = skills::plan::plan(database, thread_id, skill_id, request)
            .map_err(|error| error.to_string())?;
        return Ok(RoutedInput::Skill { plan });
    }

    // Sources carries an exact identity in the editable draft. Do not resolve it
    // again by fuzzy title matching (publishers can use identical titles).
    if let Some(document_id) = crate::coverage::publications::selected_document(input) {
        let reference = catalogue_database.ok_or("Public document library unavailable")?;
        if crate::coverage::publications::preview(reference, document_id, 0, 1)?.total == 0 {
            return Err("Selected publication has no readable content on this device".into());
        }
        let mut selected_frame = frame(input, "");
        selected_frame.sources = vec![format!("document:{document_id}"), "saudi_pack".into()];
        selected_frame.confidence = 1.0;
        return Ok(RoutedInput::Question {
            frame: selected_frame,
            mode: QuestionMode::Research,
            discovery: None,
        });
    }
    if let Some(reference) = catalogue_database
        && let Some((_, tail)) = input.split_once("[dataset:")
        && let Some((dataset_id, _)) = tail.split_once(']')
    {
        let dataset = crate::coverage::catalogue::get(reference, dataset_id)?
            .ok_or_else(|| format!("Selected dataset {dataset_id} was not found"))?;
        return Ok(RoutedInput::Dataset {
            hit: crate::coverage::CatalogueSearchHit {
                publisher_chain: crate::coverage::search::publisher_chain(&dataset),
                dataset,
                score: 1.0,
                host_state: crate::coverage::HostState::Unknown,
            },
        });
    }

    if thread.kind == ThreadKind::Surveillance {
        if let Some(action) = surveillance_action(input) {
            return Ok(RoutedInput::Surveillance { action });
        }
    }

    // All implicit routes share the same standalone turn. Explicit terminal and
    // slash commands above are already self-contained by construction.
    let resolved = super::resolve_turn::resolve(database, thread_id, input)?;
    let resolved_input = resolved.standalone.as_str();

    let selection = skills::select::select(resolved_input);
    if imperative(input) {
        if selection.confidence >= 0.72 {
            if let Some(skill_id) = selection.skill_id.as_deref() {
                let plan = skills::plan::plan(database, thread_id, skill_id, resolved_input)
                    .map_err(|error| error.to_string())?;
                return Ok(RoutedInput::Skill { plan });
            }
        }
        if !selection.alternatives.is_empty() {
            return Ok(RoutedInput::SkillChoice { selection });
        }
    }

    if let Some(catalogue_database) = catalogue_database
        && catalogue_request(resolved_input)
    {
        if coverage_request(resolved_input) {
            return Ok(RoutedInput::Coverage {
                card: crate::coverage::search::coverage_for(
                    catalogue_database,
                    &coverage_topic(resolved_input),
                    contains_arabic(resolved_input),
                )?,
            });
        }
        let hits = crate::coverage::search::search(catalogue_database, resolved_input, 5)?;
        if let Some(top) = hits.first()
            && top.score >= 0.6
        {
            let close = hits
                .iter()
                .take_while(|hit| hit.score * 1.25 >= top.score)
                .cloned()
                .collect::<Vec<_>>();
            if close.len() == 1 {
                return Ok(RoutedInput::Dataset {
                    hit: close.into_iter().next().expect("one catalogue hit"),
                });
            }
            return Ok(RoutedInput::DatasetChoice { hits: close });
        }
    }

    let discovery = discovery_kind(&normalize(input));
    let mut frame = resolved.frame;
    let mode = if discovery.is_some() {
        frame.sources.clear();
        frame.confidence = 1.0;
        QuestionMode::Discovery
    } else {
        match resolved.route_hint {
            crate::contracts::RouteHint::Research
            | crate::contracts::RouteHint::Concept { .. }
            | crate::contracts::RouteHint::Playbook { .. }
            | crate::contracts::RouteHint::Macro => QuestionMode::Research,
            crate::contracts::RouteHint::Clarify => QuestionMode::Clarification,
            crate::contracts::RouteHint::General | crate::contracts::RouteHint::Meta => {
                QuestionMode::General
            }
        }
    };
    Ok(RoutedInput::Question {
        frame,
        mode,
        discovery,
    })
}

fn coverage_request(input: &str) -> bool {
    let value = normalize(input);
    contains_any(
        &value,
        &[
            "what data",
            "what's available",
            "what is available",
            "available data",
            "ما البيانات المتوفرة",
            "ما هي البيانات المتوفرة",
            "هل توجد بيانات",
            "البيانات المتاحة",
        ],
    )
}

fn catalogue_request(input: &str) -> bool {
    let value = normalize(input);
    coverage_request(input)
        || contains_any(
            &value,
            &[
                "dataset",
                "data on",
                "data about",
                "mortgage",
                "credit",
                "insurance",
                "بيانات",
                "الرهن",
                "ائتمان",
                "الائتمان",
                "تأمين",
            ],
        )
}

fn coverage_topic(input: &str) -> String {
    let value = normalize(input);
    [
        "what data is there on",
        "what data is there about",
        "what data",
        "what's available on",
        "what is available on",
        "ما البيانات المتوفرة عن",
        "ما البيانات المتوفرة",
        "هل توجد بيانات عن",
        "هل توجد بيانات",
    ]
    .iter()
    .fold(value, |topic, prefix| topic.replace(prefix, " "))
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

fn contains_arabic(value: &str) -> bool {
    value
        .chars()
        .any(|character| ('\u{0600}'..='\u{06FF}').contains(&character))
}

/// The same classification drives preparation, generation, and retries. General
/// concepts never need an empty evidence lookup to "qualify" for conversation.
pub fn question(
    database: &Database,
    thread_id: Uuid,
    input: &str,
) -> Result<(QuestionMode, IntentFrame, Option<DiscoveryKind>), String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("input cannot be empty".into());
    }
    if let Some(document_id) = crate::coverage::publications::selected_document(input) {
        let mut selected_frame = frame(input, "");
        selected_frame.sources = vec![format!("document:{document_id}"), "saudi_pack".into()];
        selected_frame.confidence = 1.0;
        return Ok((QuestionMode::Research, selected_frame, None));
    }
    if let Some(discovery) = discovery_kind(&normalize(input)) {
        let mut frame = frame(input, "");
        frame.sources.clear();
        frame.confidence = 1.0;
        return Ok((QuestionMode::Discovery, frame, Some(discovery)));
    }
    let resolved = super::resolve_turn::resolve(database, thread_id, input)?;
    let mode = match resolved.route_hint {
        crate::contracts::RouteHint::Research
        | crate::contracts::RouteHint::Concept { .. }
        | crate::contracts::RouteHint::Playbook { .. }
        | crate::contracts::RouteHint::Macro => QuestionMode::Research,
        crate::contracts::RouteHint::Clarify => QuestionMode::Clarification,
        crate::contracts::RouteHint::General | crate::contracts::RouteHint::Meta => {
            QuestionMode::General
        }
    };
    Ok((mode, resolved.frame, None))
}

#[allow(dead_code)]
fn legacy_question(
    database: &Database,
    thread_id: Uuid,
    input: &str,
) -> Result<(QuestionMode, IntentFrame, Option<DiscoveryKind>), String> {
    let thread = threads::get(database, thread_id)
        .map_err(|error| error.to_string())?
        .ok_or("thread was not found")?;
    let value = normalize(input);
    let mut parsed = frame(input, "");
    let discovery = discovery_kind(&value);
    if let Some(kind) = discovery {
        parsed.sources.clear();
        parsed.confidence = 1.0;
        return Ok((QuestionMode::Discovery, parsed, Some(kind)));
    }
    let (names, previous, previous_mode) = database.with_connection(|connection| {
        let mut statement = connection.prepare("SELECT id,canonical_name,aliases FROM entities WHERE kind='company'")?;
        let names = statement.query_map([], |row| Ok((row.get::<_,String>(0)?, row.get::<_,String>(1)?, row.get::<_,String>(2)?)))?.collect::<Result<Vec<_>,_>>()?;
        let mut statement = connection.prepare("SELECT content FROM thread_messages WHERE thread_id=?1 AND role='user' AND trim(content)<>trim(?2) ORDER BY ordinal DESC LIMIT 6")?;
        let previous = statement.query_map(rusqlite::params![thread_id.to_string(),input], |row| row.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()?;
        let previous_mode = connection.query_row("SELECT response.mode FROM thread_messages message JOIN thread_message_response response ON response.message_id=message.id WHERE message.thread_id=?1 AND message.role='assistant' ORDER BY message.ordinal DESC LIMIT 1", [thread_id.to_string()], |row| row.get::<_,String>(0)).optional()?;
        Ok((names,previous,previous_mode))
    }).map_err(|error| error.to_string())?;
    let matches = |query: &str| -> Vec<String> {
        let haystack = format!(
            " {} ",
            normalize(query)
                .replace(|c: char| !c.is_alphanumeric(), " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        );
        names
            .iter()
            .filter_map(|(_, name, encoded)| {
                let aliases: Vec<String> = serde_json::from_str(encoded).unwrap_or_default();
                std::iter::once(name.as_str())
                    .chain(aliases.iter().map(String::as_str))
                    .any(|candidate| {
                        let candidate = normalize(candidate)
                            .replace(|c: char| !c.is_alphanumeric(), " ")
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        candidate.chars().count() >= 2
                            && haystack.contains(&format!(" {candidate} "))
                    })
                    .then(|| name.clone())
            })
            .collect()
    };
    parsed.entities = matches(input);
    let education = contains_any(
        &value,
        &[
            "explain",
            "define",
            "what is",
            "what are",
            "how does",
            "how do",
            "how to",
            "walk me through",
            "talk me through",
            "help me understand",
            "teach me",
            "describe",
            "tell me about",
            "overview",
            "learn about",
            "meaning of",
            "introduction to",
            "discuss",
            "difference between",
            "اشرح",
            "ما هو",
            "ما هي",
        ],
    ) || [
        "why ",
        "how ",
        "what makes ",
        "when ",
        "can ",
        "could ",
        "should ",
        "would ",
        "does ",
        "do ",
        "is ",
        "are ",
    ]
    .iter()
    .any(|prefix| value.starts_with(prefix));
    let followup = contains_words(
        &format!(" {value} "),
        &[
            " it ",
            " its ",
            " that company",
            " this company",
            " them ",
            " those ",
            "what about",
            "and what",
            "and its",
            "what stands out",
        ],
    );
    if parsed.entities.is_empty()
        && (!parsed.metrics.is_empty()
            || contains_words(
                &value,
                &[
                    "price",
                    "shares",
                    "stock",
                    "earnings",
                    "profits",
                    "financials",
                ],
            ))
    {
        if let Some(candidate) = public_entity_candidate(input) {
            parsed.entities.push(candidate);
            parsed.confidence = 0.6;
        }
    }
    if (followup || (!education && !parsed.metrics.is_empty()))
        && previous_mode.as_deref() != Some("general")
    {
        if parsed.entities.is_empty() {
            parsed.entities = names
                .iter()
                .filter(|(id, name, _)| {
                    *id == thread.scope || normalize(name) == normalize(&thread.scope)
                })
                .map(|(_, name, _)| name.clone())
                .collect();
            if parsed.entities.is_empty() {
                for prior in &previous {
                    parsed.entities = matches(prior);
                    if !parsed.entities.is_empty() {
                        break;
                    }
                }
            }
        }
        if followup && parsed.countries.is_empty() {
            if let Some(prior) = previous
                .iter()
                .map(|text| frame(text, ""))
                .find(|frame| !frame.countries.is_empty())
            {
                parsed.countries = prior.countries;
            }
        }
    }
    parsed.entities.sort();
    parsed.entities.dedup();
    parsed.entities.truncate(4);
    let data_request = contains_words(
        &value,
        &[
            "latest",
            "current",
            "today",
            "our",
            "my portfolio",
            "attached",
            "this document",
            "this filing",
            "these companies",
        ],
    ) || (!education
        && contains_words(&value, &["price", "portfolio", "filing"]))
        || !parsed.periods.is_empty()
        || (!parsed.countries.is_empty() && !parsed.metrics.is_empty());
    let mode = if !parsed.entities.is_empty() || data_request {
        QuestionMode::Research
    } else if !parsed.metrics.is_empty()
        && contains_words(&value, &["its", "their", "that company", "this company"])
        && previous_mode.as_deref() != Some("general")
    {
        QuestionMode::Clarification
    } else if education || (followup && previous_mode.as_deref() == Some("general")) {
        QuestionMode::General
    } else if (followup || (!education && !parsed.metrics.is_empty()))
        && previous_mode.as_deref() != Some("general")
    {
        QuestionMode::Clarification
    } else {
        QuestionMode::General
    };
    if mode == QuestionMode::Research && parsed.intent == Intent::Concept {
        parsed.intent = Intent::Lookup;
    }
    if mode == QuestionMode::General {
        parsed.intent = Intent::Concept;
        parsed.sources.clear();
        parsed.confidence = if education { 0.9 } else { 0.65 };
    } else if mode == QuestionMode::Clarification {
        parsed.sources.clear();
        parsed.confidence = 0.4;
    }
    Ok((mode, parsed, None))
}

pub(crate) fn public_entity_candidate(input: &str) -> Option<String> {
    // Public companies need not exist in the local catalog. Retain an explicitly
    // written proper name; the connector, not this parser, resolves its identity.
    let stop = [
        "stock",
        "stocks",
        "shares",
        "share",
        "discovery",
        "it",
        "its",
        "their",
        "them",
        "those",
        "keep",
        "brief",
        "briefly",
        "me",
        "through",
        "describe",
        "give",
        "outline",
        "overview",
        "introduction",
        "discuss",
        "could",
        "should",
        "would",
        "operating",
        "investing",
        "financing",
        "free",
        "working",
        "capital",
        "liquidity",
        "profitability",
        "ratio",
        "ratios",
        "balance",
        "sheet",
        "earnings",
        "valuation",
        "cost",
        "equity",
        "return",
        "returns",
        "gross",
        "margin",
        "ebitda",
        "ebit",
        "financial",
        "negative",
        "positive",
        "investment",
        "investments",
        "walk",
        "talk",
        "help",
        "teach",
        "understand",
        "assess",
        "assessing",
        "interest",
        "i",
        "we",
        "can",
        "when",
        "what",
        "which",
        "show",
        "tell",
        "give",
        "compare",
        "explain",
        "why",
        "how",
        "for",
        "of",
        "about",
        "in",
        "the",
        "a",
        "an",
        "company",
        "revenue",
        "sales",
        "net",
        "income",
        "profit",
        "cash",
        "flow",
        "total",
        "assets",
        "gdp",
        "inflation",
        "cpi",
        "fx",
        "lei",
        "policy",
        "rate",
        "rates",
        "saudi",
        "arabia",
        "usa",
        "united",
        "states",
        "latest",
        "current",
        "fy",
        "is",
        "are",
        "does",
        "do",
        "please",
        "check",
        "chart",
        "plot",
        "verify",
        "reconcile",
        "list",
        "find",
        "run",
        "open",
        "draft",
        "export",
        "track",
        "watch",
        "eps",
        "roe",
        "roa",
        "roic",
        "oci",
        "tci",
        "npl",
        "car",
        "p/e",
        "yoy",
        "qoq",
    ];
    let words = input
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| !c.is_alphanumeric())
                .trim_end_matches("'s")
        })
        .filter(|word| {
            let normalized = normalize(word);
            word.chars().next().is_some_and(char::is_uppercase)
                && !stop.contains(&normalized.as_str())
                && !word.chars().any(|c| c.is_ascii_digit())
        })
        .collect::<Vec<_>>();
    if words.is_empty() || words.len() > 6 {
        return None;
    }
    let candidate = words.join(" ");
    (candidate.chars().count() >= 2 && candidate.chars().count() <= 160).then_some(candidate)
}

pub fn discovery_kind(value: &str) -> Option<DiscoveryKind> {
    if contains_any(
        value,
        &[
            "what can you do",
            concat!("what can ", crate::brand::product_id!()),
            "how can you help",
            "available skills",
            "available workflows",
            "your capabilities",
        ],
    ) {
        return Some(DiscoveryKind::Capabilities);
    }
    if contains_any(
        value,
        &[
            "available sources",
            "which sources",
            "what sources",
            "data sources",
            "available data",
            "what data do",
            "which data",
        ],
    ) {
        return Some(DiscoveryKind::Sources);
    }
    if contains_any(
        value,
        &[
            "which companies",
            "what companies",
            "list companies",
            "list the companies",
            "available companies",
            "companies are available",
            "company catalog",
            "research companies",
            "الشركات المتاحه",
        ],
    ) && !contains_any(
        value,
        &[
            " with ",
            " above ",
            " below ",
            " highest ",
            " lowest ",
            "revenue",
            "profit",
            "assets",
        ],
    ) {
        return Some(DiscoveryKind::Companies);
    }
    None
}

pub fn preview(database: &Database, thread_id: Uuid, text: &str) -> Result<RoutedInput, String> {
    route(database, thread_id, text)
}

fn explicit_terminal(input: &str) -> Option<String> {
    let mut sections = input.split('|');
    let head = sections.next()?.trim();
    let tokens = head.split_whitespace().collect::<Vec<_>>();
    if tokens.len() < 2 {
        return None;
    }
    let first = tokens[0].to_ascii_uppercase();
    let second = tokens[1].to_ascii_uppercase();
    let rest = sections.map(str::trim).collect::<Vec<_>>();
    let command = if MNEMONICS.contains(&first.as_str()) {
        match first.as_str() {
            "DES" | "CP" | "CYCLE" | "COVERAGE" | "SOURCES" | "FRESH" => {
                format!(
                    "{} {first}",
                    terminal::terminal_symbol(&tokens[1..].join(" "))
                )
            }
            _ => head.to_owned(),
        }
    } else if MNEMONICS.contains(&second.as_str()) {
        head.to_owned()
    } else {
        return None;
    };
    Some(rest.into_iter().fold(command, |mut value, operator| {
        value.push_str(" | ");
        value.push_str(operator);
        value
    }))
}

fn slash_skill(input: &str) -> Option<(&str, &str)> {
    let command = input.strip_prefix('/')?;
    let (skill_id, request) = command.split_once(char::is_whitespace).map_or(
        (command, "Use the current thread scope"),
        |(id, request)| (id, request.trim()),
    );
    (!skill_id.is_empty()).then_some((skill_id, request))
}

fn imperative(input: &str) -> bool {
    let first = normalize(input)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    matches!(
        first.as_str(),
        "build"
            | "run"
            | "export"
            | "make"
            | "draft"
            | "create"
            | "generate"
            | "compare"
            | "analyze"
            | "analyse"
            | "reconcile"
            | "extract"
            | "monitor"
            | "check"
            | "شغل"
            | "قارن"
            | "حلل"
    )
}

fn surveillance_action(input: &str) -> Option<SurveillanceAction> {
    let value = normalize(input);
    if contains_any(&value, &["preflight", "coverage", "blind spot", "جاهزيه"]) {
        Some(SurveillanceAction::Preflight)
    } else if contains_any(&value, &["detect", "scan", "check", "افحص", "كشف"]) {
        Some(SurveillanceAction::Detect)
    } else if contains_any(&value, &["review", "راجع"]) {
        Some(SurveillanceAction::Review)
    } else if contains_any(&value, &["export", "report", "صدر", "تقرير"]) {
        Some(SurveillanceAction::Export)
    } else if contains_any(&value, &["replay", "اعاده"]) {
        Some(SurveillanceAction::Replay)
    } else {
        None
    }
}

pub fn frame(input: &str, thread_scope: &str) -> IntentFrame {
    let value = normalize(input);
    let metrics = metric_ids(&value);
    let countries = country_ids(&value);
    let periods = period_tokens(input);
    let entities = entity_candidates(input, thread_scope, &countries);
    let intent = if contains_any(&value, &["compare", "versus", " vs ", "قارن", "مقارنه"])
    {
        Intent::Compare
    } else if contains_any(&value, &["trend", "over time", "growth", "اتجاه", "نمو"]) {
        Intent::Trend
    } else if contains_any(
        &value,
        &[
            "parent",
            "subsidiar",
            "owner",
            "relationship",
            "المالك",
            "الشركه الام",
        ],
    ) {
        Intent::Relationships
    } else if contains_any(&value, &["screen", "filter", "find companies", "قائمه"]) {
        Intent::Screen
    } else if contains_any(
        &value,
        &["filing", "document", "page", "pdf", "مستند", "تقرير"],
    ) {
        Intent::DocumentQuestion
    } else if entities.is_empty() && countries.is_empty() && metrics.is_empty() {
        Intent::Concept
    } else {
        Intent::Lookup
    };
    let mut sources = vec!["local".to_owned()];
    if metrics.iter().any(|metric| {
        matches!(
            metric,
            MetricId::GdpCurrentUsd
                | MetricId::GdpGrowthReal
                | MetricId::InflationCpi
                | MetricId::PolicyRate
        )
    }) {
        sources.extend(["worldbank".into(), "imf".into()]);
    }
    if metrics.iter().any(|metric| {
        matches!(
            metric,
            MetricId::Revenue | MetricId::NetIncome | MetricId::TotalAssets | MetricId::CashFlow
        )
    }) {
        sources.push("sec_edgar".into());
    }
    if intent == Intent::Relationships || metrics.contains(&MetricId::LegalIdentity) {
        sources.extend(["gleif".into(), "wikidata".into()]);
    }
    if metrics.contains(&MetricId::FxRate) {
        sources.push("ecb_fx".into());
    }
    if metrics.contains(&MetricId::SanctionsStatus) {
        sources.extend(["ofac".into(), "un_sanctions".into()]);
    }
    sources.sort();
    sources.dedup();
    let concepts = crate::concepts::resolve::resolve(input)
        .candidates
        .into_iter()
        .map(|candidate| candidate.id)
        .collect::<Vec<_>>();
    if !concepts.is_empty() && countries.iter().any(|country| country == "SAU") {
        sources.clear();
        sources.push("saudi_pack".into());
    }
    let confidence = if !metrics.is_empty() || !countries.is_empty() || !entities.is_empty() {
        0.9
    } else {
        0.6
    };
    IntentFrame {
        intent,
        entities,
        metrics,
        concepts,
        periods,
        countries,
        skill: None,
        sources,
        confidence,
    }
}

pub(super) fn metric_ids(value: &str) -> Vec<MetricId> {
    let definitions = [
        (
            MetricId::Revenue,
            &["revenue", "sales", "turnover", "الايرادات", "إيرادات"] as &[&str],
        ),
        (
            MetricId::NetIncome,
            &["net income", "profit", "earnings", "صافي الربح"],
        ),
        (
            MetricId::TotalAssets,
            &["total assets", "assets", "اجمالي الاصول", "إجمالي الأصول"],
        ),
        (MetricId::CashFlow, &["cash flow", "التدفق النقدي"]),
        (
            MetricId::GdpCurrentUsd,
            &["gdp current", "gdp usd", "الناتج المحلي بالدولار"],
        ),
        (
            MetricId::GdpGrowthReal,
            &["gdp growth", "real gdp", "نمو الناتج", "gdp"],
        ),
        (MetricId::InflationCpi, &["inflation", "cpi", "التضخم"]),
        (
            MetricId::PolicyRate,
            &[
                "policy rate",
                "interest rate",
                "repo rate",
                "sama repo",
                "سعر الفائده",
            ],
        ),
        (
            MetricId::FxRate,
            &["exchange rate", "fx", "currency", "سعر الصرف"],
        ),
        (
            MetricId::LegalIdentity,
            &["lei", "legal identity", "الكيان القانوني"],
        ),
        (
            MetricId::ParentRelationship,
            &["parent", "subsidiary", "ultimate parent", "الشركه الام"],
        ),
        (MetricId::SanctionsStatus, &["sanction", "ofac", "عقوبات"]),
    ];
    definitions
        .into_iter()
        .filter_map(|(metric, terms)| contains_words(value, terms).then_some(metric))
        .collect()
}

fn country_ids(value: &str) -> Vec<String> {
    let countries = [
        (
            "SAU",
            &["saudi arabia", "saudi", "ksa", "السعوديه", "السعودية"] as &[&str],
        ),
        (
            "ARE",
            &[
                "united arab emirates",
                "uae",
                "emirati",
                "الامارات",
                "الإمارات",
            ],
        ),
        ("BHR", &["bahrain", "البحرين"]),
        ("KWT", &["kuwait", "الكويت"]),
        ("OMN", &["oman", "عمان"]),
        ("QAT", &["qatar", "قطر"]),
        (
            "USA",
            &["united states", "usa", "american", "الولايات المتحده"],
        ),
    ];
    countries
        .into_iter()
        .filter_map(|(iso3, names)| contains_any(value, names).then_some(iso3.to_owned()))
        .collect()
}

pub(super) fn period_tokens(input: &str) -> Vec<String> {
    regex::Regex::new(r"(?i)\b(?:FY|Q[1-4]\s*|H[12]\s*)?20\d{2}|\bLATEST\b")
        .expect("period regex")
        .find_iter(input)
        .map(|value| value.as_str().to_ascii_uppercase())
        .collect()
}

fn entity_candidates(input: &str, thread_scope: &str, countries: &[String]) -> Vec<String> {
    let normalized = normalize(input);
    let mut entities = Vec::new();
    if countries.is_empty()
        && !thread_scope.trim().is_empty()
        && normalized.contains(&normalize(thread_scope))
    {
        entities.push(thread_scope.trim().to_owned());
    }
    entities.sort();
    entities.dedup();
    entities.truncate(4);
    entities
}

fn contains_words(value: &str, needles: &[&str]) -> bool {
    let words = |text: &str| {
        normalize(text)
            .replace(|c: char| !c.is_alphanumeric(), " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let haystack = format!(" {} ", words(value));
    needles
        .iter()
        .any(|needle| haystack.contains(&format!(" {} ", words(needle))))
}

fn contains_any(value: &str, needles: &[&str]) -> bool {
    needles
        .iter()
        .any(|needle| value.contains(&normalize(needle)))
}

pub fn normalize(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter_map(|character| match character {
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => None,
            'أ' | 'إ' | 'آ' => Some('ا'),
            'ة' => Some('ه'),
            'ى' => Some('ي'),
            '٠' => Some('0'),
            '١' => Some('1'),
            '٢' => Some('2'),
            '٣' => Some('3'),
            '٤' => Some('4'),
            '٥' => Some('5'),
            '٦' => Some('6'),
            '٧' => Some('7'),
            '٨' => Some('8'),
            '٩' => Some('9'),
            other => Some(other),
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::{
            EntityOrigin, EntityRef, NewThreadInput, Slot, SlotSource, SubjectState, ThreadKind,
        },
        runtime::thread_state,
    };

    fn pin<T>(value: T) -> Slot<T> {
        Slot {
            value,
            source: SlotSource::Typed,
            turn: Uuid::new_v4(),
            salience: 1,
        }
    }

    fn thread(database: &Database, kind: ThreadKind) -> Uuid {
        threads::create(
            database,
            NewThreadInput {
                title: "Test".into(),
                kind,
                scope: "Al Noor Cement".into(),
                period: None,
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn routes_mnemonic_first_multiword_scope_to_terminal() {
        let database = Database::open_in_memory().unwrap();
        let routed = route(
            &database,
            thread(&database, ThreadKind::View),
            "DES Al Noor Cement",
        )
        .unwrap();
        assert!(matches!(routed, RoutedInput::Terminal { .. }));
    }
    #[test]
    fn explicit_publication_routes_to_restricted_research_not_a_fuzzy_dataset() {
        let db = Database::open_in_memory().unwrap();
        let reference = Database::open_reference_in_memory().unwrap();
        reference.with_connection(|c|{
            c.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,content_type,byte_len,payload,retrieved_at,origin) VALUES('test-doc','saudi_documents','user-import://test','application/pdf',1,x'25',1,'user_import')",[])?;Ok(())
        }).unwrap();
        let id = crate::library::ingest::persist(
            &reference,
            &crate::library::ingest::LibraryDocument {
                logical_id: "test",
                doc_type: "government_report",
                issuer: "GASTAT",
                period: None,
                language: "en",
                url: "user-import://test",
                canonical_url: None,
                version_date: None,
            },
            "test-doc",
            &[(1, "TEST ONLY: publication content".into())],
        )
        .unwrap();
        let routed = route_with_catalogue(
            &db,
            Some(&reference),
            thread(&db, ThreadKind::View),
            &format!("[document:{id}] Summarise CPI data"),
        )
        .unwrap();
        let RoutedInput::Question { frame, mode, .. } = routed else {
            panic!("Must route selected document to research")
        };
        assert_eq!(mode, QuestionMode::Research);
        assert!(frame.sources.contains(&format!("document:{id}")));
    }

    #[test]
    fn slash_skill_keeps_entities_and_period_in_plan() {
        let database = Database::open_in_memory().unwrap();
        let routed = route(
            &database,
            thread(&database, ThreadKind::View),
            "/peer_comparison Al Rajhi vs SNB FY2023",
        )
        .unwrap();
        let RoutedInput::Skill { plan } = routed else {
            panic!("expected skill")
        };
        assert_eq!(plan.skill_id, "peer_comparison");
        assert_eq!(plan.parameters["period"], "FY2023");
        assert_eq!(plan.parameters["peers"][0], "SNB");
    }

    #[test]
    fn routes_surveillance_verbs_without_model() {
        let database = Database::open_in_memory().unwrap();
        let routed = route(
            &database,
            thread(&database, ThreadKind::Surveillance),
            "افحص المخاطر",
        )
        .unwrap();
        assert_eq!(
            routed,
            RoutedInput::Surveillance {
                action: SurveillanceAction::Detect
            }
        );
    }

    #[test]
    fn builds_macro_frame_from_arabic_and_english() {
        let parsed = frame("نمو GDP في السعودية ٢٠١٩ إلى 2024", "");
        assert!(parsed.metrics.contains(&MetricId::GdpGrowthReal));
        assert_eq!(parsed.countries, ["SAU"]);
        assert_eq!(parsed.periods, ["2024"]);
        assert!(parsed.sources.contains(&"worldbank".into()));
        assert!(parsed.sources.contains(&"imf".into()));
    }

    #[test]
    fn discovery_and_broad_concepts_do_not_require_evidence() {
        let db = Database::open_in_memory().unwrap();
        let id = thread(&db, ThreadKind::View);
        for text in [
            "which companies are available for research",
            "list the companies",
        ] {
            let (mode, _, kind) = question(&db, id, text).unwrap();
            assert_eq!(
                (mode, kind),
                (QuestionMode::Discovery, Some(DiscoveryKind::Companies))
            );
        }
        assert_eq!(
            question(&db, id, "what data sources are available?")
                .unwrap()
                .2,
            Some(DiscoveryKind::Sources)
        );
        assert_eq!(
            question(&db, id, "what can you do?").unwrap().2,
            Some(DiscoveryKind::Capabilities)
        );
        for text in [
            "Walk me through assessing cash flow",
            "Walk me through assessing cash flow. Keep it brief.",
            "Talk me through profitability",
            "Help me understand interest rates",
            "Why does revenue matter?",
            "What is a company?",
            "How do I read a balance sheet?",
            "Describe cash flow",
            "Give me an overview of profitability",
            "Can cash flow be negative?",
            "How does Operating Cash Flow differ from Net Income?",
            "Explain portfolio diversification",
            "What is price discovery?",
            "What is a regulatory filing?",
            "Should I focus on profit or cash flow?",
        ] {
            let (mode, frame, _) = question(&db, id, text).unwrap();
            assert_eq!(mode, QuestionMode::General, "{text}");
            assert!(frame.sources.is_empty());
        }
    }

    #[test]
    fn uses_catalog_aliases_and_previous_company_for_followups() {
        let db = Database::open_in_memory().unwrap();
        db.with_connection(|c| c.execute_batch("INSERT INTO entities(id,kind,canonical_name,aliases) VALUES('example','company','Example Holdings','[\"EXH\"]');")).unwrap();
        let id = thread(&db, ThreadKind::View);
        let (mode, frame, _) = question(&db, id, "Show EXH revenue FY2025").unwrap();
        assert_eq!(mode, QuestionMode::Research);
        assert_eq!(frame.entities, ["Example Holdings"]);
        thread_state::set_pins(
            &db,
            id,
            SubjectState {
                entities: vec![pin(EntityRef {
                    id: Some("example".into()),
                    name: "Example Holdings".into(),
                    origin: EntityOrigin::User,
                })],
                ..SubjectState::default()
            },
        )
        .unwrap();
        let (mode, frame, _) = question(&db, id, "What about its cash flow?").unwrap();
        assert_eq!(mode, QuestionMode::Research);
        assert_eq!(frame.entities, ["Example Holdings"]);
    }

    #[test]
    fn general_followup_uses_typed_concept_state() {
        let db = Database::open_in_memory().unwrap();
        let id = thread(&db, ThreadKind::View);
        thread_state::set_pins(
            &db,
            id,
            SubjectState {
                metrics: vec![pin("cash_flow".into())],
                ..SubjectState::default()
            },
        )
        .unwrap();
        assert_eq!(
            question(&db, id, "What about its relationship to revenue?")
                .unwrap()
                .0,
            QuestionMode::General
        );
        assert_eq!(
            question(&db, id, "What is the current price?").unwrap().0,
            QuestionMode::Clarification
        );
    }

    #[test]
    fn current_data_stays_research_and_ambiguous_metrics_ask_for_scope() {
        let db = Database::open_in_memory().unwrap();
        let id = thread(&db, ThreadKind::View);
        assert_eq!(
            question(&db, id, "What is the latest Saudi inflation?")
                .unwrap()
                .0,
            QuestionMode::Research
        );
        assert_eq!(
            question(&db, id, "revenue").unwrap().0,
            QuestionMode::Clarification
        );
        assert_eq!(
            question(&db, id, "What about its earnings?").unwrap().0,
            QuestionMode::Clarification
        );
        assert_eq!(
            question(&db, id, "What is Apple's share price?").unwrap().0,
            QuestionMode::Research
        );
        let (mode, frame, _) = question(&db, id, "What was Apple revenue FY2025?").unwrap();
        assert_eq!(mode, QuestionMode::Research);
        assert_eq!(frame.entities, ["Apple"]);
        let (mode, frame, _) = question(&db, id, "Explain Apple revenue. Keep it brief.").unwrap();
        assert_eq!(mode, QuestionMode::Research);
        assert_eq!(frame.entities, ["Apple"]);
        assert_eq!(
            question(&db, id, "What is its revenue?").unwrap().0,
            QuestionMode::Clarification
        );
    }
}

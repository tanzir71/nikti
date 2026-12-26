use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub(super) enum Verb {
    When,
    Read,
    Compare,
    Calculate,
    Test,
    Draft,
    Tell,
    Ask,
    Call,
    Fetch,
}
impl Verb {
    pub(super) fn permission(self) -> &'static str {
        match self {
            Self::When => "Trigger",
            Self::Test => "Stops when unsure",
            Self::Ask => "Waits for you",
            Self::Call | Self::Fetch => "Asks you each time",
            Self::Read | Self::Compare | Self::Calculate | Self::Draft | Self::Tell => "Runs alone",
        }
    }
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Trigger {
    Manual,
    Once,
    Interval,
    Folder,
    Filing,
    Figure,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Params {
    pub assumed: bool,
    pub edited: bool,
    pub each: bool,
    pub if_missing: bool,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Step {
    pub verb: Verb,
    pub sentence: String,
    pub permission: String,
    pub params: Params,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    pub(super) title: String,
    pub(super) text: String,
    pub(super) trigger: Trigger,
    pub(super) interval: i64,
    pub(super) at: Option<i64>,
    pub(super) hour: u32,
    pub(super) forms: Vec<String>,
    pub(super) output: String,
    pub(super) questions: Vec<String>,
    pub(super) steps: Vec<Step>,
    pub(super) playbook: Option<String>,
    #[serde(default)]
    pub(super) sanctions: bool,
    #[serde(default)]
    pub(super) refresh_lists: bool,
    #[serde(default)]
    pub(super) sweep: bool,
    #[serde(default)]
    pub(super) covenant: Option<super::covenant::Rule>,
    pub(super) entity_id: Option<String>,
    #[serde(default)]
    pub(super) input: Option<String>,
}

fn step(verb: Verb, text: &str, assumed: bool) -> Step {
    Step {
        verb,
        sentence: text.into(),
        permission: verb.permission().into(),
        params: Params {
            assumed,
            ..Default::default()
        },
    }
}

fn safe(text: &str) -> Result<(), String> {
    static PROHIBITED: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
        r"(?i)\b(buy|sell|trade|short|liquidate|pay|wire|transfer|rebalance|purchase|order shares|place (?:an? )?order|email|e-mail|text them|sms|whatsapp|send|post to (?:slack|teams)|message (?:the|a|my|our|their))\b"
    ).expect("static scope rule")
    });
    if text.trim().is_empty() || text.len() > 4000 {
        return Err("Describe the job in 1 to 4,000 characters.".into());
    }
    if PROHIBITED.is_match(text) {
        return Err("Workflows cannot trade, move money or send messages. Ask for a local review or a draft instead.".into());
    }
    Ok(())
}

pub(super) fn validate(d: &mut Draft) -> Result<(), String> {
    safe(&d.text)?;
    safe(&d.title)?;
    safe(&d.output)?;
    if d.sweep {
        if d.sanctions || d.playbook.is_some() || d.covenant.is_some() {
            return Err("A sweep needs its own workflow.".into());
        }
        if d.steps
            .get(1)
            .is_none_or(|s| s.verb != Verb::Read || s.params.if_missing)
            || d.steps
                .get(2)
                .is_none_or(|s| s.verb != Verb::Test || s.params.if_missing)
        {
            return Err(
                "Keep Read and Test first so the sweep can collect evidence and run checks.".into(),
            );
        }
    }
    if let Some(rule) = &d.covenant {
        if d.sanctions || d.playbook.is_some() {
            return Err(
                "Use a separate workflow to compare reported figures against a limit.".into(),
            );
        }
        if d.steps.iter().any(|step| step.verb == Verb::Compare) {
            return Err("Use a separate workflow to compare filing periods.".into());
        }
        rule.terms()?;
    }
    if (d.sanctions || d.covenant.is_some())
        && !d
            .steps
            .iter()
            .any(|s| s.verb == Verb::Test && !s.params.if_missing)
    {
        return Err("Keep a Test step to review the results.".into());
    }
    if d.refresh_lists && !d.sanctions {
        return Err("List refresh belongs to a sanctions rescreen.".into());
    }
    if d.sanctions && d.playbook.is_some() {
        return Err("Use separate workflows for screening and public indicators.".into());
    }
    if d.sanctions
        && d.steps
            .iter()
            .any(|s| matches!(s.verb, Verb::Calculate | Verb::Compare))
    {
        return Err("A sanctions rescreen compares names with the current lists. Use a separate workflow for period changes.".into());
    }
    if let Some(id) = d.playbook.as_deref() {
        crate::playbooks::schema::get(id).ok_or("Choose a catalogue playbook.")?;
    }
    if d.input
        .as_ref()
        .is_some_and(|value| value.len() > 300 || value.chars().any(char::is_control))
    {
        return Err("Use a single line of up to 300 bytes for the playbook input.".into());
    }
    if d.steps.is_empty()
        || d.steps.len() > 40
        || d.steps[0].verb != Verb::When
        || d.steps.iter().skip(1).any(|s| s.verb == Verb::When)
    {
        return Err("Start with one trigger and keep the workflow to 40 steps.".into());
    }
    if d.hour > 23
        || !(3600..=31536000).contains(&d.interval)
        || (d.trigger == Trigger::Once && d.at.is_none())
    {
        return Err("Choose a date or a valid interval of at least one hour.".into());
    }
    if d.questions.len() > 100 || d.forms.len() > 10 || d.forms.iter().any(|s| s.len() > 25) {
        return Err("Reduce the list of questions or forms.".into());
    }
    for q in &d.questions {
        safe(q)?;
    }
    for s in &mut d.steps {
        safe(&s.sentence)?;
        s.permission = s.verb.permission().into();
    }
    Ok(())
}

#[tauri::command]
pub fn workflow_draft(text: String) -> Result<Draft, String> {
    use Verb::*;
    safe(&text)?;
    let input = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|s| input.contains(s));
    let playbook = crate::playbooks::catalogue().iter().find(|p| {
        input.contains(&p.title.en.to_lowercase()) || input.contains(&p.id.replace('_', " "))
    });
    let sanctions = playbook.is_none() && has(&["sanction", "rescreen", "ofac"]);
    let covenant = !sanctions && playbook.is_none() && has(&["covenant"]);
    let sweep = !sanctions
        && !covenant
        && playbook.is_none()
        && !has(&["disclosure"])
        && has(&["sweep", "monitor the watchlist"]);
    let (title, read, test, output) = if let Some(p) = playbook {
        (
            p.title.en.as_str(),
            "the local observations for this playbook",
            "the available observations for missing periods",
            "a table with source references",
        )
    } else if sanctions {
        (
            "Sanctions rescreen",
            "the watchlist and the OFAC and UN lists",
            "the recorded name matches for unresolved identity",
            "a screening review table",
        )
    } else if covenant {
        (
            "Covenant test",
            "the resolved figure for the selected reporting period",
            "the figure against my limit and flag missing evidence",
            "a covenant review table",
        )
    } else if has(&["disclosure"]) {
        (
            "Disclosure watch",
            "new disclosures and the preceding filing",
            "the disclosure claims against filing evidence",
            "a disclosure change note",
        )
    } else if sweep {
        (
            "Watchlist sweep",
            "the watchlist, watched files and enabled public sources",
            "each company for outstanding checks",
            "a watchlist findings table",
        )
    } else if has(&["result", "earnings"]) && !has(&["claim"]) {
        (
            "Results note",
            "the latest results and the preceding period",
            "the reported figures against their sources",
            "a results note",
        )
    } else {
        (
            "Quarterly claim check",
            "the filing and the latest call transcript, and list every claim with a number",
            "each claim against the filed figures",
            "a memo update and a claims table",
        )
    };
    let trigger = if has(&["folder", "file arrives", "file is added"]) {
        Trigger::Folder
    } else if has(&["figure changes", "metric changes", "tracked figure"]) {
        Trigger::Figure
    } else if has(&[
        "company files",
        "files a",
        "when a filing",
        "new filing",
        "disclosure watch",
    ]) {
        Trigger::Filing
    } else if has(&["every ", "weekly", "daily", "monthly", "quarterly"]) && !has(&["every claim"])
    {
        Trigger::Interval
    } else {
        Trigger::Manual
    };
    let interval = if has(&["weekly", "every week"]) {
        604800
    } else if has(&["monthly", "every month"]) {
        2592000
    } else if has(&["quarterly", "every quarter"]) {
        7776000
    } else {
        86400
    };
    let when = match trigger {
        Trigger::Filing => "a watchlist company files a 10-Q or 10-K",
        Trigger::Figure => "a tracked figure changes",
        Trigger::Folder => "a file arrives in a watched folder",
        Trigger::Interval => "the schedule is due",
        Trigger::Manual | Trigger::Once => "I run this by hand",
    };
    let mut steps = vec![
        step(When, when, trigger == Trigger::Filing),
        step(Read, read, false),
    ];
    if !sweep
        && !covenant
        && !sanctions
        && playbook.is_none()
        && has(&["compare", "diff ", "prior period", "disclosure watch"])
    {
        steps.push(step(Compare, "the last two available periods", false));
    }
    if covenant {
        steps.push(step(
            Calculate,
            "the headroom against my limit in the same units",
            false,
        ));
    } else if !sweep && !sanctions && playbook.is_none() && has(&["calculate", "growth"]) {
        steps.push(step(
            Calculate,
            "the change in comparable reported figures",
            false,
        ));
    }
    steps.push(step(Test, test, false));
    if sweep
        || sanctions
        || (playbook.is_none() && has(&["watchlist", "for each company", "each holding"]))
    {
        for step in &mut steps {
            step.params.each = matches!(step.verb, Read | Test | Compare | Calculate);
        }
    }
    if has(&["fetch ", "download ", "retrieve "]) {
        steps.push(step(
            Fetch,
            "the missing source after I approve the site and file",
            false,
        ));
    }
    if has(&[
        "plan a call",
        "phone ",
        "call investor",
        "call the ",
        "call ir",
        "ask investor relations",
    ]) {
        let mut call = step(
            Call,
            "investor relations about what the files do not say",
            true,
        );
        call.params.if_missing = true;
        steps.push(call);
    } else if has(&["ask me", "wait for me"]) {
        steps.push(step(Ask, "me to review open questions", false));
    }
    steps.push(step(Draft, output, false));
    steps.push(step(Tell, "me on the Desk and wait for my review", false));
    Ok(self::Draft {
        title: title.into(),
        text,
        trigger,
        interval,
        at: None,
        hour: 6,
        forms: vec!["10-Q".into(), "10-K".into()],
        output: output.into(),
        questions: vec![],
        steps,
        playbook: playbook.map(|p| p.id.clone()),
        sanctions,
        refresh_lists: false,
        sweep,
        covenant: covenant.then(super::covenant::Rule::default),
        entity_id: None,
        input: None,
    })
}

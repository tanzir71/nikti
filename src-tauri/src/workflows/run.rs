use super::draft::{Draft, Verb};
use crate::ledger::{self, Assessment};
use rusqlite::{Connection, params};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use uuid::Uuid;

fn movements(
    db: &Connection,
    draft: &Draft,
    period: Option<&str>,
    watch: bool,
) -> rusqlite::Result<Vec<Value>> {
    let mut query=db.prepare("WITH compared AS (
        SELECT company,model,period,value,unit,document,page,
        lag(value) OVER series AS previous,lag(period) OVER series AS prior,
        lag(document) OVER series AS previous_document,lag(page) OVER series AS previous_page
        FROM company_observations WHERE (?1 IS NULL OR company=?1)
        AND (?3=0 OR company IN (SELECT id FROM entities WHERE in_portfolio=1))
        AND document IN (SELECT id FROM documents WHERE stale=0)
        WINDOW series AS (PARTITION BY company,model,unit,scale,basis,currency ORDER BY period)
    ) SELECT * FROM compared WHERE previous IS NOT NULL AND (?2 IS NULL OR period=?2) AND period<>prior
      ORDER BY period DESC,company,model LIMIT 500")?;
    let rows=query.query_map(params![draft.entity_id,period,watch],|r|{
        let now:String=r.get(3)?;
        let previous:String=r.get(7)?;
        let delta=now.parse::<Decimal>().ok().zip(previous.parse::<Decimal>().ok())
            .and_then(|(n,p)|n.checked_sub(p)).map(|value|value.normalize().to_string());
        Ok(json!({"company":r.get::<_,String>(0)?,"metric":r.get::<_,String>(1)?,
            "period":r.get::<_,String>(2)?,"value":now,"unit":r.get::<_,Option<String>>(4)?,
            "document":r.get::<_,String>(5)?,"page":r.get::<_,i64>(6)?,
            "previous":previous,"prior":r.get::<_,String>(8)?,"previousDocument":r.get::<_,String>(9)?,
            "previousPage":r.get::<_,i64>(10)?,"delta":delta}))
    })?;
    rows.collect()
}

fn nearest(
    db: &Connection,
    company: &str,
    model: &str,
    period: &str,
) -> rusqlite::Result<Vec<Value>> {
    let mut query = db.prepare(
        "SELECT period,document,page FROM company_observations
        WHERE company=?1 AND model=?2 AND period<>?3 AND page>0 ORDER BY period DESC LIMIT 2",
    )?;
    let rows=query.query_map(params![company,model,period],|r|Ok(json!({
        "period":r.get::<_,String>(0)?,"document":r.get::<_,String>(1)?,"page":r.get::<_,i64>(2)?
    })))?;
    rows.collect()
}

pub(super) fn evaluate(
    db: &Connection,
    reference: Option<&crate::Database>,
    draft: &Draft,
    period: Option<&str>,
    rehearse: bool,
) -> rusqlite::Result<Value> {
    use Verb::*;
    if let Some(rule) = &draft.covenant {
        let mut output = super::covenant::output(db, draft, rule, period)?;
        advance(draft, &mut output, rehearse)?;
        return Ok(output);
    }
    if draft.sanctions {
        let mut output = super::screening::output(db,reference,draft,period,&Default::default())?;
        advance(draft, &mut output, rehearse)?;
        return Ok(output);
    }
    if let Some(id) = draft.playbook.as_deref() {
        let mut output = super::cached::output(reference, draft, id, period);
        advance(draft, &mut output, rehearse)?;
        return Ok(output);
    }
    let watch = draft.entity_id.is_none()
        && (draft.trigger == super::draft::Trigger::Filing
            || draft.steps.iter().any(|s| s.params.each)
            || draft.text.to_lowercase().contains("watchlist"));
    let mut entities = db.prepare(
        "SELECT id,canonical_name FROM entities
        WHERE (?1 IS NULL OR id=?1) AND (?2=0 OR in_portfolio=1)
        AND (?1 IS NOT NULL OR ?2=1 OR id IN (SELECT entity_id FROM ledger_inputs))
        ORDER BY canonical_name,id",
    )?;
    let mut companies = entities
        .query_map(params![draft.entity_id, watch], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, String>(1)?, 0usize, 0usize),
            ))
        })?
        .collect::<rusqlite::Result<std::collections::BTreeMap<_, _>>>()?;
    let mut answers = Vec::new();
    let mut gaps = Vec::new();
    let mut uncertain = false;
    for entry in ledger::entries(db, None, draft.entity_id.as_deref())? {
        if period.is_some_and(|p| p != entry.period) {
            continue;
        }
        let Some((_, count, open)) = companies.get_mut(&entry.entity_id) else {
            continue;
        };
        *count += 1;
        if matches!(entry.verdict, Assessment::Unverified | Assessment::Disputed) {
            uncertain = true;
            *open += 1;
        }
        if entry.filing.is_none() {
            gaps.push(json!({"question":entry.title,"company":entry.company,
                "nearest":nearest(db,&entry.entity_id,&entry.model_id,&entry.period)?}));
        }
        answers.push(json!({"company":entry.company,"question":entry.title,"period":entry.period,
            "verdict":entry.verdict,"source":entry.statement,"filing":entry.filing,"gap":entry.gap}));
    }
    let mut company_rows = Vec::new();
    for (id, (company, count, open)) in companies {
        if count == 0 && (watch || draft.entity_id.is_some()) {
            uncertain = true;
            gaps.push(json!({"company":company,"question":"No indexed claim for this company and period.","nearest":[]}));
        }
        if watch || draft.entity_id.is_some() {
            company_rows.push(json!({"id":id,"name":company,"claims":count,"uncertain":open}));
        }
    }
    let compare = draft
        .steps
        .iter()
        .any(|s| matches!(s.verb, Compare | Calculate));
    let differences = if compare {
        movements(db, draft, period, watch)?
    } else {
        vec![]
    };
    let scope = draft.entity_id.as_deref();
    let docs: usize = db.query_row(
        "SELECT count(DISTINCT document_id) FROM ledger_inputs
        WHERE (?1 IS NULL OR entity_id=?1) AND (?2 IS NULL OR period=?2)
        AND (?3=0 OR entity_id IN (SELECT id FROM entities WHERE in_portfolio=1))",
        params![scope, period, watch],
        |r| r.get(0),
    )?;
    let mut questions = draft.questions.clone();
    if answers.is_empty() {
        uncertain = true;
        questions.push("Which filing covers the requested period?".into());
    }
    for gap in gaps.iter().take(20) {
        questions.push(format!(
            "{} · Which page supports “{}”?",
            gap["company"].as_str().unwrap_or_default(),
            gap["question"].as_str().unwrap_or_default()
        ));
    }
    let mut output = json!({"title":draft.title,"period":period,"questions":questions,
        "answers":answers,"differences":differences,"gaps":gaps,"notify":false,
        "uncertain":uncertain,"documents":docs,"companies":company_rows,"steps":[]});
    advance(draft, &mut output, rehearse)?;
    Ok(output)
}

// The review stays pinned to its original definition and evidence. Resuming
// appends to the recorded steps without silently including a later filing.
pub(super) fn advance(draft: &Draft, output: &mut Value, rehearse: bool) -> rusqlite::Result<()> {
    use Verb::*;
    let answers = output["answers"]
        .as_array()
        .ok_or(rusqlite::Error::InvalidQuery)?;
    let differences = output["differences"]
        .as_array()
        .ok_or(rusqlite::Error::InvalidQuery)?;
    let questions = output["questions"]
        .as_array()
        .ok_or(rusqlite::Error::InvalidQuery)?;
    let gaps = output["gaps"]
        .as_array()
        .ok_or(rusqlite::Error::InvalidQuery)?;
    let public = output["publicRows"].as_array().map(Vec::len);
    let sweep = &output["sweep"];
    let checks_run = sweep["checks"].as_u64().unwrap_or_default();
    let findings = sweep["findings"].as_array().map_or(0, Vec::len);
    let checked = output["checks"].as_array().map(Vec::len);
    let outside_limit = output["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["within"] == false)
        .count();
    let screening = &output["screening"];
    let names = screening["companies"].as_u64().unwrap_or_default();
    let lists = screening["lists"]
        .as_object()
        .map_or(0, |sources| sources.len());
    let hits = screening["hits"].as_array();
    let docs = output["documents"].as_u64().unwrap_or(0);
    let uncertain = output["uncertain"].as_bool().unwrap_or(true);
    let mut results: Vec<Value> = output["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .take_while(|v| v["status"] != "pending")
        .cloned()
        .collect();
    let mut waiting = false;
    let mut notify = output["notify"] == true;
    let mut memo = output["memo"].as_str().map(str::to_owned);
    for step in draft.steps.iter().skip(results.len()) {
        let outside = matches!(step.verb, Call | Fetch | Tell);
        let mut status = "done";
        let result = if waiting && !rehearse {
            status = "pending";
            "Waiting for an earlier decision.".to_owned()
        } else if step.params.if_missing && !uncertain {
            status = "skipped";
            "No unresolved evidence in this review.".to_owned()
        } else if rehearse && outside {
            status = "simulated";
            match step.verb {
                Call => format!(
                    "Would prepare {} questions and wait for approval.",
                    questions.len()
                ),
                Fetch => format!("Would request approval to fetch {}.", step.sentence),
                _ => "Would post the review on the Desk.".into(),
            }
        } else {
            match step.verb {
                When => {
                    if rehearse {
                        "Using saved evidence only.".into()
                    } else {
                        "Trigger received.".into()
                    }
                }
                Read if draft.sweep => {
                    if rehearse {
                        "Read the saved evidence snapshot. No public requests.".into()
                    } else {
                        format!(
                            "Refreshed watched files and public records. {} new files, {} public requests.",
                            sweep["imports"], sweep["requests"]
                        )
                    }
                }
                Read if checked.is_some() => {
                    format!("Found {} comparable figures.", checked.unwrap_or_default())
                }
                Read if hits.is_some() => {
                    format!("Read {names} company names and {lists} cached lists.")
                }
                Read if public.is_some() => {
                    format!("Read {} cached records.", public.unwrap_or_default())
                }
                Read => format!(
                    "Found {} indexed claims in {docs} documents.",
                    answers.len()
                ),
                Compare => format!("Compared {} pairs of periods.", differences.len()),
                Calculate if checked.is_some() => format!(
                    "Calculated headroom for {} figures.",
                    checked.unwrap_or_default()
                ),
                Calculate => format!(
                    "Computed {} changes in matching units.",
                    differences.iter().filter(|v| !v["delta"].is_null()).count()
                ),
                Test if draft.sweep => {
                    if uncertain {
                        status = "needs_you";
                        waiting = true;
                    }
                    format!(
                        "{checks_run} check results, {findings} findings, {} blind spots.",
                        gaps.len()
                    )
                }
                Test if checked.is_some() => {
                    if uncertain {
                        status = "needs_you";
                        waiting = true;
                    }
                    format!(
                        "{outside_limit} outside your limit, {} missing or ambiguous.",
                        gaps.len()
                    )
                }
                Test if hits.is_some() => {
                    let rows = hits.ok_or(rusqlite::Error::InvalidQuery)?;
                    if uncertain {
                        status = "needs_you";
                        waiting = true;
                    }
                    let pending = rows.iter().filter(|row| row["decision"].is_null()).count();
                    let confirmed = rows.iter().filter(|row| row["decision"] == true).count();
                    format!(
                        "{pending} unresolved name matches, {confirmed} confirmed identities and {} coverage gaps.",
                        gaps.len()
                    )
                }
                Test if public.is_some() => {
                    if uncertain {
                        status = "needs_you";
                        waiting = true;
                        format!("{} source gaps need review.", gaps.len())
                    } else {
                        format!(
                            "Checked {} cached records for missing observations.",
                            public.unwrap_or_default()
                        )
                    }
                }
                Test if uncertain => {
                    status = "needs_you";
                    waiting = true;
                    format!(
                        "{} claims checked. Missing or conflicting evidence needs review.",
                        answers.len()
                    )
                }
                Test => format!(
                    "Checked {} claims against independent filings.",
                    answers.len()
                ),
                Ask | Call | Fetch => {
                    status = "needs_you";
                    waiting = true;
                    match step.verb {
                        Call => format!("{} questions prepared. No call placed.", questions.len()),
                        Fetch => "Choose a source and approve the file first.".into(),
                        _ => step.sentence.clone(),
                    }
                }
                Draft if draft.sweep => {
                    memo = Some(format!(
                        "{} · {findings} findings, {} blind spots.",
                        draft.title,
                        gaps.len()
                    ));
                    "Prepared the findings table with evidence from the sweep.".into()
                }
                Draft if checked.is_some() => {
                    memo = Some(format!(
                        "{} · {} compared, {outside_limit} outside your limit, {} gaps.",
                        draft.title,
                        checked.unwrap_or_default(),
                        gaps.len()
                    ));
                    "Prepared the headroom table with source references.".into()
                }
                Draft if hits.is_some() => {
                    let rows = hits.ok_or(rusqlite::Error::InvalidQuery)?;
                    memo = Some(format!(
                        "{} · {names} companies, {lists} cached lists, {} name matches, {} coverage gaps.",
                        draft.title,
                        rows.len(),
                        gaps.len()
                    ));
                    "Prepared the screening review with source IDs and recorded decisions.".into()
                }
                Draft if public.is_some() => {
                    memo = Some(format!(
                        "{} · {} cached records, {} open items.",
                        draft.title,
                        public.unwrap_or_default(),
                        gaps.len()
                    ));
                    "Prepared the public source table.".into()
                }
                Draft => {
                    let supported = answers
                        .iter()
                        .filter(|row| row["verdict"] == "supported")
                        .count();
                    memo = Some(format!(
                        "{} · {supported} of {} claims supported. {} claims have no independent page.",
                        draft.title,
                        answers.len(),
                        gaps.len()
                    ));
                    format!("Prepared {} from cited records.", draft.output)
                }
                Tell => {
                    notify = true;
                    "Added the review to your Desk.".into()
                }
            }
        };
        results.push(json!({"verb":step.verb,"status":status,"result":result}));
    }
    output["steps"] = json!(results);
    output["memo"] = json!(memo);
    output["notify"] = json!(notify);
    output["status"] = json!(if rehearse {
        "rehearsed"
    } else if waiting {
        "needs_you"
    } else {
        "done"
    });
    Ok(())
}

fn queue_pending(
    db: &Connection,
    draft: &Draft,
    run: &str,
    output: &mut Value,
) -> rusqlite::Result<()> {
    let pending = output["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["status"] == "needs_you")
        .and_then(|s| s["verb"].as_str())
        .map(str::to_owned);
    match pending.as_deref() {
        Some("call") => {
            let questions: Vec<String> = output["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|q| q.as_str().map(str::to_owned))
                .collect();
            output["call"] = json!(crate::calls::from_workflow(
                db,
                &draft.title,
                &questions,
                draft.entity_id.clone()
            )?);
        }
        Some("fetch") => output["pilot"] = json!(crate::pilot::queue(db, &draft.title, run)?),
        _ => (),
    }
    Ok(())
}

pub(super) fn record(
    db: &Connection,
    reference: Option<&crate::Database>,
    id: &str,
    version: i64,
    draft: &Draft,
    now: i64,
    prepared: Option<Value>,
) -> rusqlite::Result<Value> {
    let mut output = match prepared {
        Some(mut result) => {
            advance(draft, &mut result, false)?;
            result
        }
        None => evaluate(db, reference, draft, None, false)?,
    };
    let run = Uuid::new_v4().to_string();
    queue_pending(db, draft, &run, &mut output)?;
    output["id"] = json!(run);
    output["version"] = json!(version);
    db.execute(
        "INSERT INTO workflow_runs(id,workflow_id,version,status,output,created_at,notify)
       VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            run,
            id,
            version,
            output["status"].as_str(),
            output.to_string(),
            now,
            output["notify"].as_bool()
        ],
    )?;
    if let Some(results) = output["steps"].as_array() {
        for (i, row) in results.iter().enumerate() {
            db.execute(
                "INSERT INTO workflow_run_steps VALUES(?1,?2,?3,?4)",
                params![run, i, row["status"].as_str(), row["result"].as_str()],
            )?;
        }
    }
    Ok(output)
}

#[tauri::command]
pub fn workflow_continue(
    state: tauri::State<'_, crate::AppState>,
    run_id: Uuid,
    ordinal: usize,
    skip: bool,
    note: String,
) -> Result<Value, String> {
    if note.len() > 2000 {
        return Err("Keep the review note under 2,000 bytes.".into());
    }
    let run = run_id.to_string();
    state.database.with_connection(|conn|{
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let (definition,raw):(String,String)=tx.query_row(
            "SELECT v.definition,r.output FROM workflow_runs r JOIN workflow_versions v
            ON r.workflow_id=v.workflow_id AND r.version=v.version WHERE r.id=?1 AND r.status='needs_you'",
            [&run],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let draft:Draft=serde_json::from_str(&definition).map_err(super::sql_error)?;
        let mut result:Value=serde_json::from_str(&raw).map_err(super::sql_error)?;
        let Some(step)=draft.steps.get(ordinal) else{return Err(rusqlite::Error::InvalidQuery);};
        if result["steps"][ordinal]["status"]!="needs_you"{return Err(super::sql_error("Refresh the review before continuing."));}
        let label=if skip{
            "Skipped by reviewer."
        }else{match step.verb{
            Verb::Test=>"Reviewed with gaps retained.",
            Verb::Ask if !note.trim().is_empty()=>"Answer recorded.",
            Verb::Ask=>return Err(super::sql_error("Write an answer or skip the question.")),
            Verb::Call=>{
                if !tx.prepare("SELECT 1 FROM calls WHERE id=?1 AND status='ended' AND ended_at IS NOT NULL")?.exists([result["call"].as_str()])?{
                    return Err(super::sql_error("Finish the call in Calls or skip the step. No call will be placed here."));
                }
                "Call completed separately."
            }
            Verb::Fetch=>{
                if !tx.prepare("SELECT 1 FROM pilot_sessions WHERE id=?1 AND workflow=?2 AND phase='done'")?
                    .exists(params![result["pilot"].as_str(),run])?{
                    return Err(super::sql_error("Complete the retrieval in Pilot or skip this step."));
                }
                "Saved in the Library. Start another run to include the new evidence."
            }
            _=>return Err(rusqlite::Error::InvalidQuery)
        }};
        if skip&&step.verb==Verb::Fetch{
            tx.execute("UPDATE pilot_sessions SET phase='stopped' WHERE id=?1 AND workflow=?2 AND phase='queued'",
                params![result["pilot"].as_str(),run])?;
        }
        let current=&mut result["steps"][ordinal];
        current["status"]=json!(if skip{"skipped"}else{"reviewed"});
        current["result"]=json!(format!("{label} {}",note.trim()).trim_end());
        current["reviewedAt"]=json!(chrono::Utc::now().timestamp());
        advance(&draft,&mut result,false)?;
        queue_pending(&tx,&draft,&run,&mut result)?;
        for (i,row) in result["steps"].as_array().into_iter().flatten().enumerate().skip(ordinal){
            tx.execute("UPDATE workflow_run_steps SET status=?3,result=?4 WHERE run_id=?1 AND ordinal=?2",
                params![run,i,row["status"].as_str(),row["result"].as_str()])?;
        }
        tx.execute("UPDATE workflow_runs SET status=?2,output=?3,notify=?4 WHERE id=?1",
            params![run,result["status"].as_str(),result.to_string(),result["notify"].as_bool()])?;
        tx.commit()?;
        Ok(result)
    }).map_err(super::err)
}

#[cfg(test)]
mod screening_tests {
    use super::*;
    use crate::{Database, workflows::draft::workflow_draft};

    #[test]
    fn missing_cache_waits_and_does_not_read_financial_claims() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE entities(id,canonical_name,external_ids,in_portfolio);
             INSERT INTO entities VALUES('one','Example Ltd','{}',1);",
        )
        .unwrap();
        let draft = workflow_draft("Rescreen the watchlist for sanctions".into()).unwrap();
        let result = evaluate(&db, None, &draft, None, false).unwrap();
        assert_eq!(result["status"], "needs_you");
        assert_eq!(result["gaps"].as_array().unwrap().len(), 2);
        assert_eq!(result["screening"]["companies"], 1);
        assert!(evaluate(&db, None, &draft, Some("2025"), true).is_err());
    }

    #[test]
    fn latest_alias_matches_once_and_an_updated_record_needs_a_new_decision() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE entities(id,canonical_name,external_ids,in_portfolio);
             INSERT INTO entities VALUES('one','Example Ltd','{}',1),('two','Other','{}',0);
             CREATE TABLE sanction_match_reviews(entity_id,source,record_id,fingerprint,same_entity,decided_at);"
        ).unwrap();
        let public = Database::open_reference_in_memory().unwrap();
        public.with_connection(|conn| conn.execute_batch(r#"
            CREATE TEMP TABLE fact_claims(source_id,entity_id,value,extra_json,fetched_at,model_id,active);
            INSERT INTO fact_claims VALUES
                ('ofac','old','Example Ltd','{}',1,'sanctions.designation',1),
                ('ofac','current','Example','{"aliases":["EXAMPLE LTD","Example Ltd."]}',unixepoch(),'sanctions.designation',1),
                ('un_sanctions','second','Other','{}',unixepoch(),'sanctions.designation',1);
        "#)).unwrap();
        let draft = workflow_draft("OFAC and UN sanctions rescreen".into()).unwrap();
        let run = || evaluate(&db, Some(&public), &draft, None, false).unwrap();
        let first = run();
        assert_eq!(first["status"], "needs_you");
        let hits = first["screening"]["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["recordId"], "current");
        db.execute(
            "INSERT INTO sanction_match_reviews VALUES('one','ofac','current',?1,0,123)",
            [hits[0]["fingerprint"].as_str().unwrap()],
        )
        .unwrap();
        assert_eq!(run()["status"], "done");
        public.with_connection(|conn|conn.execute(
            "UPDATE temp.fact_claims SET fetched_at=1 WHERE source_id='un_sanctions'",[])).unwrap();
        let expired=run();
        assert_eq!(expired["status"],"needs_you");
        assert_eq!(expired["screening"]["stale"],serde_json::json!(["un_sanctions"]));
        public.with_connection(|conn|conn.execute(
            "UPDATE temp.fact_claims SET fetched_at=unixepoch() WHERE source_id='un_sanctions'",[])).unwrap();
        public
            .with_connection(|conn| {
                conn.execute_batch(
            "UPDATE temp.fact_claims SET value='Example Holdings' WHERE entity_id='current';"
        )
            })
            .unwrap();
        assert_eq!(run()["status"], "needs_you");
    }
}

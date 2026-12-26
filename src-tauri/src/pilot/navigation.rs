//! A choice stages one exact destination from a previously observed page.
//! Only pilot_decide can approve a request. Back never makes a request.
use super::*;

pub(super) const MAX_DEPTH: usize = 6;
const STALE: &str = "The register changed. Select a link from the current page.";

pub(super) fn remember_page(
    result: &mut Value,
    previous: &Value,
    hash: &str,
) -> Result<(), String> {
    let mut trail = previous["trail"].as_array().cloned().unwrap_or_default();
    if previous["links"].is_array() {
        if trail.len() + 1 >= MAX_DEPTH {
            return Err("Return to a previous page or start a new job from this address.".into());
        }
        // Avoid nesting whole histories and browser images in each frame.
        trail.push(
            json!({"source":previous["source"],"sourceHash":previous["sourceHash"],
            "heading":previous["heading"],"suggestion":previous["suggestion"],"links":previous["links"],"limited":previous["limited"],"search":previous["search"]}),
        );
    }
    let here = result["source"].clone();
    if trail.iter().any(|page| page["source"] == here) {
        return Err("That page is already open. Go back to its saved links.".into());
    }
    if trail.len() + 1 >= MAX_DEPTH {
        result.as_object_mut().ok_or(STALE)?.remove("search");
    }
    let can_search = result["search"].is_object();
    if let Some(links) = result["links"].as_array_mut() {
        let before = links.len();
        links.retain(|link| {
            link["kind"] != "page"
                || (trail.len() + 1 < MAX_DEPTH
                    && !trail.iter().any(|prior| prior["source"] == link["url"]))
        });
        if links.is_empty() && !can_search {
            return Err(
                "No further public links within this route. Go back to choose another page.".into(),
            );
        }
        if links.len() < before {
            result["limited"] = json!(true);
        }
    }
    result["sourceHash"] = json!(hash);
    result["trail"] = Value::Array(trail);
    Ok(())
}

pub(super) struct Route {
    url: String,
    phase: &'static str,
    selected: Option<String>,
    result: Value,
    summary: &'static str,
}
pub(super) fn choose(job: &Value, index: usize, reviewed: &str) -> Result<Route, String> {
    let result = &job["result"];
    if job["phase"] != "choose" || job["url"] != result["source"] {
        return Err(STALE.into());
    }
    let link = result["links"].get(index).ok_or(STALE)?;
    let target = read::address(link["url"].as_str().ok_or(STALE)?)?;
    if target.as_str() != reviewed {
        return Err(STALE.into());
    }
    let page = link["kind"] == "page";
    if page == target.path().to_ascii_lowercase().ends_with(".pdf") {
        return Err(STALE.into());
    }
    let source = job["url"].as_str().ok_or(STALE)?;
    if page
        && (source == reviewed
            || result["trail"].as_array().is_some_and(|trail| {
                trail.len() + 1 >= MAX_DEPTH || trail.iter().any(|p| p["source"] == reviewed)
            }))
    {
        return Err("Return to the saved results for that page.".into());
    }
    Ok(Route {
        url: if page { reviewed } else { source }.to_owned(),
        phase: if page { "read" } else { "download" },
        selected: (!page).then(|| reviewed.to_owned()),
        result: result.clone(),
        summary: if page {
            "Selected a public page for review."
        } else {
            "Selected a PDF for review."
        },
    })
}

pub(super) fn search_route(job: &Value, term: &str) -> Result<Route, String> {
    let mut result = job["result"].clone();
    if job["phase"] != "choose" || job["url"] != result["source"] {
        return Err(STALE.into());
    }
    let url = search::proposed(&result, term)?;
    if job["url"] == url.as_str()
        || result["trail"].as_array().is_some_and(|t| {
            t.len() + 1 >= MAX_DEPTH || t.iter().any(|r| r["source"] == url.as_str())
        })
    {
        return Err(
            "That search is already in the saved results. Return to it or choose another term."
                .into(),
        );
    }
    result["pendingTerm"] = json!(term);
    Ok(Route {
        url: url.to_string(),
        phase: "read",
        selected: None,
        result,
        summary: "Prepared a public search for review. Nothing sent.",
    })
}

pub(super) fn previous(job: &Value) -> Result<Route, String> {
    let mut result = job["result"].clone();
    match job["phase"].as_str() {
        Some("read" | "download") if result["links"].is_array() => {}
        Some("choose") => {
            let mut trail = result["trail"].as_array().cloned().ok_or(STALE)?;
            result = trail.pop().ok_or("Already on the first register page.")?;
            result["trail"] = Value::Array(trail);
        }
        _ => return Err(STALE.into()),
    }
    if let Some(object) = result.as_object_mut() {
        object.remove("pendingTerm");
    }
    let source = search::source(result["source"].as_str().ok_or(STALE)?)?;
    if !result["links"].is_array() {
        return Err(STALE.into());
    }
    Ok(Route {
        url: source.to_string(),
        phase: "choose",
        selected: None,
        result,
        summary: "Returned to the saved links without fetching the page again.",
    })
}

pub(super) fn stage(db: &Database, id: &str, job: &Value, route: Route) -> Result<Value, String> {
    let phase = job["phase"].as_str().ok_or(STALE)?;
    let prior = job["url"].as_str().ok_or(STALE)?;
    let source_hash = job["result"]["sourceHash"].as_str().ok_or(STALE)?;
    let target = route.selected.as_deref().unwrap_or(&route.url);
    db.with_connection(|conn| {
        let tx = conn.transaction()?;
        // Re-selecting a failed link must not clear the retry limit.
        let attempts = tx.query_row(
            "SELECT count(*) FROM pilot_steps WHERE session_id=?1 AND target=?2
              AND action=?3 AND observation_hash IS NULL AND result NOT LIKE 'Retrieval paused%'",
            params![id, target, route.phase],
            |row| row.get::<_, u32>(0),
        )?;
        if attempts >= 2
            || tx.execute(
                "UPDATE pilot_sessions SET url=?2,selected=?3,phase=?4,result=?5,failures=?6
            WHERE id=?1 AND phase=?7 AND url=?8 AND json_extract(result,'$.sourceHash')=?9",
                params![
                    id,
                    route.url,
                    route.selected,
                    route.phase,
                    route.result.to_string(),
                    attempts,
                    phase,
                    prior,
                    source_hash
                ],
            )? != 1
        {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.execute(
            "INSERT INTO pilot_steps(session_id,action,target,observation_hash,result)
              VALUES(?1,?2,?3,?4,?5)",
            params![
                id,
                if route.phase == "choose" {
                    "back"
                } else {
                    "select"
                },
                target,
                route.result["sourceHash"].as_str(),
                route.summary
            ],
        )?;
        tx.commit()
    })
    .map_err(|e| match e {
        crate::index::database::DatabaseError::Sqlite(rusqlite::Error::QueryReturnedNoRows) => {
            STALE.to_owned()
        }
        e => e.to_string(),
    })?;
    view(db, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_is_exact_and_back_restores_the_original_list() {
        let first = "https://example.org/index";
        let next = "https://register.example.org/filings";
        let root = json!({"source":first,"links":[{"kind":"page","url":next}],"sourceHash":"first","trail":[]});
        let mut job = json!({"phase":"choose","url":first,"result":root});
        assert!(choose(&job, 0, "https://example.org/wrong").is_err());
        let path = choose(&job, 0, next).unwrap();
        assert_eq!(path.phase, "read");
        assert!(path.selected.is_none());
        let mut page = json!({"source":next,"links":[{"url":"https://example.org/annual.pdf"},{"kind":"page","url":first}]});
        remember_page(&mut page, &root, "second").unwrap();
        assert_eq!(page["links"].as_array().unwrap().len(), 1);
        job["url"] = json!(next);
        job["result"] = page;
        let back = previous(&job).unwrap();
        assert_eq!(back.url, first);
        assert_eq!(back.result["links"], root["links"]);
        assert_eq!(back.phase, "choose");
    }

    #[test]
    fn reviewing_a_search_is_reversible_without_reusing_the_term() {
        let register = "https://example.org/register";
        let result = json!({"source":register,"sourceHash":"abc","links":[],"trail":[],
            "search":{"action":"https://example.org/search","name":"q"}});
        let job = json!({"phase":"choose","url":register,"result":result});
        let next = search_route(&job, "Meridia Health").unwrap();
        assert_eq!(next.url, "https://example.org/search?q=Meridia+Health");
        assert_eq!(next.phase, "read");
        let pending = json!({"phase":next.phase,"url":next.url,"result":next.result});
        assert!(search_route(&pending, "Changed").is_err());
        assert_eq!(previous(&pending).unwrap().result, result);
        let mut page = json!({"source":next.url,"links":[{"url":"https://example.org/a.pdf"}]});
        remember_page(&mut page, &next.result, "def").unwrap();
        assert!(page["trail"][0].get("pendingTerm").is_none());
        let back = previous(&json!({"phase":"choose","result":page})).unwrap();
        assert_eq!(back.url, register);
        assert_eq!(back.result["search"], result["search"]);
        assert!(back.result.get("pendingTerm").is_none());
    }
}

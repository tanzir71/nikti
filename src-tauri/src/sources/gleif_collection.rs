//! GLEIF JSON:API collection contract verified against all four live child pages
//! for HWUPKR0MPOU8FGXBT394 on 2026-09-09. No OpenBB mapping is used.
//! Every page retains its original bytes, hash and citation document. Only a
//! complete, consistent Golden Copy collection can replace an earlier one.
use super::{
    connector::{self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery},
    connectors::gleif::{CHILD_PAGE_GAP, Gleif, required, valid_lei},
    http::HttpClient,
    sync,
};
use crate::{contracts::FactClaim, index::database::Database};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
use tokio_util::sync::CancellationToken;
use url::Url;

const MAX_PAGES: u64 = 64;
const MAX_CHILDREN: u64 = 6400;
const MAX_BYTES: usize = 32 * 1024 * 1024;
pub(super) struct Page {
    plan: FetchPlan,
    raw: RawPayload,
    claims: Vec<FactClaim>,
}
pub(super) struct Collection {
    pages: Vec<Page>,
    published: DateTime<Utc>,
    pub count: u32,
    pub cache_hit: bool,
    pub warning: Option<String>,
}
fn drift(reason: &str) -> ConnectorError {
    ConnectorError::ShapeDrift(format!("GLEIF child collection: {reason}"))
}
fn number(value: &Value, path: &str) -> Result<u64, ConnectorError> {
    value
        .pointer(path)
        .and_then(Value::as_u64)
        .ok_or_else(|| drift(&format!("missing integer {path}")))
}

fn child_plan(
    link: &str,
    lei: &str,
    query: &SourceQuery,
    page: u64,
) -> Result<FetchPlan, ConnectorError> {
    let url = Url::parse(link).map_err(|_| drift("invalid child page URL"))?;
    if url.scheme() != "https"
        || url.host_str() != Some("api.gleif.org")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.path() != format!("/api/v1/lei-records/{lei}/direct-children")
    {
        return Err(drift("child page URL changed host or relationship scope"));
    }
    let mut keys = BTreeSet::new();
    for (key, value) in url.query_pairs() {
        let number = value
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0 && *n <= MAX_CHILDREN)
            .ok_or_else(|| drift("invalid pagination parameter"))?;
        if !keys.insert(key.to_string())
            || !matches!(key.as_ref(), "page[number]" | "page[size]")
            || (key == "page[number]" && number != page)
        {
            return Err(drift("unexpected pagination parameter or page sequence"));
        }
    }
    if page > 1 && !keys.contains("page[number]") {
        return Err(drift("next link has no page number"));
    }
    connector::plan(url.as_str(), query, Duration::from_secs(86400))
}

pub(super) async fn gather(
    http: &HttpClient,
    query: &SourceQuery,
    plan: FetchPlan,
    raw: RawPayload,
    cancel: &CancellationToken,
) -> Result<Collection, ConnectorError> {
    let mut collection = Builder::new(query, plan, raw)?;
    while let Some(plan) = collection.next_plan()? {
        let raw = http
            .gather("gleif", &plan, Gleif.minimum_interval(), cancel)
            .await?;
        collection.push(plan, raw)?;
    }
    if cancel.is_cancelled() {
        return Err(ConnectorError::Cancelled);
    }
    collection.finish()
}

struct Builder {
    query: SourceQuery,
    lei: String,
    published: DateTime<Utc>,
    next: Option<String>,
    pages: Vec<Page>,
    ids: BTreeSet<String>,
    included: BTreeSet<String>,
    total: Option<u64>,
    per_page: Option<u64>,
    bytes: usize,
}
impl Builder {
    fn new(query: &SourceQuery, plan: FetchPlan, raw: RawPayload) -> Result<Self, ConnectorError> {
        let claims = Gleif.normalise(&raw, raw.fetched_at)?;
        let root: Value =
            serde_json::from_slice(&raw.bytes).map_err(|_| drift("invalid identity JSON"))?;
        let lei = required(&root, "/data/attributes/lei")?.to_string();
        let requested = query
            .entity
            .as_deref()
            .unwrap_or("")
            .trim_start_matches("LEI:")
            .to_uppercase();
        if requested != lei {
            return Err(drift("identity response does not match requested LEI"));
        }
        let published = connector::date(required(&root, "/meta/goldenCopy/publishDate")?)?;
        let next =
            Some(required(&root, "/data/relationships/direct-children/links/related")?.to_string());
        let included = claims
            .iter()
            .filter(|c| c.entity_id != format!("LEI:{lei}"))
            .map(|c| c.entity_id.trim_start_matches("LEI:").to_string())
            .collect();
        let mut claims: Vec<_> = claims
            .into_iter()
            .filter(|c| c.entity_id == format!("LEI:{lei}"))
            .collect();
        for claim in &mut claims {
            if let Some(gaps) = claim.extra.remove("coverage_gaps") {
                let gaps = gaps
                    .strip_prefix(CHILD_PAGE_GAP)
                    .unwrap_or(&gaps)
                    .trim_start_matches("; ")
                    .to_string();
                if !gaps.is_empty() {
                    claim.extra.insert("coverage_gaps".into(), gaps);
                }
            }
        }
        let bytes = raw.bytes.len();
        if bytes > MAX_BYTES {
            return Err(drift("collection exceeds byte limit"));
        }
        Ok(Self {
            query: query.clone(),
            lei,
            published,
            next,
            pages: vec![Page { plan, raw, claims }],
            ids: BTreeSet::new(),
            included,
            total: None,
            per_page: None,
            bytes,
        })
    }
    fn next_plan(&self) -> Result<Option<FetchPlan>, ConnectorError> {
        if self.next.is_some() && self.pages.len() as u64 > MAX_PAGES {
            return Err(drift("collection exceeds page limit"));
        }
        self.next
            .as_ref()
            .map(|url| child_plan(url, &self.lei, &self.query, self.pages.len() as u64))
            .transpose()
    }
    fn push(&mut self, plan: FetchPlan, raw: RawPayload) -> Result<(), ConnectorError> {
        if self.next_plan()?.as_ref().map(|p| &p.url) != Some(&plan.url)
            || raw.url != plan.url.as_str()
        {
            return Err(drift("unexpected response page"));
        }
        self.bytes = self
            .bytes
            .checked_add(raw.bytes.len())
            .ok_or_else(|| drift("byte count overflow"))?;
        if self.bytes > MAX_BYTES {
            return Err(drift("collection exceeds byte limit"));
        }
        let root: Value =
            serde_json::from_slice(&raw.bytes).map_err(|_| drift("invalid page JSON"))?;
        if connector::date(required(&root, "/meta/goldenCopy/publishDate")?)? != self.published {
            return Err(drift(
                "Golden Copy changed between pages; refresh the whole collection",
            ));
        }
        let current = number(&root, "/meta/pagination/currentPage")?;
        let per_page = number(&root, "/meta/pagination/perPage")?;
        let total = number(&root, "/meta/pagination/total")?;
        let last = number(&root, "/meta/pagination/lastPage")?;
        if current != self.pages.len() as u64
            || per_page == 0
            || per_page > MAX_CHILDREN
            || total > MAX_CHILDREN
            || self.total.is_some_and(|n| n != total)
            || self.per_page.is_some_and(|n| n != per_page)
            || last != total.div_ceil(per_page).max(1)
            || last > MAX_PAGES
        {
            return Err(drift("inconsistent or excessive pagination counts"));
        }
        let data = root["data"]
            .as_array()
            .ok_or_else(|| drift("page data must be an array"))?;
        let expected = total.saturating_sub((current - 1) * per_page).min(per_page);
        if data.len() as u64 != expected {
            return Err(drift("page record count does not match pagination"));
        }
        if total > 0
            && (number(&root, "/meta/pagination/from")? != (current - 1) * per_page + 1
                || number(&root, "/meta/pagination/to")? != (current - 1) * per_page + expected)
        {
            return Err(drift("page range does not match pagination counts"));
        }
        let next = match root.pointer("/links/next") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => return Err(drift("invalid next link")),
        };
        if next.is_some() != (current < last) {
            return Err(drift("missing or extraneous next page"));
        }
        if let Some(url) = &next {
            child_plan(url, &self.lei, &self.query, current + 1)?;
        }
        let mut claims = Vec::new();
        for record in data {
            let child = required(record, "/id")?;
            if record["type"] != "lei-records"
                || !valid_lei(child)
                || child == self.lei
                || required(record, "/attributes/lei")? != child
                || !self.ids.insert(child.into())
            {
                return Err(drift("invalid, duplicate or self child identity"));
            }
            let name = required(record, "/attributes/entity/legalName/name")?;
            let aliases: Vec<_> = record
                .pointer("/attributes/entity/otherNames")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v["name"].as_str())
                .collect();
            let extra = BTreeMap::from([
                ("entity_name".into(), name.into()),
                ("record".into(), record.to_string()),
                (
                    "aliases".into(),
                    serde_json::to_string(&aliases).expect("strings serialize"),
                ),
                ("relationship_kind".into(), "direct-parent".into()),
            ]);
            for (model, value, suffix) in [
                (
                    "entity.parent",
                    format!("LEI:{}", self.lei),
                    "direct-parent",
                ),
                ("entity.lei", child.into(), "lei"),
                ("entity.legal_name", name.into(), "legal_name"),
            ] {
                claims.push(connector::claim(
                    "gleif",
                    format!("LEI:{child}"),
                    model,
                    self.published.format("%Y-%m-%d").to_string(),
                    value,
                    "N/A".into(),
                    None,
                    format!("{child}:{suffix}:children-of:{}", self.lei),
                    self.published,
                    raw.fetched_at,
                    &raw,
                    extra.clone(),
                ));
            }
        }
        self.total = Some(total);
        self.per_page = Some(per_page);
        self.next = next;
        self.pages.push(Page { plan, raw, claims });
        Ok(())
    }
    fn finish(mut self) -> Result<Collection, ConnectorError> {
        if self.next.is_some()
            || self.total != Some(self.ids.len() as u64)
            || !self.included.is_subset(&self.ids)
        {
            return Err(drift(
                "collection is incomplete or disagrees with identity response",
            ));
        }
        let bindings = self
            .pages
            .iter()
            .map(|p| json!({"url":p.raw.url,"content_hash":p.raw.content_hash}))
            .collect::<Vec<_>>();
        let manifest =
            json!({"published":self.published,"children":self.ids.len(),"pages":bindings})
                .to_string();
        let hash = hex::encode(Sha256::digest(manifest.as_bytes()));
        let collection_url = self.pages[0].raw.url.clone();
        let manifest_claim = self.pages[0].claims[0].id.clone();
        let manifest_id = format!("gleif-collection:{hash}");
        for claim in &mut self.pages[0].claims {
            claim
                .extra
                .insert("hierarchy_collection".into(), manifest.clone());
        }
        let warnings: BTreeSet<_> = self
            .pages
            .iter()
            .filter_map(|p| p.raw.warning.clone())
            .collect();
        let warning =
            (!warnings.is_empty()).then(|| warnings.into_iter().collect::<Vec<_>>().join("; "));
        let cache_hit = self.pages.iter().all(|p| p.raw.cache_hit);
        for page in &mut self.pages {
            for claim in &mut page.claims {
                claim.extra.extend([
                    ("collection_url".into(), collection_url.clone()),
                    ("collection_hash".into(), hash.clone()),
                    ("collection_manifest_claim".into(), manifest_claim.clone()),
                    ("collection_manifest_id".into(), manifest_id.clone()),
                ]);
            }
        }
        let count = self.pages.iter().map(|p| p.claims.len() as u32).sum();
        Ok(Collection {
            pages: self.pages,
            published: self.published,
            count,
            cache_hit,
            warning,
        })
    }
}

impl Collection {
    pub fn persist(&self, db: &Database) -> Result<(), ConnectorError> {
        db.with_connection(|c| {
            let tx=c.transaction()?;
            let root=&self.pages[0];
            let manifest=&root.claims[0].extra;
            tx.execute("INSERT OR IGNORE INTO app_metadata(key,value) VALUES(?1,?2)",rusqlite::params![manifest["collection_manifest_id"],manifest["hierarchy_collection"]])?;
            // Retire the old collection even when it had more pages. The root URL
            // also covers observations stored before pagination was implemented.
            tx.execute(
                "DELETE FROM edges
                 WHERE source_id='gleif'
                   AND COALESCE(
                         json_extract(citation,'$.documentId'),
                         json_extract(citation,'$.document_id')
                       ) IN (
                         SELECT source_document_id FROM fact_claims
                         WHERE source_id='gleif'
                           AND (json_extract(extra_json,'$.collection_url')=?1
                                OR json_extract(extra_json,'$.source_url')=?1)
                       )",
                [&root.raw.url],
            )?;
            tx.execute("UPDATE fact_claims SET active=0 WHERE source_id='gleif' AND (json_extract(extra_json,'$.collection_url')=?1 OR json_extract(extra_json,'$.source_url')=?1)",[&root.raw.url])?;
            for page in &self.pages {
                sync::persist_snapshot(&tx,&Gleif,&page.plan,&page.raw,&page.claims,self.published.timestamp())?;
            }
            // Root failure binds the collection as a whole, including stale pages.
            let mut status = root.raw.clone();
            status.warning = self.warning.clone();
            sync::record_refresh(&tx,"gleif",&root.plan,&status,self.published.timestamp())?;
            sync::refresh_source(&tx,"gleif",root.raw.fetched_at.timestamp())?;
            tx.commit()
        }).map_err(|e|ConnectorError::Storage(e.to_string()))
    }
}

#[cfg(test)]
#[path = "gleif_collection_tests.rs"]
mod tests;

//! Persistent public-only discovery. Inventory, access attempts and local content
//! are deliberately independent; an official URL is not a downloaded dataset.
use super::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass, SourceRoute,
};
use crate::{
    index::database::Database,
    sources::{connector::FetchPlan, http::HttpClient},
};
use chrono::Utc;
use futures_util::{StreamExt, stream};
use regex::Regex;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, future::Future, time::Duration};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GovernmentPublisher {
    pub id: String,
    pub name_en: String,
    pub name_ar: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub hosts: Vec<String>,
    pub topics: Vec<String>,
    pub routes: Vec<SourceRoute>,
    pub evidence_url: String,
    pub verified_at: String,
    pub state: String,
    pub last_attempt_at: Option<String>,
    pub last_success_at: Option<String>,
    pub message: Option<String>,
    #[serde(default)]
    pub findings: Vec<String>,
    pub paused: bool,
    pub pending: usize,
    pub datasets: usize,
    pub publications: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GovernmentCoverage {
    pub publishers: Vec<GovernmentPublisher>,
    pub directory_complete: bool,
    pub expected_entities: usize,
    pub directory_message: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscoveryAttempt {
    pub id: i64,
    pub url: String,
    pub generation: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub outcome: String,
    pub message: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscoveryJobStatus {
    pub publisher_id: String,
    pub generation: i64,
    pub paused: bool,
    pub pending: usize,
    pub running: usize,
    pub completed: usize,
    pub failed: usize,
    pub attempts: Vec<DiscoveryAttempt>,
    pub total: usize,
    pub offset: usize,
}
pub fn jobs(
    db: &Database,
    id: &str,
    offset: usize,
    limit: usize,
) -> Result<DiscoveryJobStatus, String> {
    db.with_connection(|c| {
        let (generation,paused):(i64,bool)=c.query_row("SELECT generation,paused FROM government_publishers WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let (pending,running,completed,failed):(i64,i64,i64,i64)=c.query_row("SELECT COALESCE(SUM(state='pending'),0),COALESCE(SUM(state='running'),0),COALESCE(SUM(state='done'),0),COALESCE(SUM(state='failed'),0) FROM government_discovery_queue WHERE publisher_id=?1 AND generation=?2",params![id,generation],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        let total:i64=c.query_row("SELECT COUNT(*) FROM government_discovery_attempts WHERE publisher_id=?1",[id],|r|r.get(0))?;
        let mut s=c.prepare("SELECT id,url,generation,started_at,finished_at,outcome,message FROM government_discovery_attempts WHERE publisher_id=?1 ORDER BY id DESC LIMIT ?2 OFFSET ?3")?;
        let attempts=s.query_map(params![id,limit.clamp(1,100) as i64,offset as i64],|r|Ok(DiscoveryAttempt{id:r.get(0)?,url:r.get(1)?,generation:r.get(2)?,started_at:r.get(3)?,finished_at:r.get(4)?,outcome:r.get(5)?,message:r.get(6)?}))?.collect::<Result<Vec<_>,_>>()?;
        Ok(DiscoveryJobStatus{publisher_id:id.into(),generation,paused,pending:pending as usize,running:running as usize,completed:completed as usize,failed:failed as usize,attempts,total:total as usize,offset})
    }).map_err(db_error)
}

fn db_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}
fn record_finding(c: &rusqlite::Connection, id: &str, code: &str, message: &str, evidence: &str, date: &str) -> rusqlite::Result<()> {
    c.execute("INSERT INTO government_publisher_findings(publisher_id,code,message,evidence_url,recorded_at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(publisher_id,code) DO UPDATE SET message=excluded.message,evidence_url=excluded.evidence_url,recorded_at=excluded.recorded_at", params![id,code,message,evidence,date])?;
    Ok(())
}
pub fn public_host(host: &str) -> bool {
    !host.eq_ignore_ascii_case("localhost")
        && host.parse::<std::net::IpAddr>().is_err()
        && host.contains('.')
        && !host.ends_with(".local")
        && !host.ends_with(".internal")
}
fn valid_route(route: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(route).map_err(db_error)?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || !url.host_str().is_some_and(public_host)
        || url.port().is_some_and(|p| p != 443)
    {
        return Err("Expected a public HTTPS resource".into());
    }
    Ok(url)
}
pub async fn verify_public_dns(host: &str) -> Result<Vec<std::net::SocketAddr>, String> {
    let addresses = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::net::lookup_host((host, 443)),
    )
    .await
    .map_err(|_| "Publisher DNS lookup timed out".to_owned())?
    .map_err(db_error)?
    .collect::<Vec<_>>();
    if addresses.is_empty()
        || addresses.iter().any(|a| match a.ip() {
            std::net::IpAddr::V4(ip) => {
                ip.is_private()
                    || ip.is_loopback()
                    || ip.is_link_local()
                    || ip.is_unspecified()
                    || ip.is_broadcast()
                    || ip.is_multicast()
                    || ip.is_documentation()
                    || ip.octets()[0] == 0
                    || ip.octets()[0] >= 240
                    || ip.octets()[0] == 100 && (64..=127).contains(&ip.octets()[1])
            }
            std::net::IpAddr::V6(ip) => {
                ip.is_loopback()
                    || ip.is_unspecified()
                    || ip.is_multicast()
                    || (ip.segments()[0] & 0xfe00) == 0xfc00
                    || (ip.segments()[0] & 0xffc0) == 0xfe80
                    || ip.to_ipv4_mapped().is_some()
            }
        })
    {
        return Err("Publisher resolves to a non-public network address".into());
    }
    Ok(addresses)
}
fn register_publisher(
    connection: &rusqlite::Connection,
    p: &GovernmentPublisher,
) -> rusqlite::Result<()> {
    let mut p=p.clone();
    // A partial directory refresh may add evidence, but must not erase known
    // domains or publication routes acquired in an earlier successful pass.
    if let Some((hosts,routes,topics))=connection.query_row("SELECT hosts_json,routes_json,topics_json FROM government_publishers WHERE id=?1",[&p.id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()? {
        for host in serde_json::from_str::<Vec<String>>(&hosts).unwrap_or_default() { if !p.hosts.contains(&host) {p.hosts.push(host);} }
        for route in serde_json::from_str::<Vec<SourceRoute>>(&routes).unwrap_or_default() { if !p.routes.iter().any(|r|r.url==route.url) {p.routes.push(route);} }
        for topic in serde_json::from_str::<Vec<String>>(&topics).unwrap_or_default() { if !p.topics.contains(&topic) {p.topics.push(topic);} }
    }
    connection.execute("INSERT INTO government_publishers(id,name_en,name_ar,kind,parent_id,hosts_json,topics_json,routes_json,evidence_url,verified_at)
 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(id) DO UPDATE SET name_en=excluded.name_en,name_ar=excluded.name_ar,kind=excluded.kind,
 parent_id=COALESCE(excluded.parent_id,government_publishers.parent_id),hosts_json=excluded.hosts_json,routes_json=excluded.routes_json,topics_json=excluded.topics_json,evidence_url=excluded.evidence_url,verified_at=excluded.verified_at",
 params![p.id,p.name_en,p.name_ar,p.kind,p.parent_id,serde_json::to_string(&p.hosts).unwrap(),serde_json::to_string(&p.topics).unwrap(),serde_json::to_string(&p.routes).unwrap(),p.evidence_url,p.verified_at])?;
    let source = format!("gov:{}", p.id);
    connection.execute(
        "INSERT OR IGNORE INTO sources(id,display_name,authority) VALUES(?1,?2,'primary')",
        params![source, p.name_en],
    )?;
    connection.execute(
        "INSERT OR IGNORE INTO catalogue_sources(id,status) VALUES(?1,'idle')",
        [&source],
    )?;
    let generation: i64 = connection.query_row(
        "SELECT generation FROM government_publishers WHERE id=?1",
        [&p.id],
        |r| r.get(0),
    )?;
    for route in &p.routes {
        if matches!(route.kind.as_str(), "paid" | "api" | "via") {
            continue;
        }
        if register_concrete_route(connection,&p,route,generation)? {
            continue;
        }
        queue_listing(connection,&p.id,&p.kind,&route.url,generation,true,None)?;
    }
    Ok(())
}
/// A file explicitly recorded in verified publisher routes is catalogue
/// evidence, not a listing to crawl or permission to download its contents.
fn register_concrete_route(c: &rusqlite::Connection, p: &GovernmentPublisher, route: &SourceRoute, generation: i64) -> rusqlite::Result<bool> {
    let Ok(url)=valid_route(&route.url) else{return Ok(false);};
    let format=resource_format(&url, "").unwrap_or_default();
    let sitemap=sitemap_resource(&url, &format);
    let tabular=!sitemap&&matches!(format.as_str(),"csv"|"tsv"|"xls"|"xlsx"|"xlsb"|"ods"|"json"|"xml");
    let publication=matches!(format.as_str(),"pdf"|"docx"|"doc");
    if !tabular&&!publication {return Ok(false);}
    c.execute("UPDATE government_discovery_queue SET state='done',message='Verified file route catalogued; contents download on demand' WHERE publisher_id=?1 AND url=?2 AND generation=?3 AND state IN ('pending','failed')",params![p.id,route.url,generation])?;
    let host=url.host_str().unwrap();
    c.execute("INSERT OR IGNORE INTO government_resource_hosts(publisher_id,host,evidence_url) VALUES(?1,?2,?3)",params![p.id,host,p.evidence_url])?;
    let title=url.path().rsplit('/').next().filter(|s|!s.is_empty()).unwrap_or("Official resource");
    if publication {
        let id=c.query_row("SELECT id FROM government_publications WHERE publisher_id=?1 AND url=?2 ORDER BY first_seen_at LIMIT 1",params![p.id,route.url],|r|r.get::<_,String>(0)).optional()?.unwrap_or_else(||format!("gov:{}:{}",p.id,short_hash(&route.url)));
        c.execute("INSERT INTO government_publications(id,publisher_id,title,language,kind,url,listing_url,format,topics_json,first_seen_at,last_seen_at,generation) VALUES(?1,?2,?3,'und','publication',?4,?5,?6,?7,?8,?8,?9) ON CONFLICT(id) DO UPDATE SET generation=excluded.generation,removed_at=NULL",params![id,p.id,title,route.url,p.evidence_url,format,serde_json::to_string(&p.topics).unwrap(),p.verified_at,generation])?;
    }else{
        let id=c.query_row("SELECT dataset_id FROM dataset_catalogue d WHERE publisher_id=?1 AND EXISTS(SELECT 1 FROM json_each(d.resources_json) r WHERE json_extract(r.value,'$.url')=?2) ORDER BY first_seen_at LIMIT 1",params![p.id,route.url],|r|r.get::<_,String>(0)).optional()?.unwrap_or_else(||format!("gov:{}:{}",p.id,short_hash(&route.url)));
        let resource=CatalogueResource{id:"official-file".into(),name:title.into(),format,url:route.url.clone(),size:None,tabular:true};
        let added=c.execute("INSERT OR IGNORE INTO dataset_catalogue(dataset_id,source_id,native_id,publisher_id,publisher_name_en,publisher_name_ar,title_en,description_en,categories_json,tags_json,resources_json,access,first_seen_at,last_seen_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'[\"official\"]',?10,'file',?11,?11)",params![id,format!("gov:{}",p.id),short_hash(&route.url),p.id,p.name_en,p.name_ar,title,format!("Official file route evidenced by {}. Contents not downloaded or checked on this device.",p.evidence_url),serde_json::to_string(&p.topics).unwrap(),serde_json::to_string(&vec![resource]).unwrap(),p.verified_at])?;
        if added>0 {
            use crate::index::ingest::Embedder;
            let searchable=format!("{title} {} {} {}",p.name_en,p.name_ar,p.topics.join(" "));
            let embedding=crate::index::embedding::DeterministicLocalEmbedder.embed(&searchable).map_err(|e|rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other(e))))?;
            let rowid:i64=c.query_row("SELECT rowid FROM dataset_catalogue WHERE dataset_id=?1",[&id],|r|r.get(0))?;
            c.execute("INSERT INTO dataset_catalogue_vec(dataset_rowid,embedding) VALUES(?1,?2)",params![rowid,crate::index::ingest::f32_blob(&embedding)])?;
        }
        c.execute("UPDATE dataset_catalogue SET removed_at=NULL WHERE dataset_id=?1",[&id])?;
        c.execute("INSERT INTO government_dataset_seen(publisher_id,dataset_id,generation) VALUES(?1,?2,?3) ON CONFLICT(publisher_id,dataset_id) DO UPDATE SET generation=excluded.generation",params![p.id,id,generation])?;
    }
    Ok(true)
}
fn publisher(
    id: String,
    en: String,
    ar: String,
    kind: String,
    hosts: Vec<String>,
    topics: Vec<String>,
    routes: Vec<SourceRoute>,
    evidence: String,
) -> GovernmentPublisher {
    GovernmentPublisher {
        id,
        name_en: en,
        name_ar: ar,
        kind,
        parent_id: None,
        hosts,
        topics,
        routes,
        evidence_url: evidence,
        verified_at: Utc::now().date_naive().to_string(),
        state: "unexamined".into(),
        last_attempt_at: None,
        last_success_at: None,
        message: None,
        findings: Vec::new(),
        paused: false,
        pending: 0,
        datasets: 0,
        publications: 0,
    }
}
pub fn seed(database: &Database) -> Result<(), String> {
    database.with_connection(|c| {
  c.execute_batch(include_str!("government_schema.sql"))?;
  for entry in super::register::entries().iter().filter(|e|!matches!(e.kind.as_str(),"international"|"commercial")&&e.id!="gastat_internal") {
   if c.query_row("SELECT 1 FROM government_publishers WHERE id=?1",[&entry.id],|_|Ok(())).optional()?.is_some(){continue;}
   let mut routes=entry.routes.clone();
   for host in &entry.hosts {
    if !routes.iter().any(|r| url::Url::parse(&r.url).ok().and_then(|u|u.host_str().map(str::to_owned)).as_deref()==Some(host.as_str())){
     routes.push(SourceRoute{kind:"page".into(),url:format!("https://{host}/"),note:Some("Verified host from existing source register; routes not yet explored".into())});
    }
   }
   if entry.id=="sama" {for cid in super::connectors::sama_portal::CATEGORY_IDS {routes.push(SourceRoute{kind:"page".into(),url:super::connectors::sama_portal::category_url(cid).expect("Registered SAMA category"),note:Some("Official SAMA statistical category".into())});}}
   let mut p=publisher(entry.id.clone(),entry.name.en.clone(),entry.name.ar.clone(),entry.kind.clone(),entry.hosts.clone(),entry.domains.clone(),routes,"Existing dated Saudi source register".into());
   p.verified_at=entry.observed.date.clone();
   register_publisher(c,&p)?;
  }
  register_publisher(c,&publisher("government-directory".into(),"National government directory".into(),"دليل الجهات الحكومية".into(),"directory".into(),vec!["my.gov.sa".into()],vec![],vec![SourceRoute{kind:"catalogue".into(),url:"https://my.gov.sa/en/agencies".into(),note:Some("Completeness baseline; unresolved while access is blocked".into())}],"https://my.gov.sa/en/agencies".into()))?;
  let supplement:serde_json::Value=serde_json::from_str(include_str!("ministry_directory.json")).unwrap();
  for row in supplement["ministries"].as_array().unwrap(){
   let values=row.as_array().unwrap();let id=values[0].as_str().unwrap();
   let official=values[3].as_str().unwrap();let host=url::Url::parse(official).unwrap().host_str().unwrap().to_owned();
   let existing=c.query_row("SELECT hosts_json,routes_json,topics_json FROM government_publishers WHERE id=?1",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()?;
   let (mut hosts,mut routes,topics)=existing.map(|(h,r,t)|(serde_json::from_str::<Vec<String>>(&h).unwrap(),serde_json::from_str::<Vec<SourceRoute>>(&r).unwrap(),serde_json::from_str::<Vec<String>>(&t).unwrap())).unwrap_or_default();
   if !hosts.contains(&host){hosts.push(host);} if !routes.iter().any(|r|r.url==official){routes.push(SourceRoute{kind:"page".into(),url:official.into(),note:None});}
   // The former combined tourism entry keeps its identity; authority gets its own ID when discovered.
   if id=="moe" && !routes.iter().any(|r|r.url==UNIVERSITY_DATA_URL) { routes.push(SourceRoute{kind:"directory".into(),url:UNIVERSITY_DATA_URL.into(),note:Some("Public data source explicitly linked by the official universities directory script".into())}); }
   let mut p=publisher(id.into(),values[1].as_str().unwrap().into(),values[2].as_str().unwrap().into(),"ministry".into(),hosts,topics,routes,supplement["sourceUrl"].as_str().unwrap().into());
   p.verified_at=supplement["capturedAt"].as_str().unwrap_or("2026-10-06").into();
   register_publisher(c,&p)?;
  }
  let universities:serde_json::Value=serde_json::from_str(include_str!("university_directory.json")).unwrap();
  for row in universities["universities"].as_array().unwrap() {
   let row=row.as_array().unwrap();
   register_university(c,row[0].as_str().unwrap(),row[1].as_str().unwrap(),row[2].as_str().unwrap(),row[3].as_str().unwrap(),universities["capturedAt"].as_str().unwrap())?;
  }
  // These exact official routes already belong to the preserved register
  // manifests. Expose them without claiming that readable content is stored.
  for registry in crate::opendata::packs::manifest::registers().map_err(|e|rusqlite::Error::InvalidParameterName(e))?.registries {
   let host=url::Url::parse(&registry.url).ok().and_then(|u|u.host_str().map(str::to_owned));
   let publisher=if host.as_deref()==Some("cma.gov.sa") {"cma"} else if host.as_deref().is_some_and(|h|h.trim_start_matches("www.")=="sama.gov.sa") {"sama"} else {continue;};
   let title=match registry.id.as_str() {"cma_registered_accounting_firms"=>"Registered accounting firms", "sama_licensed_banks"=>"Licensed banks", "sama_licensed_finance_companies"=>"Licensed finance companies", "sama_licensed_payment_providers"=>"Licensed payment service providers", _=>continue};
   let generation:i64=c.query_row("SELECT generation FROM government_publishers WHERE id=?1",[publisher],|r|r.get(0))?;
   c.execute("INSERT OR IGNORE INTO government_publications(id,publisher_id,title,language,kind,url,listing_url,format,topics_json,first_seen_at,last_seen_at,generation,error) VALUES(?1,?2,?3,'en','register',?4,?4,'html',?5,'2026-10-04','2026-10-04',?6,?7)",params![format!("register:{}",registry.id),publisher,title,registry.url,serde_json::to_string(&vec![registry.category.as_deref().unwrap_or("capital markets")]).unwrap(),generation,registry.import_only.then_some("Browser download required; import the official HTML export")])?;
   if !registry.import_only {c.execute("INSERT OR IGNORE INTO government_discovery_queue(publisher_id,url,generation,priority) VALUES(?1,?2,?3,2)",params![publisher,registry.url,generation])?;}
  }
  c.execute("INSERT OR IGNORE INTO government_inventory_snapshots(id,source_url,captured_at,expected_entities,captured_entities,complete,evidence) VALUES('national-2026-10-06',?1,'2026-10-06',363,0,0,?2)",params![supplement["nationalDirectoryUrl"].as_str(),supplement["nationalEvidence"].as_str()])?;
  reconcile_routes(c,None)?;
  // Recover work interrupted by application shutdown, never discard the queue.
  c.execute("UPDATE government_discovery_queue SET state='pending' WHERE state='running'",[])?;
  c.execute("UPDATE government_discovery_attempts SET outcome='interrupted',finished_at=?1,message='Application stopped; route retained for resumption' WHERE outcome='running'",[Utc::now().to_rfc3339()])?;
  Ok(())
 }).map_err(db_error)
}
pub fn coverage(database: &Database) -> Result<GovernmentCoverage, String> {
    database.with_connection(|c| {
  let mut statement=c.prepare("SELECT id,name_en,name_ar,kind,parent_id,hosts_json,topics_json,routes_json,evidence_url,verified_at,state,last_attempt_at,last_success_at,message,paused,
   (SELECT COUNT(*) FROM government_discovery_queue q WHERE q.publisher_id=p.id AND q.generation=p.generation AND q.state IN ('pending','running')),
   (SELECT COUNT(*) FROM dataset_catalogue d WHERE d.publisher_id=p.id AND d.removed_at IS NULL AND EXISTS(SELECT 1 FROM json_each(d.resources_json) r WHERE json_extract(r.value,'$.tabular')=1)),
   (SELECT COUNT(*) FROM government_publications d WHERE d.publisher_id=p.id AND d.removed_at IS NULL),
   (SELECT json_group_array(message) FROM (SELECT message FROM government_publisher_findings f WHERE f.publisher_id=p.id ORDER BY code))
   FROM government_publishers p ORDER BY CASE kind WHEN 'ministry' THEN 0 ELSE 1 END,name_en")?;
  let publishers=statement.query_map([],|r|Ok(GovernmentPublisher{id:r.get(0)?,name_en:r.get(1)?,name_ar:r.get(2)?,kind:r.get(3)?,parent_id:r.get(4)?,hosts:serde_json::from_str(&r.get::<_,String>(5)?).unwrap_or_default(),topics:serde_json::from_str(&r.get::<_,String>(6)?).unwrap_or_default(),routes:serde_json::from_str(&r.get::<_,String>(7)?).unwrap_or_default(),evidence_url:r.get(8)?,verified_at:r.get(9)?,state:r.get(10)?,last_attempt_at:r.get(11)?,last_success_at:r.get(12)?,message:r.get(13)?,findings:serde_json::from_str(&r.get::<_,String>(18)?).unwrap_or_default(),paused:r.get::<_,i64>(14)?!=0,pending:r.get::<_,i64>(15)? as usize,datasets:r.get::<_,i64>(16)? as usize,publications:r.get::<_,i64>(17)? as usize}))?.collect::<Result<Vec<_>,_>>()?;
  let (expected,complete,message)=c.query_row("SELECT expected_entities,complete,evidence FROM government_inventory_snapshots WHERE source_url='https://my.gov.sa/en/agencies' ORDER BY captured_at DESC LIMIT 1",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?)))?;
  Ok(GovernmentCoverage{publishers,directory_complete:complete!=0,expected_entities:expected as usize,directory_message:message})
 }).map_err(db_error)
}
pub fn control(database: &Database, id: Option<&str>, action: &str) -> Result<(), String> {
    if !matches!(action, "pause" | "resume" | "refresh") {
        return Err("Unknown discovery action".into());
    }
    database.with_connection(|c|{
  if let Some(id)=id { if c.query_row("SELECT 1 FROM government_publishers WHERE id=?1",[id],|_|Ok(())).optional()?.is_none(){return Err(rusqlite::Error::InvalidParameterName("Unknown government publisher".into()));} }
  c.execute("UPDATE government_publishers SET paused=?2 WHERE ?1 IS NULL OR id=?1",params![id,i64::from(action=="pause")])?;
  if action=="refresh" {
   c.execute("UPDATE government_publishers SET generation=generation+1,state='unexamined',next_refresh_at=NULL WHERE ?1 IS NULL OR id=?1",[id])?;
   reconcile_routes(c,id)?;
  }
  Ok(())
 }).map_err(db_error)
}
fn reconcile_routes(c: &rusqlite::Connection, id: Option<&str>) -> rusqlite::Result<()> {
    let mut stmt=c.prepare("SELECT id,name_en,name_ar,kind,hosts_json,topics_json,routes_json,evidence_url,verified_at,generation FROM government_publishers WHERE ?1 IS NULL OR id=?1")?;
    let rows=stmt.query_map([id],|r|Ok((publisher(r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,serde_json::from_str(&r.get::<_,String>(4)?).unwrap_or_default(),serde_json::from_str(&r.get::<_,String>(5)?).unwrap_or_default(),serde_json::from_str(&r.get::<_,String>(6)?).unwrap_or_default(),r.get(7)?),r.get::<_,String>(8)?,r.get::<_,i64>(9)?)))?.collect::<Result<Vec<_>,_>>()?;
    for (mut p,verified_at,generation) in rows {
        p.verified_at=verified_at;
        for route in &p.routes {
            if !matches!(route.kind.as_str(),"api"|"via"|"paid")&&!register_concrete_route(c,&p,route,generation)? {
                queue_listing(c,&p.id,&p.kind,&route.url,generation,true,None)?;
            }
        }
    }
    // Upgrade existing resumable queues without changing their attempts/state.
    let mut stmt=c.prepare("SELECT q.publisher_id,q.url,q.generation FROM government_discovery_queue q LEFT JOIN government_discovery_order o USING(publisher_id,url,generation) WHERE o.publisher_id IS NULL")?;
    let rows=stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?)))?.collect::<Result<Vec<_>,_>>()?;
    for (id,url,generation) in rows {record_listing_order(c,&id,&url,generation,None)?;}
    Ok(())
}
pub fn host_allowed(database: &Database, source: &str, host: &str) -> bool {
    let Some(id) = source.strip_prefix("gov:") else {
        return false;
    };
    if !public_host(host) {
        return false;
    }
    database
        .with_connection(|c| {
            let hosts = c
                .query_row(
                    "SELECT hosts_json FROM government_publishers WHERE id=?1",
                    [id],
                    |r| r.get::<_, String>(0),
                )
                .optional()?;
            let matched = hosts
                .and_then(|h| serde_json::from_str::<Vec<String>>(&h).ok())
                .is_some_and(|hosts| {
                    hosts
                        .iter()
                        .any(|h| h.trim_start_matches("www.") == host.trim_start_matches("www."))
                });
            Ok(matched
                || c.query_row(
                    "SELECT 1 FROM government_resource_hosts WHERE publisher_id=?1 AND host=?2",
                    params![id, host],
                    |_| Ok(()),
                )
                .optional()?
                .is_some())
        })
        .unwrap_or(false)
}
pub fn clean_text(html: &str) -> String {
    let stripped = Regex::new("(?is)<(?:script|style)\\b[^>]*>.*?</(?:script|style)>")
        .unwrap()
        .replace_all(html, " ")
        .into_owned();
    let text = Regex::new("(?s)<[^>]+>")
        .unwrap()
        .replace_all(&stripped, " ");
    text.replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn relevant(value: &str) -> bool {
    let value = value.to_lowercase();
    [
        "data",
        "stat",
        "report",
        "publication",
        "archive",
        "regulation",
        "law",
        "register",
        "license",
        "licence",
        "بيانات",
        "إحص",
        "احص",
        "تقرير",
        "تقارير",
        "إصدارات",
        "نظام",
        "لائحة",
        "أرشيف",
    ]
    .iter()
    .any(|word| value.contains(word))
}
#[derive(Debug)]
pub struct DiscoveredLink {
    pub url: String,
    pub title: String,
    pub format: String,
    pub tabular: bool,
    pub publication: bool,
    pub period: Option<String>,
}

// Classify only evidence present in the official link. Download handlers often
// have no file extension themselves; their filename or MIME attributes do.
fn file_format(value: &str) -> Option<String> {
    let value = value.split(['?', '#']).next()?.rsplit('/').next()?;
    let extension = value.rsplit_once('.')?.1.to_ascii_lowercase();
    matches!(extension.as_str(), "csv" | "tsv" | "xls" | "xlsx" | "xlsb" | "ods" | "json" | "xml" | "pdf" | "docx" | "doc").then_some(extension)
}

fn link_attribute(attributes: &str, name: &str) -> Option<String> {
    static ATTRIBUTES: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let expression = ATTRIBUTES.get_or_init(|| Regex::new(
        r#"(?s)(?:^|\s)([A-Za-z_:][A-Za-z0-9_:.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'<>`=]+))"#
    ).unwrap());
    // Consume each complete attribute so href/type text inside a quoted title
    // cannot become a resource URL or a file-type declaration.
    let captured = expression.captures_iter(attributes).find(|cap| cap[1].eq_ignore_ascii_case(name))?;
    let value = (2..=4).find_map(|index| captured.get(index))?.as_str();
    Some(value.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'"))
}

fn query_filename(url: &url::Url) -> Option<String> {
    url.query_pairs().find_map(|(key, value)| {
        matches!(key.to_ascii_lowercase().as_str(), "file" | "filename" | "file_name" | "download" | "attachment" | "path")
            .then_some(value.into_owned()).filter(|value| file_format(value).is_some())
    })
}

fn resource_format(url: &url::Url, attributes: &str) -> Option<String> {
    file_format(url.path())
        .or_else(|| query_filename(url).and_then(|value| file_format(&value)))
        .or_else(|| link_attribute(attributes, "download").and_then(|value| file_format(&value)))
        .or_else(|| {
            let mime = link_attribute(attributes, "type")?;
            match mime.split(';').next()?.trim().to_ascii_lowercase().as_str() {
                "application/pdf" => Some("pdf"),
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => Some("docx"),
                "application/msword" => Some("doc"),
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Some("xlsx"),
                "application/vnd.ms-excel" => Some("xls"),
                "application/vnd.oasis.opendocument.spreadsheet" => Some("ods"),
                "text/csv" => Some("csv"),
                "text/tab-separated-values" => Some("tsv"),
                "application/json" => Some("json"),
                "application/xml" | "text/xml" => Some("xml"),
                _ => None,
            }.map(str::to_owned)
        })
}

fn sitemap_resource(url: &url::Url, format: &str) -> bool {
    format == "xml" && (url.path().to_ascii_lowercase().contains("sitemap")
        || query_filename(url).is_some_and(|name| name.to_ascii_lowercase().contains("sitemap")))
}

pub fn links(listing: &str, body: &[u8]) -> Result<Vec<DiscoveredLink>, String> {
    let html = std::str::from_utf8(body).map_err(db_error)?;
    let base = valid_route(listing)?;
    let anchors = Regex::new(r#"(?is)<a\b((?:[^>"']|"[^"]*"|'[^']*')*)>(.*?)</a>"#).unwrap();
    let mut output = Vec::new();
    let mut seen = BTreeSet::new();
    for cap in anchors.captures_iter(html) {
        let Some(href) = link_attribute(&cap[1], "href") else { continue; };
        let Ok(mut url) = base.join(&href) else {
            continue;
        };
        url.set_fragment(None);
        if valid_route(url.as_str()).is_err() || !seen.insert(url.to_string()) {
            continue;
        }
        let title = clean_text(&cap[2]);
        let title = if title.is_empty() {
            link_attribute(&cap[1], "aria-label").or_else(|| link_attribute(&cap[1], "title"))
                .or_else(|| link_attribute(&cap[1], "download")).unwrap_or_default()
        } else { title };
        let format = resource_format(&url, &cap[1]).unwrap_or_default();
        let sitemap = sitemap_resource(&url, &format);
        let tabular = !sitemap && matches!(
            format.as_str(),
            "csv" | "tsv" | "xls" | "xlsx" | "xlsb" | "ods" | "json" | "xml"
        );
        let mut publication = matches!(format.as_str(), "pdf" | "docx" | "doc");
        if Regex::new(r"(?i)\b(?:application|registration|feedback|request)\s+form\b|\b(?:privacy|cookie)\s+policy\b|نموذج|سياسة الخصوصية").unwrap().is_match(&title) {
            continue;
        }
        let same_host = url.host_str().map(|h| h.trim_start_matches("www."))
            == base.host_str().map(|h| h.trim_start_matches("www."));
        let pagination = Regex::new(r"(?i)(page|pagenumber|start|offset|delta)=\d+|/page/\d+")
            .unwrap()
            .is_match(url.as_str());
        let directory = base.host_str() == Some("my.gov.sa") && base.path().contains("/agencies");
        let language = matches!(
            title.to_lowercase().as_str(),
            "english" | "العربية" | "عربي" | "العربيّة"
        );
        if !tabular
            && !publication
            && (!same_host
                || (!relevant(&format!("{title} {}", url.path()))
                    && !pagination
                    && !language
                    && !sitemap
                    && !(directory && url.path().contains("/agencies"))))
        {
            continue;
        }
        if !tabular && !publication && !pagination && !directory {
            let path = url.path().to_lowercase();
            publication = register_resource(&path,&title) || (path.contains("report")
                || path.contains("publication")
                || path.contains("regulation"))
                && path.rsplit('/').next().is_some_and(|segment| {
                    segment.len() > 5
                        && !matches!(
                            segment,
                            "reports" | "publications" | "regulations" | "archive"
                        )
                });
        }
        let period = Regex::new(r"\b(?:19|20)\d{2}\b")
            .unwrap()
            .find(&title)
            .map(|year| year.as_str().to_owned());
        output.push(DiscoveredLink {
            period,
            title: if title.is_empty() {
                url.path()
                    .rsplit('/')
                    .next()
                    .unwrap_or("Official publication")
                    .into()
            } else {
                title
            },
            url: url.into(),
            format: if tabular || matches!(format.as_str(), "pdf" | "docx" | "doc") {
                format
            } else {
                "html".into()
            },
            tabular,
            publication,
        });
    }
    // Sitemap indexes remain discovery pages; concrete files keep their type.
    let locations = Regex::new(r"(?is)<loc>\s*([^<]+)\s*</loc>").unwrap();
    for cap in locations.captures_iter(html) {
        let candidate = cap[1].replace("&amp;", "&");
        if let Ok(url) = valid_route(&candidate) {
            let format=resource_format(&url, "").unwrap_or_default();
            let sitemap=sitemap_resource(&url, &format);
            let tabular=!sitemap&&matches!(format.as_str(),"csv"|"tsv"|"xls"|"xlsx"|"xlsb"|"ods"|"json"|"xml");
            let publication=matches!(format.as_str(),"pdf"|"docx"|"doc");
            if (url.host_str() == base.host_str() || tabular || publication)
                && seen.insert(url.to_string())
                && (relevant(url.path()) || sitemap || tabular || publication)
            {
                let title=url.path().rsplit('/').next().unwrap_or("Official sitemap entry").to_owned();
                output.push(DiscoveredLink {
                    period: None,
                    url: url.into(),
                    title,
                    format: if tabular||publication {format}else{"html".into()},
                    tabular,
                    publication,
                });
            }
        }
    }
    Ok(output)
}
fn register_resource(path: &str, title: &str) -> bool {
    let text=format!("{path} {title}").to_lowercase();
    ["licensed", "licenced", "licenseentities", "localbanks", "registered accounting", "سجل الجهات", "قائمة المرخص", "الجهات المرخص", "الشركات المرخص"].iter().any(|term|text.contains(term))
}
pub fn robots_allows(body: &str, path: &str) -> bool {
    let mut groups: Vec<(Vec<String>, Vec<(bool, String)>)> = Vec::new();
    let mut agents = Vec::new();
    let mut rules = Vec::new();
    for line in body.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if key.eq_ignore_ascii_case("user-agent") {
            if !rules.is_empty() {
                groups.push((std::mem::take(&mut agents), std::mem::take(&mut rules)));
            }
            agents.push(value.to_lowercase());
        } else if key.eq_ignore_ascii_case("allow") || key.eq_ignore_ascii_case("disallow") {
            if !agents.is_empty() && !value.is_empty() {
                rules.push((key.eq_ignore_ascii_case("allow"), value.into()));
            }
        }
    }
    groups.push((agents, rules));
    let specific = groups
        .iter()
        .any(|(a, _)| a.iter().any(|a| a != "*" && crate::brand::ID.contains(a)));
    let mut matches = Vec::new();
    for (agents, rules) in groups {
        if agents.iter().any(|a| {
            if specific {
                a != "*" && crate::brand::ID.contains(a)
            } else {
                a == "*"
            }
        }) {
            for (allow, rule) in rules {
                let pattern = format!(
                    "^{}",
                    regex::escape(&rule)
                        .replace("\\*", ".*")
                        .replace("\\$", "$")
                );
                if Regex::new(&pattern).is_ok_and(|r| r.is_match(path)) {
                    matches.push((rule.len(), allow));
                }
            }
        }
    }
    matches.into_iter().max().is_none_or(|(_, allow)| allow)
}
pub async fn check_robots(
    database: &Database,
    http: &HttpClient,
    source: &str,
    url: &url::Url,
    cancel: &CancellationToken,
) -> Result<(), String> {
    if crate::opendata::offline(database)? {
        return Err("Offline mode prevents new downloads".into());
    }
    let plan = |url: url::Url| FetchPlan {
        cache_key: url.to_string(),
        url,
        headers: Vec::new(),
        max_age: Duration::from_secs(86400),
        force_refresh: false,
        offline: false,
    };
    let mut robot = url.clone();
    robot.set_path("/robots.txt");
    robot.set_query(None);
    let robot_plan = plan(robot);
    match http
        .gather(source, &robot_plan, Duration::from_secs(1), cancel)
        .await
    {
        Ok(raw) => {
            if raw.warning.is_some() {
                return Err("Could not check current robots policy".into());
            }
            let body = String::from_utf8_lossy(&raw.bytes);
            // Conservatively honour advertised delays. Long waits require a
            // browser/import instead of holding a desktop discovery session.
            let delay = body
                .lines()
                .filter_map(|line| line.split_once(':'))
                .filter(|(key, _)| key.trim().eq_ignore_ascii_case("crawl-delay"))
                .filter_map(|(_, value)| value.trim().parse::<f64>().ok())
                .filter(|value| value.is_finite())
                .fold(1.0, f64::max);
            if delay > 30.0 {
                return Err("Publisher crawl delay exceeds the automatic-session policy; use its official page and import".into());
            }
            if delay > 1.0 {
                tokio::select! {_=cancel.cancelled()=>return Err("Discovery cancelled".into()),_=tokio::time::sleep(Duration::from_secs_f64(delay))=>{}}
            }
            // Only explicitly advertised sitemap routes are queued; no endpoint
            // guessing, cross-host expansion or robots bypasses.
            if let Some(id) = source.strip_prefix("gov:") {
                for (_, value) in body
                    .lines()
                    .filter_map(|line| line.split_once(':'))
                    .filter(|(key, _)| key.trim().eq_ignore_ascii_case("sitemap"))
                {
                    if let Ok(sitemap) = valid_route(value.trim())
                        && sitemap.host_str() == url.host_str()
                    {
                        database.with_connection(|c|c.execute("INSERT OR IGNORE INTO government_discovery_queue(publisher_id,url,generation,priority) SELECT id,?2,generation,1 FROM government_publishers WHERE id=?1",params![id,sitemap.as_str()]).map(|_|())).map_err(db_error)?;
                    }
                }
            }
            if !robots_allows(
                &body,
                &format!(
                    "{}{}",
                    url.path(),
                    url.query().map(|q| format!("?{q}")).unwrap_or_default()
                ),
            ) {
                return Err("Robots policy disallows automated access; open the official page and import a file".into());
            }
            http.save_validated_cache(source, &robot_plan, &raw)
                .map_err(db_error)?;
        }
        Err(e) if e.to_string().contains("HTTP 404") || e.to_string().contains("HTTP 410") => {}
        Err(e) => return Err(format!("Robots policy could not be checked: {e}")),
    }
    Ok(())
}
pub async fn gather_public(
    database: &Database,
    http: &HttpClient,
    source: &str,
    target: &str,
    cancel: &CancellationToken,
) -> Result<crate::sources::connector::RawPayload, String> {
    gather_public_with_refresh(database, http, source, target, cancel, false).await
}
pub async fn gather_public_with_refresh(
    database: &Database,
    http: &HttpClient,
    source: &str,
    target: &str,
    cancel: &CancellationToken,
    force_refresh: bool,
) -> Result<crate::sources::connector::RawPayload, String> {
    if crate::opendata::offline(database)? {
        return Err("Offline mode prevents new downloads".into());
    }
    let url = valid_route(target)?;
    let plan = FetchPlan {
        cache_key: url.to_string(),
        url,
        headers: Vec::new(),
        max_age: Duration::from_secs(86400),
        force_refresh,
        offline: false,
    };
    let raw = http
        .gather(source, &plan, Duration::from_secs(1), cancel)
        .await
        .map_err(db_error)?;
    if let Some(warning) = &raw.warning {
        return Err(warning.clone());
    }
    if crate::opendata::connectors::saudi::challenge::detect(&raw.content_type, &raw.bytes, true)
        .is_some()
    {
        return Err("Browser challenge: open the official page and import the file".into());
    }
    Ok(raw)
}
async fn discover_one(
    database: &Database,
    http: &HttpClient,
    p: &GovernmentPublisher,
    target: String,
    generation: i64,
    cancel: CancellationToken,
) -> Result<(), String> {
    let source = format!("gov:{}", p.id);
    let now = Utc::now().to_rfc3339();
    let raw = gather_public_with_refresh(database, http, &source, &target, &cancel, generation > 1)
        .await?;
    if cancel.is_cancelled() || interrupted(database, &p.id, generation)?.is_some() {
        return Err("Discovery interrupted; route retained for resumption".into());
    }
    if let Some(host) = url::Url::parse(&raw.url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
    {
        super::reachability::record_state(
            database,
            &host,
            super::HostState::Reachable,
            "Official publisher listing retrieved on this device",
            &now,
            None,
        )?;
    }
    let cache = FetchPlan {
        url: url::Url::parse(&target).map_err(db_error)?,
        cache_key: target.clone(),
        headers: vec![],
        max_age: Duration::from_secs(86400),
        force_refresh: false,
        offline: false,
    };
    // Validating the listing also retains its original payload before catalogue FK references it.
    http.save_validated_cache(&source, &cache, &raw)
        .map_err(db_error)?;
    database.with_connection(|c|c.execute("INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,?2,?3,200,?4,?5,?6,?7,'network')",params![raw.content_hash,source,raw.url,raw.content_type,raw.bytes.len() as i64,raw.bytes,raw.fetched_at.timestamp()]).map(|_|())).map_err(db_error)?;
    let mut datasets = Vec::new();
    let discovered = links(&raw.url, &raw.bytes)?;
    if p.id == "government-directory" {
        record_directory_listing(database, &target, &raw.bytes, generation)?;
    }
    if p.id == "moe" && target == UNIVERSITY_DATA_URL {
        record_university_listing(database, &raw.bytes)?;
    }
    database.with_connection(|c|{
  c.execute("UPDATE government_publications SET generation=?3,last_seen_at=?4,removed_at=NULL WHERE publisher_id=?1 AND url=?2 AND kind='register'",params![p.id,target,generation,now])?;
  for link in &discovered {
   let url=valid_route(&link.url).map_err(|e|rusqlite::Error::InvalidParameterName(e))?;
   let host=url.host_str().unwrap();
   if link.tabular||link.publication {
    c.execute("INSERT OR IGNORE INTO government_resource_hosts(publisher_id,host,evidence_url) VALUES(?1,?2,?3)",params![p.id,host,target])?;
   }else if !p.hosts.iter().any(|h|h.trim_start_matches("www.")==host.trim_start_matches("www.")){continue;}
   if p.id=="government-directory" {
    queue_listing(c,&p.id,&p.kind,&link.url,generation,false,link.period.as_deref())?;continue;
   }
   if link.publication {
    let id=c.query_row("SELECT id FROM government_publications WHERE publisher_id=?1 AND url=?2 ORDER BY first_seen_at LIMIT 1",params![p.id,link.url],|r|r.get::<_,String>(0)).optional()?.unwrap_or_else(||format!("gov:{}:{}",p.id,short_hash(&link.url)));
    c.execute("INSERT INTO government_publications(id,publisher_id,title,language,kind,url,listing_url,format,topics_json,first_seen_at,last_seen_at,generation,period)
    VALUES(?1,?2,?3,?4,?12,?5,?6,?7,?8,?9,?9,?10,?11) ON CONFLICT(id) DO UPDATE SET title=excluded.title,last_seen_at=excluded.last_seen_at,generation=excluded.generation,removed_at=NULL,period=COALESCE(excluded.period,government_publications.period)",
    params![id,p.id,link.title,if link.title.chars().any(|x|('\u{0600}'..='\u{06ff}').contains(&x)){"ar"}else{"en"},link.url,target,link.format,serde_json::to_string(&p.topics).unwrap(),now,generation,link.period,if register_resource(&link.url,&link.title){"register"}else{"publication"}])?;
    if link.format=="html" {queue_listing(c,&p.id,&p.kind,&link.url,generation,false,link.period.as_deref())?;}
   }else if link.tabular {
    datasets.push(CatalogueDataset{dataset_id:format!("gov:{}:{}",p.id,short_hash(&link.url)),source_id:source.clone(),native_id:short_hash(&link.url),publisher_id:Some(p.id.clone()),publisher_name_en:Some(p.name_en.clone()),publisher_name_ar:Some(p.name_ar.clone()),title_en:Some(link.title.clone()),title_ar:None,description_en:Some(format!("Official resource listed on {target}")),description_ar:None,categories:p.topics.clone(),tags:vec!["official".into()],frequency:"unknown".into(),time_coverage:None,updated_at:None,resources:vec![CatalogueResource{id:"official-file".into(),name:link.title.clone(),format:link.format.clone(),url:link.url.clone(),size:None,tabular:true}],licence:None,licence_class:LicenceClass::Unknown,access:DatasetAccess::File,level:CoverageLevel::L1,first_seen_at:now.clone(),last_seen_at:now.clone(),removed_at:None});
   }else {
    queue_listing(c,&p.id,&p.kind,&link.url,generation,false,link.period.as_deref())?;
   }
  }
  Ok(())
 }).map_err(db_error)?;
    // Preserve the dataset identities from the existing ministry-specific adapter.
    if let Some(page) = super::connectors::ministry_pages::PAGES
        .iter()
        .find(|page| page.publisher_id == p.id && page.listing_url == target)
    {
        if let Ok(rows) = super::connectors::ministry_pages::parse(&raw.bytes, *page, &now) {
            for mut row in rows
                .into_iter()
                .filter(|r| r.resources.iter().any(|r| r.tabular))
            {
                if let Some(resource) = row.resources.first() {
                    datasets.retain(|d| !d.resources.iter().any(|r| r.url == resource.url));
                }
                row.source_id = source.clone();
                datasets.push(row);
            }
        }
    }
    // Existing SAMA adapter also resolves generated report links without guessing endpoints.
    if p.id == "sama" {
        if let Some(cid) = url::Url::parse(&target).ok().and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "cid")
                .and_then(|(_, v)| v.parse::<u16>().ok())
        }) {
            if let Ok(mut rows) =
                super::connectors::sama_portal::parse_category(&raw.bytes, cid, &now)
            {
                for row in &mut rows {
                    row.source_id = source.clone();
                    row.publisher_id = Some(p.id.clone());
                    datasets.retain(|existing| {
                        !existing.resources.iter().any(|resource| {
                            row.resources
                                .iter()
                                .any(|official| official.url == resource.url)
                        })
                    });
                }
                datasets.extend(rows);
            }
        }
    }
    super::catalogue::persist_page(
        database,
        &source,
        &target,
        &raw.content_hash,
        &now,
        &datasets,
    )?;
    database.with_connection(|c|{for dataset in &datasets{c.execute("INSERT INTO government_dataset_seen(publisher_id,dataset_id,generation) VALUES(?1,?2,?3) ON CONFLICT(publisher_id,dataset_id) DO UPDATE SET generation=excluded.generation",params![p.id,dataset.dataset_id,generation])?;}Ok(())}).map_err(db_error)?;
    let cache = FetchPlan {
        url: url::Url::parse(&target).map_err(db_error)?,
        cache_key: target,
        headers: vec![],
        max_age: Duration::from_secs(86400),
        force_refresh: false,
        offline: false,
    };
    http.save_validated_cache(&source, &cache, &raw)
        .map_err(db_error)?;
    Ok(())
}
pub fn short_hash(value: &str) -> String {
    use sha2::Digest;
    hex::encode(&sha2::Sha256::digest(value.as_bytes())[..12])
}
const UNIVERSITY_DATA_URL: &str =
    "https://www.moe.gov.sa/ar/education/highereducation/DataSources/GovernmentUniversities.aspx";
fn register_university(
    c: &rusqlite::Connection,
    directory_id: &str,
    en: &str,
    ar: &str,
    website: &str,
    captured: &str,
) -> rusqlite::Result<()> {
    let url = url::Url::parse(website)
        .map_err(|e| rusqlite::Error::InvalidParameterName(e.to_string()))?;
    let host = url.host_str().filter(|h| public_host(h)).ok_or_else(|| {
        rusqlite::Error::InvalidParameterName("University website has no public host".into())
    })?;
    let id = coverage_host_id(c, host)?.unwrap_or_else(|| format!("moe-university-{directory_id}"));
    let existing = c
        .query_row(
            "SELECT hosts_json,routes_json FROM government_publishers WHERE id=?1",
            [&id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    let (mut hosts, mut routes) = existing
        .map(|(h, r)| {
            (
                serde_json::from_str::<Vec<String>>(&h).unwrap_or_default(),
                serde_json::from_str::<Vec<SourceRoute>>(&r).unwrap_or_default(),
            )
        })
        .unwrap_or_default();
    if !hosts.iter().any(|h| h == host) {
        hosts.push(host.into());
    }
    let safe = valid_route(website).is_ok() && !host.starts_with("edugate.");
    if safe && !routes.iter().any(|r| r.url == website) {
        routes.push(SourceRoute{kind:"page".into(),url:website.into(),note:Some("Website evidenced by the Ministry of Education university directory; publication routes unexamined".into())});
    }
    let mut p = publisher(
        id.clone(),
        en.into(),
        ar.into(),
        "university".into(),
        hosts,
        vec!["education".into()],
        routes,
        UNIVERSITY_DATA_URL.into(),
    );
    p.verified_at = captured.into();
    register_publisher(c, &p)?;
    let finding=if safe {
        "Arabic name and host verified by MOE; English label translated, parent organisation unresolved; publication routes unexamined"
    } else {
        "MOE lists an HTTP-only or student-service URL; HTTPS publication route unresolved. English label translated; parent organisation unresolved"
    };
    record_finding(c,&id,"university_metadata",finding,UNIVERSITY_DATA_URL,captured)?;
    // Migrate the old metadata-only message without clearing an access error.
    c.execute("UPDATE government_publishers SET message=NULL WHERE id=?1 AND (message=?2 OR message LIKE 'Arabic name and host verified by MOE;%' OR message LIKE 'MOE lists an HTTP-only or student-service URL;%')",params![id,finding])?;
    Ok(())
}
fn record_university_listing(db: &Database, bytes: &[u8]) -> Result<(), String> {
    let html = std::str::from_utf8(bytes).map_err(db_error)?;
    let tags = Regex::new(r"(?is)<site\b[^>]*>").unwrap();
    let attributes = Regex::new(r#"([A-Za-z]+)\s*=\s*["']([^"']*)["']"#).unwrap();
    let locked: serde_json::Value =
        serde_json::from_str(include_str!("university_directory.json")).unwrap();
    let captured = Utc::now().date_naive().to_string();
    let mut found = 0;
    db.with_connection(|c| {
        for tag in tags.find_iter(html) {
            let values = attributes
                .captures_iter(tag.as_str())
                .map(|a| {
                    (
                        a[1].to_lowercase(),
                        quick_xml::escape::unescape(&a[2])
                            .map(|s| s.into_owned())
                            .unwrap_or_else(|_| a[2].into()),
                    )
                })
                .collect::<std::collections::BTreeMap<_, _>>();
            let (Some(id), Some(ar), Some(website)) =
                (values.get("id"), values.get("title"), values.get("website"))
            else {
                continue;
            };
            if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_digit()) || ar.is_empty() {
                continue;
            }
            let en = locked["universities"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r[0].as_str() == Some(id.as_str()))
                .and_then(|r| r[1].as_str())
                .unwrap_or("English name unresolved");
            register_university(c, id, en, ar, website, &captured)?;
            found += 1;
        }
        Ok(())
    })
    .map_err(db_error)?;
    if found == 0 {
        return Err("Official university directory returned no verifiable site records; previous inventory retained".into());
    }
    Ok(())
}
/// Directory rows without a verified website remain explicit unresolved rows.
/// Incremental scans add entities and never remove the prior inventory.
fn record_directory_listing(
    db: &Database,
    target: &str,
    bytes: &[u8],
    generation: i64,
) -> Result<(), String> {
    let html = std::str::from_utf8(bytes).map_err(db_error)?;
    let base = valid_route(target)?;
    let anchors =
        Regex::new(r#"(?is)<a\b[^>]*href\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>"#).unwrap();
    let now = Utc::now().to_rfc3339();
    db.with_connection(|c|{
  if let Some(total)=directory_expected_total(&base,html) {
   c.execute("INSERT INTO government_inventory_snapshots(id,source_url,captured_at,expected_entities,captured_entities,complete,evidence) VALUES(?1,'https://my.gov.sa/en/agencies',?2,?3,0,0,'Entity total read from this live official directory pass; discovery is unfinished') ON CONFLICT(id) DO UPDATE SET expected_entities=excluded.expected_entities,captured_at=excluded.captured_at,complete=0",params![format!("national-live-generation-{generation}"),now,total])?;
  }
  for cap in anchors.captures_iter(html){
   let Ok(url)=base.join(&cap[1].replace("&amp;","&")) else{continue;};
   if url.host_str()==Some("my.gov.sa")&&url.path().contains("/agencies/"){
    let title=clean_text(&cap[2]);if title.is_empty(){continue;}
    c.execute("INSERT INTO government_directory_entities(directory_url,title,finding,seen_at) VALUES(?1,?2,'Official directory row; website and classification not yet verified',?3) ON CONFLICT(directory_url) DO UPDATE SET title=excluded.title,seen_at=excluded.seen_at",params![url.as_str(),title,now])?;
    c.execute("INSERT OR IGNORE INTO government_directory_seen(directory_url,generation) VALUES(?1,?2)",params![directory_entity_key(&url),generation])?;
   }
  }
  // Entity detail pages evidence an official external host. Do not infer an
  // organisation from third-party links, service links or a search snippet.
  if base.path().contains("/agencies/") {
   let title=Regex::new(r"(?is)<h1\b[^>]*>(.*?)</h1>").unwrap().captures(html).map(|v|clean_text(&v[1])).unwrap_or_default();
   if title.is_empty(){return Ok(());}
   for cap in anchors.captures_iter(html){
    let Ok(url)=base.join(&cap[1].replace("&amp;","&")) else{continue;};
    let Some(host)=url.host_str() else{continue;};let text=clean_text(&cap[2]).to_lowercase();
    if valid_route(url.as_str()).is_err()||!(host.ends_with(".gov.sa")||host.ends_with(".edu.sa"))||host=="my.gov.sa"||!(text.contains("website")||text.contains("الموقع")||text.contains(host)){continue;}
    // Shared ministry portals can represent many regional bodies. A host is
    // evidence of an official website, not an organisation's identity.
    let old=directory_publisher_id(c,&base,&title)?;
    let id=old.unwrap_or_else(||format!("body-{}",short_hash(&directory_entity_key(&base))));
    let arabic=title.chars().any(|x|('\u{0600}'..='\u{06ff}').contains(&x));
    let p=publisher(id.clone(),if arabic{"English name unresolved".into()}else{title.clone()},if arabic{title.clone()}else{"الاسم العربي غير متحقق".into()},classify_entity(&title).into(),vec![host.into()],vec![],vec![SourceRoute{kind:"page".into(),url:url.to_string(),note:None}],target.into());
    if c.query_row("SELECT 1 FROM government_publishers WHERE id=?1",[&id],|_|Ok(())).optional()?.is_none(){
     register_publisher(c,&p)?;
     record_finding(c,&id,"directory_metadata","Bilingual metadata and parent organisation need verification; entity classification inferred from its official name",target,&now)?;
    }else{
     let (en,ar,kind,topics,parent)=c.query_row("SELECT name_en,name_ar,kind,topics_json,parent_id FROM government_publishers WHERE id=?1",[&id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,Option<String>>(4)?)))?;
     let mut updated=p.clone();updated.name_en=if arabic{en}else{title.clone()};updated.name_ar=if arabic{title.clone()}else{ar};updated.kind=kind;updated.topics=serde_json::from_str(&topics).unwrap_or_default();updated.parent_id=parent;
     register_publisher(c,&updated)?;
     if updated.name_en!="English name unresolved"&&updated.name_ar!="الاسم العربي غير متحقق" {
      c.execute("UPDATE government_publisher_findings SET message='Parent organisation needs verification; entity classification inferred from its official name',evidence_url=?2,recorded_at=?3 WHERE publisher_id=?1 AND code='directory_metadata'",params![id,target,now])?;
     }
    }
    c.execute("INSERT INTO government_directory_entities(directory_url,title,publisher_id,finding,seen_at) VALUES(?1,?2,?3,'Official directory website verified; publication routes unexamined',?4) ON CONFLICT(directory_url) DO UPDATE SET publisher_id=excluded.publisher_id,finding=excluded.finding,seen_at=excluded.seen_at",params![target,title,id,now])?;
   }
  }
  Ok(())
 }).map_err(db_error)
}
fn directory_publisher_id(c: &rusqlite::Connection, target: &url::Url, title: &str) -> rusqlite::Result<Option<String>> {
    let key=directory_entity_key(target);
    let mut recorded=c.prepare("SELECT directory_url,publisher_id FROM government_directory_entities WHERE publisher_id IS NOT NULL")?;
    for row in recorded.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))? {
        let (url,id)=row?;
        if url::Url::parse(&url).ok().is_some_and(|u|directory_entity_key(&u)==key) {return Ok(Some(id));}
    }
    let normalize=|value:&str|value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let title=normalize(title);
    let alias=super::register::publisher_id(&title);
    let mut candidates=c.prepare("SELECT id,name_en,name_ar FROM government_publishers WHERE kind<>'directory'")?;
    let mut matches=Vec::new();
    for row in candidates.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?)))? {
        let (id,en,ar)=row?;
        if !(normalize(&en)==title||normalize(&ar)==title||alias==Some(id.as_str())) {continue;}
        matches.push(id);
    }
    Ok(if matches.len()==1 {matches.pop()}else{None})
}
fn directory_expected_total(target:&url::Url,html:&str) -> Option<i64> {
    // Only an unfiltered listing establishes the national denominator. Entity
    // detail and category/search totals must never stand in for all agencies.
    if !target.path().trim_end_matches('/').ends_with("/agencies")||target.query_pairs().any(|(key,_)|!matches!(key.to_lowercase().as_str(),"page"|"pagenumber"|"offset"|"start"|"pagesize"|"delta"|"lang"|"locale")) {return None;}
    let text=clean_text(html).chars().map(|ch|match ch {'٠'..='٩'=>char::from_u32('0' as u32+ch as u32-'٠' as u32).unwrap(),'۰'..='۹'=>char::from_u32('0' as u32+ch as u32-'۰' as u32).unwrap(),'٬'=>',',other=>other}).collect::<String>();
    let pattern=Regex::new(r"(?i)(?:of\s+([0-9][0-9,]*)\s+(?:results|entities))|(?:من\s+([0-9][0-9,]*)\s+نت(?:يجة|ائج))").unwrap();
    let counts=pattern.captures_iter(&text).filter_map(|m|m.get(1).or_else(||m.get(2)).and_then(|s|s.as_str().replace(',',"").parse::<i64>().ok())).collect::<BTreeSet<_>>();
    if counts.len()==1 {counts.into_iter().next().filter(|n|*n>0&&*n<100_000)}else{None}
}
fn coverage_host_id(c: &rusqlite::Connection, host: &str) -> rusqlite::Result<Option<String>> {
    let mut stmt =
        c.prepare("SELECT id,hosts_json FROM government_publishers WHERE kind<>'directory'")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, encoded) = row?;
        if serde_json::from_str::<Vec<String>>(&encoded)
            .unwrap_or_default()
            .iter()
            .any(|h| h.trim_start_matches("www.") == host.trim_start_matches("www."))
        {
            return Ok(Some(id));
        }
    }
    Ok(None)
}
fn classify_entity(name: &str) -> &'static str {
    let name = name.to_lowercase();
    for (terms, kind) in [
        (&["ministry", "وزارة"][..], "ministry"),
        (&["university", "جامعة"][..], "university"),
        (&["municipality", "أمانة", "بلدية"][..], "municipality"),
        (&["emirate", "إمارة"][..], "regional"),
        (&["authority", "هيئة"][..], "authority"),
        (&["fund", "bank", "صندوق", "بنك"][..], "fund"),
        (&["program", "برنامج"][..], "programme"),
    ] {
        if terms.iter().any(|t| name.contains(t)) {
            return kind;
        }
    }
    "public_body"
}
fn directory_entity_key(url: &url::Url) -> String {
    // Arabic/English aliases and tracking queries identify the same entity.
    let path = url.path().trim_end_matches('/');
    let suffix = path
        .split_once("/agencies/")
        .map(|(_, tail)| tail)
        .unwrap_or(path);
    format!("https://my.gov.sa/agencies/{suffix}")
}
fn record_listing_order(c: &rusqlite::Connection,id:&str,target:&str,generation:i64,period:Option<&str>) -> rusqlite::Result<()> {
    let years=Regex::new(r"\b(?:19|20)\d{2}\b").unwrap();
    let current_year=Utc::now().format("%Y").to_string().parse::<i64>().unwrap_or(2026);
    let year=years.find_iter(&format!("{} {target}",period.unwrap_or_default())).filter_map(|m|m.as_str().parse::<i64>().ok()).filter(|y|*y<=current_year+1).max().unwrap_or(0);
    let url=url::Url::parse(target).ok();
    let query_page=url.as_ref().and_then(|u|u.query_pairs().find_map(|(key,value)|matches!(key.to_lowercase().as_str(),"page"|"pagenumber"|"offset"|"start").then(||value.parse::<i64>().ok()).flatten()));
    let path_page=url.as_ref().and_then(|u|Regex::new(r"(?i)/page/(\d+)(?:/|$)").unwrap().captures(u.path()).and_then(|c|c[1].parse::<i64>().ok()));
    let page=query_page.or(path_page).filter(|p|*p>=0).unwrap_or(0);
    c.execute("INSERT INTO government_discovery_order(publisher_id,url,generation,release_year,page_number) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(publisher_id,url,generation) DO UPDATE SET release_year=MAX(release_year,excluded.release_year),page_number=excluded.page_number",params![id,target,generation,year,page])?;
    Ok(())
}
fn queue_listing(c:&rusqlite::Connection,id:&str,kind:&str,target:&str,generation:i64,initial:bool,period:Option<&str>) -> rusqlite::Result<()> {
    c.execute("INSERT OR IGNORE INTO government_discovery_queue(publisher_id,url,generation,priority) VALUES(?1,?2,?3,?4)",params![id,target,generation,listing_priority(kind,target,initial)])?;
    record_listing_order(c,id,target,generation,period)
}
// Initial national routes go first, then every publisher gets a turn. Archive
// routes are lower priority *within* a publisher, not an unlimited global queue.
fn listing_priority(kind: &str, target: &str, initial: bool) -> i64 {
    let national = matches!(kind, "ministry" | "authority" | "regulator" | "directory");
    if initial {
        return if national { 0 } else { 1 };
    }
    let target = target.to_lowercase();
    if target.contains("archive")
        || target.contains("أرشيف")
        || Regex::new(r"(?:page|pagenumber|offset|start)=[1-9]\d*")
            .unwrap()
            .is_match(&target)
    {
        4
    } else if national {
        2
    } else {
        3
    }
}

fn interrupted(db: &Database, id: &str, generation: i64) -> Result<Option<String>, String> {
    if crate::opendata::offline(db)? {
        return Ok(Some("Offline mode; route retained for resumption".into()));
    }
    db.with_connection(|c| {
        c.query_row(
            "SELECT paused,generation FROM government_publishers WHERE id=?1",
            [id],
            |r| {
                let paused: bool = r.get(0)?;
                let current: i64 = r.get(1)?;
                Ok(if current != generation {
                    Some("Superseded discovery pass; no current content retired".into())
                } else if paused {
                    Some("Publisher paused; route retained for resumption".into())
                } else {
                    None
                })
            },
        )
    })
    .map_err(db_error)
}

enum AttemptResult {
    Finished(Result<(), String>),
    Deferred(String),
}

async fn bounded_attempt<F: Future<Output = Result<(), String>>>(
    db: &Database,
    id: &str,
    generation: i64,
    deadline: tokio::time::Instant,
    cancel: CancellationToken,
    work: F,
) -> AttemptResult {
    tokio::pin!(work);
    let mut monitor = tokio::time::interval(Duration::from_millis(100));
    monitor.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(deadline) => {
                cancel.cancel();
                return AttemptResult::Deferred("Session deadline reached; route retained for resumption".into());
            }
            _ = monitor.tick() => match interrupted(db, id, generation) {
                Ok(Some(reason)) => { cancel.cancel(); return AttemptResult::Deferred(reason); }
                Err(error) => { cancel.cancel(); return AttemptResult::Finished(Err(error)); }
                Ok(None) => {}
            },
            result = &mut work => return AttemptResult::Finished(result),
        }
    }
}

fn finish_attempt(
    db: &Database,
    id: &str,
    url: &str,
    generation: i64,
    attempt: i64,
    result: AttemptResult,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    // A refresh may have superseded a response while it was in flight. Its
    // attempt remains auditable but cannot complete or retire the new pass.
    let result = match interrupted(db, id, generation)? {
        Some(reason) => AttemptResult::Deferred(reason),
        None => result,
    };
    let (outcome, error, deferred) = match result {
        AttemptResult::Finished(Ok(())) => ("done", None, false),
        AttemptResult::Finished(Err(error)) => ("failed", Some(error), false),
        AttemptResult::Deferred(reason) => ("deferred", Some(reason), true),
    };
    db.with_connection(|c| {
        c.execute("UPDATE government_discovery_attempts SET outcome=?2,finished_at=?3,message=?4 WHERE id=?1",
            params![attempt, outcome, now, error])?;
        c.execute("UPDATE government_discovery_queue SET state=?4,checked_at=?5,message=?6 WHERE publisher_id=?1 AND url=?2 AND generation=?3",
            params![id,url,generation,if deferred {"pending"} else {outcome},now,error])?;
        let current: i64 = c.query_row("SELECT generation FROM government_publishers WHERE id=?1", [id], |r| r.get(0))?;
        if current != generation { return Ok(()); }
        let (remaining, failures): (i64,i64) = c.query_row(
            "SELECT COALESCE(SUM(state IN ('pending','running')),0),COALESCE(SUM(state='failed'),0) FROM government_discovery_queue WHERE publisher_id=?1 AND generation=?2",
            params![id,generation], |r| Ok((r.get(0)?,r.get(1)?)))?;
        let resources: i64 = c.query_row(
            "SELECT (SELECT COUNT(*) FROM dataset_catalogue WHERE publisher_id=?1 AND removed_at IS NULL)+(SELECT COUNT(*) FROM government_publications WHERE publisher_id=?1 AND removed_at IS NULL)",
            [id], |r| r.get(0))?;
        let state = if remaining>0 {"partial"} else if failures>0 {
            if resources>0 {"partial"} else {"blocked"}
        } else if resources==0 {"no_resources"} else {"explored"};
        c.execute("UPDATE government_publishers SET state=?2,message=CASE WHEN ?3 IS NOT NULL THEN ?3 WHEN ?7=0 THEN NULL ELSE message END,last_success_at=CASE WHEN ?8=1 THEN ?4 ELSE last_success_at END,next_refresh_at=CASE WHEN ?5=0 THEN ?6 ELSE next_refresh_at END WHERE id=?1 AND generation=?9",
            params![id,state,error,now,remaining,(Utc::now()+chrono::Duration::days(7)).to_rfc3339(),failures,i64::from(outcome=="done"),generation])?;
        if !deferred && remaining==0 && failures==0 {
            c.execute("UPDATE government_publications SET removed_at=?3 WHERE publisher_id=?1 AND generation<?2 AND removed_at IS NULL AND id NOT LIKE 'register:%'",params![id,generation,now])?;
            c.execute("UPDATE dataset_catalogue SET removed_at=?3 WHERE dataset_id IN (SELECT dataset_id FROM government_dataset_seen WHERE publisher_id=?1 AND generation<?2) AND removed_at IS NULL",params![id,generation,now])?;
            if id=="government-directory" {
                let entities: i64 = c.query_row("SELECT COUNT(*) FROM government_directory_seen WHERE generation=?1", [generation], |r| r.get(0))?;
                let snapshot=format!("national-live-generation-{generation}");
                let updated=c.execute("UPDATE government_inventory_snapshots SET captured_entities=?1,captured_at=?2,complete=CASE WHEN expected_entities=?1 THEN 1 ELSE 0 END,evidence=CASE WHEN expected_entities=?1 THEN 'Completed official directory discovery; unresolved entity routes remain recorded individually' ELSE 'Completed listing pass did not match the live official entity total; snapshot remains incomplete' END WHERE id=?3",params![entities,now,snapshot])?;
                if updated==0 {
                    c.execute("INSERT INTO government_inventory_snapshots(id,source_url,captured_at,expected_entities,captured_entities,complete,evidence) SELECT ?1,source_url,?2,expected_entities,?3,0,'This pass did not expose a verifiable national entity total; previous snapshots and publishers retained' FROM government_inventory_snapshots WHERE source_url='https://my.gov.sa/en/agencies' ORDER BY captured_at DESC LIMIT 1",params![snapshot,now,entities])?;
                }
            }
        }
        Ok(())
    }).map_err(db_error)
}

pub async fn run_session(
    database: &Database,
    http: &HttpClient,
    only: Option<&str>,
    max_pages: usize,
) -> Result<usize, String> {
    run_session_with(
        database,
        only,
        max_pages,
        Duration::from_secs(600),
        |p, url, generation, cancel| async move {
            discover_one(database, http, &p, url, generation, cancel).await
        },
    )
    .await
}

async fn run_session_with<F, Fut>(
    database: &Database,
    only: Option<&str>,
    max_pages: usize,
    budget: Duration,
    discover: F,
) -> Result<usize, String>
where
    F: Fn(GovernmentPublisher, String, i64, CancellationToken) -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    if crate::opendata::offline(database)? || max_pages == 0 {
        return Ok(0);
    }
    let due=database.with_connection(|c|{let mut s=c.prepare("SELECT id FROM government_publishers WHERE paused=0 AND next_refresh_at<=?1 AND (?2 IS NULL OR id=?2)")?;s.query_map(params![Utc::now().to_rfc3339(),only],|r|r.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()}).map_err(db_error)?;
    for id in due {
        control(database, Some(&id), "refresh")?;
    }
    let deadline = tokio::time::Instant::now() + budget.min(Duration::from_secs(600));
    let max_pages = max_pages.min(500);
    let mut count = 0;
    while count < max_pages
        && tokio::time::Instant::now() < deadline
        && !crate::opendata::offline(database)?
    {
        let inventory = coverage(database)?;
        // Rank within each publisher BEFORE limiting. A single large archive
        // cannot occupy the candidate window and hide every other publisher.
        let candidates=database.with_connection(|c|{
            let mut s=c.prepare("WITH ranked AS (
              SELECT q.publisher_id,q.url,q.generation,q.priority,p.last_attempt_at,
                ROW_NUMBER() OVER (PARTITION BY q.publisher_id ORDER BY q.priority,COALESCE(o.release_year,0) DESC,COALESCE(o.page_number,0),q.url) AS position
              FROM government_discovery_queue q JOIN government_publishers p ON p.id=q.publisher_id
              LEFT JOIN government_discovery_order o ON o.publisher_id=q.publisher_id AND o.url=q.url AND o.generation=q.generation
              WHERE q.state='pending' AND q.generation=p.generation AND p.paused=0 AND (?1 IS NULL OR p.id=?1)
            ) SELECT publisher_id,url,generation FROM ranked WHERE position=1
              ORDER BY COALESCE(last_attempt_at,''),priority,publisher_id LIMIT 500")?;
            s.query_map([only],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?)))?.collect::<Result<Vec<_>,_>>()
        }).map_err(db_error)?;
        let mut selected = Vec::new();
        let mut hosts = BTreeSet::new();
        for (id, url, generation) in candidates {
            let host = url::Url::parse(&url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_default();
            if !hosts.insert(host) {
                continue;
            }
            if let Some(p) = inventory.publishers.iter().find(|p| p.id == id) {
                let attempt=database.with_connection(|c|{
                    let now=Utc::now().to_rfc3339();
                    let changed=c.execute("UPDATE government_discovery_queue SET state='running',attempts=attempts+1 WHERE publisher_id=?1 AND url=?2 AND generation=?3 AND state='pending' AND EXISTS(SELECT 1 FROM government_publishers p WHERE p.id=?1 AND p.generation=?3 AND p.paused=0)",params![id,url,generation])?;
                    if changed==0 { return Ok(None); }
                    c.execute("UPDATE government_publishers SET last_attempt_at=?2,state='partial' WHERE id=?1 AND generation=?3",params![id,now,generation])?;
                    c.execute("INSERT INTO government_discovery_attempts(publisher_id,url,generation,started_at) VALUES(?1,?2,?3,?4)",params![id,url,generation,now])?;
                    Ok(Some(c.last_insert_rowid()))
                }).map_err(db_error)?;
                if let Some(attempt) = attempt {
                    selected.push((p.clone(), url, generation, attempt));
                }
            }
            if selected.len() >= 4.min(max_pages - count) {
                break;
            }
        }
        if selected.is_empty() {
            break;
        }
        let mut tasks = stream::iter(selected.into_iter().map(|(p, url, generation, attempt)| {
            let cancel = CancellationToken::new();
            let work = discover(p.clone(), url.clone(), generation, cancel.clone());
            async move {
                let result =
                    bounded_attempt(database, &p.id, generation, deadline, cancel, work).await;
                (p.id, url, generation, attempt, result)
            }
        }))
        .buffer_unordered(4);
        while let Some((id, url, generation, attempt, result)) = tasks.next().await {
            count += 1;
            finish_attempt(database, &id, &url, generation, attempt, result)?;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn job_status_filters_publisher_before_pagination_and_includes_attempt_history() {
        let db = Database::open_reference_in_memory().unwrap();
        seed(&db).unwrap();
        db.with_connection(|c|{
            for (id,url) in [("moh","https://www.moh.gov.sa/"),("moe","https://www.moe.gov.sa/")] {
                for generation in [1,2] { c.execute("INSERT INTO government_discovery_attempts(publisher_id,url,generation,started_at,finished_at,outcome,message) VALUES(?1,?2,?3,'2026-10-06','2026-10-06','deferred','Retained checkpoint')",params![id,url,generation])?; }
            }
            Ok(())
        }).unwrap();
        let first = jobs(&db, "moh", 0, 1).unwrap();
        let second = jobs(&db, "moh", 1, 1).unwrap();
        assert_eq!(first.total, 2);
        assert_eq!(first.attempts.len(), 1);
        assert_eq!(first.attempts[0].generation, 2);
        assert_eq!(second.attempts[0].generation, 1);
        assert!(first.attempts[0].url.contains("moh.gov.sa"));
        assert!(jobs(&db, "unknown", 0, 1).is_err());
        assert!(control(&db, Some("unknown"), "resume").is_err());
    }
    #[test]
    fn official_university_snapshot_is_accounted_for_and_partial_refresh_never_removes_publishers()
    {
        let db = Database::open_reference_in_memory().unwrap();
        seed(&db).unwrap();
        let before = coverage(&db).unwrap();
        assert_eq!(
            before
                .publishers
                .iter()
                .filter(|p| p.kind == "university")
                .count(),
            29
        );
        assert!(!before.directory_complete);
        let http_only = before
            .publishers
            .iter()
            .find(|p| p.id == "moe-university-11")
            .unwrap();
        assert!(http_only.routes.is_empty());
        assert!(http_only.findings.iter().any(|finding|finding.contains("unresolved")));
        // Recorded site shape from the publicly referenced MOE data source.
        record_university_listing(
            &db,
            "<site ID=\"1\" Title=\"جامعة أم القرى\" Website=\"https://uqu.edu.sa\"></site>"
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(
            coverage(&db).unwrap().publishers.len(),
            before.publishers.len()
        );
        assert!(record_university_listing(&db, b"<html>Browser challenge</html>").is_err());
        assert_eq!(
            coverage(&db).unwrap().publishers.len(),
            before.publishers.len()
        );
    }
    fn isolated(ids: &[&str]) -> Database {
        let db = Database::open_reference_in_memory().unwrap();
        // These tests inject a simulated discovery session instead of a network client.
        crate::opendata::set_offline(&db, false).unwrap();
        seed(&db).unwrap();
        control(&db, None, "pause").unwrap();
        for id in ids {
            control(&db, Some(id), "resume").unwrap();
        }
        db
    }
    #[tokio::test]
    async fn successful_and_failed_discovery_do_not_erase_unresolved_metadata() {
        let db = Database::open_reference_in_memory().unwrap();
        crate::opendata::set_offline(&db, false).unwrap();
        seed(&db).unwrap();
        let initial=coverage(&db).unwrap().publishers.into_iter().find(|p|p.kind=="university"&&!p.routes.is_empty()).unwrap();
        let id=initial.id;
        control(&db,None,"pause").unwrap();control(&db,Some(&id),"resume").unwrap();
        let findings=initial.findings;assert!(!findings.is_empty());
        run_session_with(&db,Some(&id),500,Duration::from_secs(1),|_,_,_,_|async {Ok(())}).await.unwrap();
        let successful=coverage(&db).unwrap().publishers.into_iter().find(|p|p.id==id).unwrap();
        assert_eq!(successful.findings,findings);assert!(successful.message.is_none());assert_eq!(successful.state,"no_resources");
        control(&db,Some(&id),"refresh").unwrap();
        run_session_with(&db,Some(&id),500,Duration::from_secs(1),|_,_,_,_|async {Err("HTTP 403; previous copy retained".into())}).await.unwrap();
        let failed=coverage(&db).unwrap().publishers.into_iter().find(|p|p.id==id).unwrap();
        assert_eq!(failed.findings,findings);assert!(failed.message.unwrap().contains("HTTP 403"));
        seed(&db).unwrap();
        assert_eq!(coverage(&db).unwrap().publishers.into_iter().find(|p|p.id==id).unwrap().findings,findings);
    }
    #[test]
    fn shared_ministry_hosts_do_not_merge_distinct_directory_bodies() {
        let db=Database::open_reference_in_memory().unwrap();seed(&db).unwrap();
        let before=coverage(&db).unwrap().publishers.len();
        for (suffix,name) in [("emirate-east","Eastern Region Emirate"),("emirate-west","Western Region Emirate")] {
            record_directory_listing(&db,&format!("https://my.gov.sa/en/agencies/{suffix}"),format!("<h1>{name}</h1><a href='https://www.moi.gov.sa/'>Official website</a>").as_bytes(),1).unwrap();
        }
        assert_eq!(coverage(&db).unwrap().publishers.len(),before+2);
        let eastern=coverage(&db).unwrap().publishers.into_iter().find(|p|p.name_en=="Eastern Region Emirate").unwrap();
        record_directory_listing(&db,"https://my.gov.sa/ar/agencies/emirate-east","<h1>إمارة المنطقة الشرقية</h1><a href='https://www.moi.gov.sa/'>الموقع الرسمي</a>".as_bytes(),1).unwrap();
        let updated=coverage(&db).unwrap();assert_eq!(updated.publishers.len(),before+2);
        let eastern_alias=updated.publishers.iter().find(|p|p.name_ar=="إمارة المنطقة الشرقية").unwrap();
        assert_eq!(eastern.id,eastern_alias.id);
        assert_eq!(updated.publishers.iter().find(|p|p.id=="moi").unwrap().name_en,"Ministry of Interior");
        record_directory_listing(&db,"https://my.gov.sa/en/agencies/ministry-of-interior",b"<h1>Ministry of Interior</h1><a href='https://www.moi.gov.sa/'>Official website</a>",1).unwrap();
        assert_eq!(coverage(&db).unwrap().publishers.len(),before+2);
    }
    #[test]
    fn directory_totals_are_live_multilingual_and_never_from_filtered_or_detail_pages() {
        let root=url::Url::parse("https://my.gov.sa/en/agencies?page=2").unwrap();
        assert_eq!(directory_expected_total(&root,"<p>Showing results 1–9 of 421 results</p>"),Some(421));
        assert_eq!(directory_expected_total(&root,"<p>عرض النتائج ١-٩ من ٤٢١ نتيجة</p>"),Some(421));
        assert!(directory_expected_total(&url::Url::parse("https://my.gov.sa/en/agencies?category=health").unwrap(),"of 12 results").is_none());
        assert!(directory_expected_total(&url::Url::parse("https://my.gov.sa/en/agencies/ministry-of-health").unwrap(),"of 421 results").is_none());
        assert!(directory_expected_total(&root,"of 421 results and of 12 results").is_none());
        let db=Database::open_reference_in_memory().unwrap();seed(&db).unwrap();
        record_directory_listing(&db,root.as_str(),b"<p>Showing results 1-9 of 421 results</p>",2).unwrap();
        let status=coverage(&db).unwrap();assert_eq!(status.expected_entities,421);assert!(!status.directory_complete);
        assert_eq!(db.with_connection(|c|c.query_row("SELECT expected_entities FROM government_inventory_snapshots WHERE id='national-2026-10-06'",[],|r|r.get::<_,i64>(0))).unwrap(),363);
    }
    #[tokio::test]
    async fn directory_completeness_requires_this_pass_total_and_retains_previous_snapshots() {
        let db=isolated(&["government-directory"]);
        let links="<a href='/en/agencies/a'>Agency A</a><a href='/en/agencies/b'>Agency B</a>";
        run_session_with(&db,Some("government-directory"),1,Duration::from_secs(1),|_,target,generation,_|{
            std::future::ready(record_directory_listing(&db,&target,format!("<p>Showing results 1-2 of 2 results</p>{links}").as_bytes(),generation))
        }).await.unwrap();
        assert!(coverage(&db).unwrap().directory_complete);
        control(&db,Some("government-directory"),"refresh").unwrap();
        run_session_with(&db,Some("government-directory"),1,Duration::from_secs(1),|_,target,generation,_|{
            std::future::ready(record_directory_listing(&db,&target,links.as_bytes(),generation))
        }).await.unwrap();
        assert!(!coverage(&db).unwrap().directory_complete);
        db.with_connection(|c|{
            assert_eq!(c.query_row("SELECT complete FROM government_inventory_snapshots WHERE id='national-live-generation-1'",[],|r|r.get::<_,i64>(0))?,1);
            assert_eq!(c.query_row("SELECT complete FROM government_inventory_snapshots WHERE id='national-live-generation-2'",[],|r|r.get::<_,i64>(0))?,0);
            assert_eq!(c.query_row("SELECT COUNT(*) FROM government_directory_entities",[],|r|r.get::<_,i64>(0))?,2);
            Ok(())
        }).unwrap();
    }
    #[test]
    fn concrete_file_routes_are_catalogued_without_fetching_or_claiming_local_content() {
        let db=Database::open_reference_in_memory().unwrap();seed(&db).unwrap();
        let mut p=coverage(&db).unwrap().publishers.into_iter().find(|p|p.id=="moh").unwrap();
        p.routes.extend([
            SourceRoute{kind:"file".into(),url:"https://cdn.moh.gov.sa/statistics/health-2025.csv".into(),note:None},
            SourceRoute{kind:"publication".into(),url:"https://www.moh.gov.sa/reports/annual-2025.pdf".into(),note:None}
        ]);
        db.with_connection(|c|register_publisher(c,&p)).unwrap();
        let dataset_id=format!("gov:moh:{}",short_hash(&p.routes[p.routes.len()-2].url));
        let record=super::super::catalogue::get(&db,&dataset_id).unwrap().unwrap();
        assert_eq!(record.level,CoverageLevel::L1);assert_eq!(record.resources[0].format,"csv");
        assert_eq!(db.with_connection(|c|c.query_row("SELECT COUNT(*) FROM dataset_tables WHERE dataset_id=?1",[&dataset_id],|r|r.get::<_,i64>(0))).unwrap(),0);
        let publication=super::super::publications::all(&db).unwrap().into_iter().find(|r|r.url.ends_with("annual-2025.pdf")).unwrap();
        assert!(!publication.local);assert!(publication.document_id.is_none());
        assert!(host_allowed(&db,"gov:moh","cdn.moh.gov.sa"));
        for generation in [1,2] {
            if generation==2 {control(&db,Some("moh"),"refresh").unwrap();}
            db.with_connection(|c|{
                let concrete:i64=c.query_row("SELECT COUNT(*) FROM government_discovery_queue WHERE publisher_id='moh' AND generation=?1 AND (url LIKE '%.csv' OR url LIKE '%.pdf')",[generation],|r|r.get(0))?;
                assert_eq!(concrete,0);
                assert_eq!(c.query_row("SELECT generation FROM government_dataset_seen WHERE dataset_id=?1",[&dataset_id],|r|r.get::<_,i64>(0))?,generation);
                assert!(c.query_row("SELECT last_attempt_at FROM catalogue_sources WHERE id='gov:moh'",[],|r|r.get::<_,Option<String>>(0))?.is_none());
                Ok(())
            }).unwrap();
        }
        // Existing mapped identities and metadata survive a route reseed.
        db.with_connection(|c|{c.execute("UPDATE dataset_catalogue SET title_en='Verified detailed title',level='L2' WHERE dataset_id=?1",[&dataset_id])?;register_publisher(c,&p)}).unwrap();
        let preserved=super::super::catalogue::get(&db,&dataset_id).unwrap().unwrap();
        assert_eq!(preserved.title_en.as_deref(),Some("Verified detailed title"));assert_eq!(preserved.level,CoverageLevel::L2);
    }
    #[tokio::test]
    async fn archive_discovery_uses_newest_releases_first_and_numeric_page_order() {
        let db=isolated(&["moh"]);
        db.with_connection(|c|{
            c.execute("UPDATE government_discovery_queue SET state='done' WHERE publisher_id='moh'",[])?;
            for (url,period) in [
                ("https://www.moh.gov.sa/archive/2020?page=1",None),
                ("https://www.moh.gov.sa/archive/2025?page=10",None),
                ("https://www.moh.gov.sa/archive/2025?page=2",None),
                ("https://www.moh.gov.sa/archive/recent",Some("2026")),
            ] {queue_listing(c,"moh","ministry",url,1,false,period)?;}
            Ok(())
        }).unwrap();
        let seen=std::sync::Mutex::new(Vec::new());
        run_session_with(&db,Some("moh"),4,Duration::from_secs(1),|_,url,_,_|{seen.lock().unwrap().push(url);async {Ok(())}}).await.unwrap();
        assert_eq!(*seen.lock().unwrap(),[
            "https://www.moh.gov.sa/archive/recent",
            "https://www.moh.gov.sa/archive/2025?page=2",
            "https://www.moh.gov.sa/archive/2025?page=10",
            "https://www.moh.gov.sa/archive/2020?page=1",
        ]);
    }
    #[tokio::test]
    async fn candidate_limit_is_per_publisher_and_large_archives_do_not_starve_others() {
        let db = isolated(&["moh", "moe", "mof", "sidf"]);
        db.with_connection(|c| {
            for n in 0..400 { c.execute("INSERT OR IGNORE INTO government_discovery_queue(publisher_id,url,generation,priority) VALUES('moh',?1,1,0)",[format!("https://www.moh.gov.sa/archive?page={n}")])?; }
            Ok(())
        }).unwrap();
        let seen = std::sync::Mutex::new(Vec::new());
        let result = run_session_with(&db, None, 8, Duration::from_secs(2), |p, _, _, _| {
            seen.lock().unwrap().push(p.id);
            async { Ok(()) }
        })
        .await
        .unwrap();
        assert_eq!(result, 8);
        assert_eq!(
            seen.lock().unwrap()[..4]
                .iter()
                .collect::<BTreeSet<_>>()
                .len(),
            4
        );
        // Once first contacted, publishers rotate regardless of archive size.
        assert!(seen.lock().unwrap()[4..].iter().any(|id| id != "moh"));
    }
    #[tokio::test]
    async fn session_deadline_leaves_pending_checkpoints_and_can_resume() {
        let db = isolated(&["moh"]);
        let started = tokio::time::Instant::now();
        assert_eq!(
            run_session_with(
                &db,
                Some("moh"),
                1,
                Duration::from_millis(20),
                |_, _, _, _| async {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    Ok(())
                }
            )
            .await
            .unwrap(),
            1
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        db.with_connection(|c|{
            assert_eq!(c.query_row("SELECT COUNT(*) FROM government_discovery_queue WHERE publisher_id='moh' AND state='running'",[],|r|r.get::<_,i64>(0))?,0);
            assert_eq!(c.query_row("SELECT outcome FROM government_discovery_attempts ORDER BY id DESC LIMIT 1",[],|r|r.get::<_,String>(0))?,"deferred");
            assert_eq!(c.query_row("SELECT COUNT(*) FROM government_discovery_queue WHERE publisher_id='moh' AND state='pending' AND attempts=1",[],|r|r.get::<_,i64>(0))?,1);
            Ok(())
        }).unwrap();
        assert_eq!(
            run_session_with(
                &db,
                Some("moh"),
                1,
                Duration::from_secs(1),
                |_, _, _, _| async { Ok(()) }
            )
            .await
            .unwrap(),
            1
        );
    }
    #[tokio::test]
    async fn offline_and_pause_interrupt_inflight_work_without_losing_queue() {
        for offline in [false, true] {
            let db = isolated(&["moh"]);
            let count = run_session_with(
                &db,
                Some("moh"),
                1,
                Duration::from_secs(2),
                |_, _, _, _| async {
                    if offline {
                        crate::opendata::set_offline(&db, true).unwrap();
                    } else {
                        control(&db, Some("moh"), "pause").unwrap();
                    }
                    std::future::pending::<Result<(), String>>().await
                },
            )
            .await
            .unwrap();
            assert_eq!(count, 1);
            db.with_connection(|c|{
                assert_eq!(c.query_row("SELECT outcome FROM government_discovery_attempts ORDER BY id DESC LIMIT 1",[],|r|r.get::<_,String>(0))?,"deferred");
                assert_eq!(c.query_row("SELECT COUNT(*) FROM government_discovery_queue WHERE state='running'",[],|r|r.get::<_,i64>(0))?,0);
                Ok(())
            }).unwrap();
        }
    }
    fn cached_publication(db: &Database) {
        db.with_connection(|c|c.execute("INSERT INTO government_publications(id,publisher_id,title,language,kind,url,listing_url,format,topics_json,first_seen_at,last_seen_at,generation) VALUES('cached','moh','Previous usable report','en','publication','https://www.moh.gov.sa/old.pdf','https://www.moh.gov.sa/','pdf','[]','2025-01-01','2025-01-01',1)",[]).map(|_|())).unwrap();
    }
    #[tokio::test]
    async fn partial_failures_and_superseded_passes_never_retire_previous_content() {
        let db = isolated(&["moh"]);
        cached_publication(&db);
        control(&db, Some("moh"), "refresh").unwrap();
        run_session_with(
            &db,
            Some("moh"),
            500,
            Duration::from_secs(2),
            |_, _, _, _| async { Err("Recorded browser challenge".into()) },
        )
        .await
        .unwrap();
        db.with_connection(|c| {
            assert!(
                c.query_row(
                    "SELECT removed_at FROM government_publications WHERE id='cached'",
                    [],
                    |r| r.get::<_, Option<String>>(0)
                )?
                .is_none()
            );
            Ok(())
        })
        .unwrap();
        control(&db, Some("moh"), "refresh").unwrap();
        run_session_with(
            &db,
            Some("moh"),
            1,
            Duration::from_secs(2),
            |_, _, _, _| async {
                control(&db, Some("moh"), "refresh").unwrap();
                Ok(())
            },
        )
        .await
        .unwrap();
        db.with_connection(|c| {
            let (state, success): (String, Option<String>) = c.query_row(
                "SELECT state,last_success_at FROM government_publishers WHERE id='moh'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            assert_eq!(state, "unexamined");
            assert!(success.is_none());
            assert!(
                c.query_row(
                    "SELECT removed_at FROM government_publications WHERE id='cached'",
                    [],
                    |r| r.get::<_, Option<String>>(0)
                )?
                .is_none()
            );
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn directory_completeness_does_not_count_old_or_bilingual_duplicate_rows() {
        let db = isolated(&["government-directory"]);
        for (target, body, generation) in [
            (
                "https://my.gov.sa/en/agencies",
                r#"<a href='/en/agencies/example'>Example body</a>"#,
                1,
            ),
            (
                "https://my.gov.sa/ar/agencies",
                r#"<a href='/ar/agencies/example?lang=ar'>جهة حكومية</a>"#,
                1,
            ),
            (
                "https://my.gov.sa/en/agencies",
                r#"<a href='/en/agencies/new'>New body</a>"#,
                2,
            ),
        ] {
            record_directory_listing(&db, target, body.as_bytes(), generation).unwrap();
        }
        db.with_connection(|c| {
            assert_eq!(
                c.query_row(
                    "SELECT COUNT(*) FROM government_directory_seen WHERE generation=1",
                    [],
                    |r| r.get::<_, i64>(0)
                )?,
                1
            );
            assert_eq!(
                c.query_row(
                    "SELECT COUNT(*) FROM government_directory_seen WHERE generation=2",
                    [],
                    |r| r.get::<_, i64>(0)
                )?,
                1
            );
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn robots_longest_rule_and_agent_groups() {
        assert!(!robots_allows(
            "User-agent: *\nDisallow: /private\nAllow: /private/public",
            "/private/a"
        ));
        assert!(robots_allows(
            "User-agent: *\nDisallow: /private\nAllow: /private/public",
            "/private/public/file"
        ));
        assert!(robots_allows("User-agent: other\nDisallow: /", "/data"));
    }
    #[test]
    fn discovery_keeps_files_and_archive_but_not_news_or_private_hosts() {
        let r=links("https://moh.gov.sa/data",br#"<a href='/files/a.xlsx'>Statistics</a><a href='/archive?page=2'>Older</a><a href='http://127.0.0.1/a.csv'>Leak</a><a href='/news'>News</a>"#).unwrap();
        assert_eq!(r.len(), 2);
        assert!(r[0].tabular);
    }
    #[test]
    fn download_handlers_use_published_filenames_mime_types_and_accessible_titles() {
        let response = r#"<a href='/Download.ashx?file=annual%202025.PDF&amp;id=7'>Annual report 2025</a>
          <a download='regional-2024.XLSX' href='https://files.moh.gov.sa/export?id=8' aria-label='Regional statistics 2024'></a>
          <a href=/attachment?id=9 type='text/csv; charset=utf-8'>Health indicators</a>
          <a href='/Download.ashx?filename=report.pdf&amp;id=7' type='application/pdf'>Application form</a>
          <a data-href='https://evil.example/data.csv'>Not a link</a>
          <a href='/news?utm_source=data.xlsx'>News</a>
          <a href='http://127.0.0.1/download?filename=data.csv'>Private</a>
          <a href='https://files.moh.gov.sa/export?id=8#duplicate' download='regional-2024.xlsx'>Duplicate</a>"#;
        let found = links("https://www.moh.gov.sa/open-data", response.as_bytes()).unwrap();
        assert_eq!(found.len(), 3);
        assert!(found[0].publication && found[0].format == "pdf");
        assert_eq!(found[0].period.as_deref(), Some("2025"));
        assert!(found[0].url.contains("&id=7"));
        assert!(found[1].tabular && found[1].format == "xlsx");
        assert_eq!(found[1].title, "Regional statistics 2024");
        assert!(found[2].tabular && found[2].format == "csv");
    }

    #[test]
    fn query_filename_resources_stay_on_demand_in_routes_and_sitemaps() {
        let db = Database::open_reference_in_memory().unwrap(); seed(&db).unwrap();
        let mut p = coverage(&db).unwrap().publishers.into_iter().find(|p| p.id == "moh").unwrap();
        let route = "https://www.moh.gov.sa/Download.ashx?filename=health%202025.xlsx";
        p.routes.push(SourceRoute {kind:"page".into(),url:route.into(),note:Some("Recorded official file link".into())});
        db.with_connection(|c|register_publisher(c,&p)).unwrap();
        db.with_connection(|c| {
            assert_eq!(c.query_row("SELECT COUNT(*) FROM government_discovery_queue WHERE publisher_id='moh' AND url=?1",[route],|r|r.get::<_,i64>(0))?, 0);
            assert_eq!(c.query_row("SELECT COUNT(*) FROM dataset_tables WHERE dataset_id=?1",[format!("gov:moh:{}",short_hash(route))],|r|r.get::<_,i64>(0))?, 0);
            let resources: String=c.query_row("SELECT resources_json FROM dataset_catalogue WHERE dataset_id=?1",[format!("gov:moh:{}",short_hash(route))],|r|r.get(0))?;
            assert!(resources.contains("xlsx")); Ok(())
        }).unwrap();
        let response = br#"<urlset><url><loc>https://www.moh.gov.sa/Download.ashx?filename=annual.pdf&amp;id=7</loc></url><url><loc>https://www.moh.gov.sa/Download.ashx?filename=sitemap-archive.xml</loc></url></urlset>"#;
        let found = links("https://www.moh.gov.sa/sitemap.xml", response).unwrap();
        assert_eq!(found.len(), 2);
        assert!(found[0].publication && found[0].format == "pdf");
        assert!(!found[1].tabular && !found[1].publication);
    }
    #[test]
    fn quoted_label_text_and_data_attributes_are_not_download_evidence() {
        let body=br#"<a title="Older > archive href='/private.pdf' type='application/pdf'" HREF='/archive' type='text/html'>Older data</a><a href='/statistics' data-download='private.xlsx' data-type='text/csv'>Statistics</a>"#;
        let found=links("https://www.moh.gov.sa/open-data",body).unwrap();
        assert_eq!(found.len(),2);
        assert!(found.iter().all(|link|!link.tabular&&!link.publication&&link.format=="html"));
        assert!(found[0].url.ends_with("/archive"));
    }
    #[test]
    fn sitemaps_keep_concrete_resource_types_and_registers_are_readable_content_routes() {
        let found=links("https://www.moh.gov.sa/open-data",br#"<a href='/sitemap.xml'>Sitemap</a><a href='/forms/request.pdf'>Application form</a><a href='/licensed/companies.aspx'>Licensed entities</a>"#).unwrap();
        assert_eq!(found.len(),2);
        assert!(found.iter().any(|r|r.url.ends_with("sitemap.xml")&&!r.tabular&&!r.publication));
        assert!(found.iter().any(|r|r.url.ends_with("companies.aspx")&&r.publication&&r.format=="html"));
        let found=links("https://www.moh.gov.sa/sitemap.xml",br#"<urlset><url><loc>https://www.moh.gov.sa/sitemap-archive.xml</loc></url><url><loc>https://www.moh.gov.sa/files/2025-report.pdf</loc></url><url><loc>https://cdn.moh.gov.sa/data.xlsx</loc></url></urlset>"#).unwrap();
        assert_eq!(found.len(),3);
        assert!(found.iter().any(|r|r.url.ends_with("report.pdf")&&r.publication&&r.format=="pdf"));
        assert!(found.iter().any(|r|r.url.ends_with("data.xlsx")&&r.tabular&&r.format=="xlsx"));
        assert!(found.iter().any(|r|r.url.ends_with("archive.xml")&&!r.tabular));
    }

    #[test]
    fn incremental_publisher_updates_preserve_existing_hosts_and_routes() {
        let db=Database::open_reference_in_memory().unwrap();seed(&db).unwrap();
        let original=coverage(&db).unwrap().publishers.into_iter().find(|p|p.id=="moh").unwrap();
        let mut partial=original.clone();partial.routes.clear();partial.hosts=vec!["cdn.moh.gov.sa".into()];partial.topics=vec!["new verified topic".into()];
        db.with_connection(|c|register_publisher(c,&partial)).unwrap();
        let updated=coverage(&db).unwrap().publishers.into_iter().find(|p|p.id=="moh").unwrap();
        assert!(original.hosts.iter().all(|host|updated.hosts.contains(host)));
        assert!(original.routes.iter().all(|route|updated.routes.iter().any(|r|r.url==route.url)));
        assert!(updated.hosts.contains(&"cdn.moh.gov.sa".into()));
        assert!(updated.topics.contains(&"new verified topic".into()));
    }
    #[test]
    fn all_ministries_are_registered_without_claiming_full_directory() {
        let db = Database::open_reference_in_memory().unwrap();
        seed(&db).unwrap();
        let coverage = coverage(&db).unwrap();
        assert_eq!(
            coverage
                .publishers
                .iter()
                .filter(|p| p.kind == "ministry")
                .count(),
            24
        );
        assert!(!coverage.directory_complete);
        assert!(
            coverage
                .publishers
                .iter()
                .all(|p| p.last_attempt_at.is_none())
        );
        control(&db, Some("moh"), "pause").unwrap();
        assert!(
            self::coverage(&db)
                .unwrap()
                .publishers
                .iter()
                .find(|p| p.id == "moh")
                .unwrap()
                .paused
        );
    }
    #[test]
    fn multilingual_archive_cross_host_files_are_deduplicated_and_resumable() {
        let body = r#"<a href='/ar/archive?page=2'>الأرشيف</a><a href='https://cdn.moh.gov.sa/a.xlsx'>إحصاءات</a><a href='https://cdn.moh.gov.sa/a.xlsx#download'>Duplicate</a><a href='/en/reports/annual-2025'>Annual report</a>"#;
        let found = links("https://www.moh.gov.sa/en/open-data", body.as_bytes()).unwrap();
        assert_eq!(found.len(), 3);
        assert!(
            found
                .iter()
                .any(|link| link.url.contains("cdn.moh.gov.sa") && link.tabular)
        );
        assert!(
            found
                .iter()
                .any(|link| link.publication && link.format == "html")
        );
        let db = Database::open_reference_in_memory().unwrap();
        seed(&db).unwrap();
        db.with_connection(|c|{c.execute("UPDATE government_discovery_queue SET state='running',attempts=1 WHERE publisher_id='moh'",[])?;Ok(())}).unwrap();
        seed(&db).unwrap();
        let pending=db.with_connection(|c|c.query_row("SELECT COUNT(*) FROM government_discovery_queue WHERE publisher_id='moh' AND state='pending' AND attempts=1",[],|r|r.get::<_,i64>(0))).unwrap();
        assert!(pending > 0);
        let before = coverage(&db).unwrap().publishers.len();
        record_directory_listing(
            &db,
            "https://my.gov.sa/en/agencies/test-body",
            br#"<h1>Test University</h1><a href='https://test.edu.sa/'>Official website</a>"#,
            1,
        )
        .unwrap();
        assert_eq!(coverage(&db).unwrap().publishers.len(), before + 1);
        seed(&db).unwrap();
        assert_eq!(coverage(&db).unwrap().publishers.len(), before + 1);
    }
}

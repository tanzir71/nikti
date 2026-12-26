use crate::{index::database::Database, sources::http::HttpClient};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{
    io::{Cursor, Read},
    time::Duration,
};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Publication {
    pub id: String,
    pub publisher_id: String,
    pub publisher: String,
    pub title: String,
    pub language: String,
    pub kind: String,
    pub url: String,
    pub publisher_url: Option<String>,
    pub format: String,
    pub topics: Vec<String>,
    pub period: Option<String>,
    pub version_date: Option<String>,
    pub document_id: Option<String>,
    pub error: Option<String>,
    pub local: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicationPage {
    pub items: Vec<Publication>,
    pub total: usize,
    pub offset: usize,
    pub publishers: Vec<super::browser::CataloguePublisher>,
    pub topics: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicationPassage {
    pub page: u32,
    pub text: String,
    pub anchor: Option<String>,
    pub snapshot_sha256: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicationPreview {
    pub document_id: String,
    pub passages: Vec<PublicationPassage>,
    pub total: usize,
    pub offset: usize,
}
/// Explicit IDs survive editable drafts; titles never select a document.
pub fn selected_document(input: &str) -> Option<&str> {
    let (_, tail) = input.split_once("[document:")?;
    let (id, _) = tail.split_once(']')?;
    (!id.is_empty() && id.len() < 512 && !id.chars().any(char::is_control)).then_some(id)
}
pub fn page(
    db: &Database,
    query: &str,
    publisher: Option<&str>,
    topic: Option<&str>,
    local: bool,
    offset: usize,
    limit: usize,
) -> Result<PublicationPage, String> {
  let items=all(db)?.into_iter().filter(|p|p.kind!="register").collect::<Vec<_>>();
  let query=query.trim().to_lowercase();let terms=query.split_whitespace().collect::<Vec<_>>();
  let eligible=items.into_iter().filter(|p|!local||p.local).collect::<Vec<_>>();
  let publishers=eligible.iter().map(|p|(p.publisher_id.clone(),p.publisher.clone())).collect::<std::collections::BTreeMap<_,_>>().into_iter().map(|(id,label)|super::browser::CataloguePublisher{id,label}).collect();
  let topics=eligible.iter().flat_map(|p|p.topics.iter().map(|t|super::browser::normal_topic(t))).filter(|t|!t.is_empty()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
  let filtered=eligible.into_iter().filter(|p|publisher.is_none_or(|id|p.publisher_id==id)&&topic.is_none_or(|topic|p.topics.iter().any(|t|super::browser::normal_topic(t)==super::browser::normal_topic(topic)))&&terms.iter().all(|term|format!("{} {} {} {}",p.title,p.publisher,p.topics.join(" "),p.id).to_lowercase().contains(term))).collect::<Vec<_>>();
  let total=filtered.len();Ok(PublicationPage{items:filtered.into_iter().skip(offset).take(limit.clamp(1,100)).collect(),total,offset,publishers,topics})
}
pub(crate) fn all(db: &Database) -> Result<Vec<Publication>, String> {
    db.with_connection(|c|{
  let mut stmt=c.prepare("SELECT d.id,d.publisher_id,p.name_en,d.title,d.language,d.kind,d.url,d.format,d.topics_json,d.period,d.version_date,d.document_id,d.error,
   EXISTS(SELECT 1 FROM library_passages WHERE document_id=d.document_id AND trim(text)<>''),d.listing_url FROM government_publications d JOIN government_publishers p ON p.id=d.publisher_id WHERE d.removed_at IS NULL OR EXISTS(SELECT 1 FROM library_passages WHERE document_id=d.document_id AND trim(text)<>'')
   UNION ALL SELECT m.document_id,m.issuer,m.issuer,m.pack_id,m.language,'publication',COALESCE(m.canonical_url,m.url),
   CASE WHEN s.content_type LIKE '%pdf%' THEN 'pdf' WHEN s.content_type LIKE '%word%' OR m.doc_type LIKE '%docx_sections' THEN 'docx' ELSE 'html' END,'[]',m.period,m.version_date,m.document_id,NULL,
   EXISTS(SELECT 1 FROM library_passages p WHERE p.document_id=m.document_id AND trim(p.text)<>''),NULL
   FROM library_meta m JOIN opendata_snapshots s ON s.sha256=m.sha256
   WHERE NOT EXISTS(SELECT 1 FROM government_publications d WHERE d.document_id=m.document_id)
   AND NOT EXISTS(SELECT 1 FROM library_meta newer WHERE newer.pack_id=m.pack_id AND newer.rowid>m.rowid)
   ORDER BY 11 DESC,1")?;
  let items=stmt.query_map([],|r|Ok(Publication{id:r.get(0)?,publisher_id:r.get(1)?,publisher:r.get(2)?,title:r.get(3)?,language:r.get(4)?,kind:r.get(5)?,url:r.get(6)?,format:r.get(7)?,topics:serde_json::from_str(&r.get::<_,String>(8)?).unwrap_or_default(),period:r.get(9)?,version_date:r.get(10)?,document_id:r.get(11)?,error:r.get(12)?,local:r.get::<_,i64>(13)?!=0,publisher_url:r.get(14)?}))?.collect::<Result<Vec<_>,_>>()?;
  Ok(items)
 }).map_err(|e|e.to_string())
}
/// Metadata for the exact stored version, including its actual original format.
pub fn document(db: &Database, id: &str) -> Result<Publication, String> {
    db.with_connection(|c|c.query_row("SELECT m.issuer,COALESCE(d.title,m.pack_id),m.language,COALESCE(m.canonical_url,m.url),s.content_type,m.doc_type,m.period,m.version_date,d.listing_url,EXISTS(SELECT 1 FROM library_passages WHERE document_id=m.document_id AND trim(text)<>'') FROM library_meta m JOIN opendata_snapshots s ON s.sha256=m.sha256 LEFT JOIN government_publications d ON d.document_id=m.document_id WHERE m.document_id=?1",[id],|r|{
        let content_type:String=r.get(4)?;let doc_type:String=r.get(5)?;
        Ok(Publication{id:id.into(),publisher_id:r.get(0)?,publisher:r.get(0)?,title:r.get(1)?,language:r.get(2)?,kind:"publication".into(),url:r.get(3)?,publisher_url:r.get(8)?,format:if content_type.contains("pdf") {"pdf"} else if content_type.contains("word")||doc_type.ends_with("docx_sections") {"docx"} else {"html"}.into(),topics:vec![],period:r.get(6)?,version_date:r.get(7)?,document_id:Some(id.into()),error:None,local:r.get(9)?})
    })).map_err(|e|e.to_string())
}
fn document_kind(format: &str) -> &'static str {
    match format {
        "docx" => "government_publication_docx_sections",
        "html" => "government_publication_html_sections",
        _ => "government_report",
    }
}
fn persist_register(db: &Database, id: &str, format: &str, bytes: &[u8], hash: &str) -> Result<(), String> {
    let Some(registry_id)=id.strip_prefix("register:") else {return Ok(());};
    // PDF/DOCX register exports are readable documents, not HTML table rows.
    if format!="html" {return Ok(());}
    let registry=crate::opendata::packs::manifest::registers()?.registries.into_iter().find(|r|r.id==registry_id).ok_or("Unknown register selection")?;
    let entries=if registry.parser=="table" {crate::opendata::connectors::saudi::register_html::parse_table(bytes)?}else{crate::opendata::connectors::saudi::register_html::parse_list(bytes,registry.category.as_deref().unwrap_or("licensed entity"))?};
    crate::opendata::connectors::saudi::register_html::persist(db,registry_id,hash,&entries)?;
    Ok(())
}
/// Import the official-export copy into the selected publication, even offline.
/// Invalid imports leave its previous readable version selected.
pub fn import_file(db: &Database, id: &str, path: &std::path::Path) -> Result<String, String> {
    use sha2::Digest;
    let format = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_lowercase();
    if !matches!(format.as_str(), "pdf" | "docx" | "html" | "htm") {
        return Err("Import a searchable PDF, DOCX or HTML file".into());
    }
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 32 * 1024 * 1024 {
        return Err("Publication exceeds 32 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let format = if format == "htm" {
        "html"
    } else {
        format.as_str()
    };
    let pages = text(format, &bytes)?;
    let (publisher,language,url,period,version)=db.with_connection(|c|c.query_row("SELECT publisher_id,language,url,period,version_date FROM government_publications WHERE id=?1",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,Option<String>>(4)?)))).map_err(|e|e.to_string())?;
    let hash = hex::encode(sha2::Sha256::digest(&bytes));
    let content_type = match format {
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "text/html",
    };
    db.with_connection(|c|c.execute("INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,?2,?3,NULL,?4,?5,?6,?7,'user_import')",params![hash,format!("gov:{publisher}"),url,content_type,bytes.len() as i64,bytes,Utc::now().timestamp()]).map(|_|())).map_err(|e|e.to_string())?;
    persist_register(db,id,format,&bytes,&hash)?;
    let document = crate::library::ingest::persist(
        db,
        &crate::library::ingest::LibraryDocument {
            logical_id: id,
            doc_type: document_kind(format),
            issuer: &publisher,
            period: period.as_deref(),
            language: &language,
            url: &url,
            canonical_url: Some(&url),
            version_date: version.as_deref(),
        },
        &hash,
        &pages,
    )?;
    // Local import is not a network check and must not change Last checked.
    db.with_connection(|c| {
        c.execute(
            "UPDATE government_publications SET document_id=?2,error=NULL WHERE id=?1",
            params![id, document],
        )
        .map(|_| ())
    })
    .map_err(|e| e.to_string())?;
    Ok(document)
}
pub fn preview(
    db: &Database,
    id: &str,
    offset: usize,
    limit: usize,
) -> Result<PublicationPreview, String> {
    db.with_connection(|c|{
  let total:i64=c.query_row("SELECT COUNT(*) FROM library_passages WHERE document_id=?1",[id],|r|r.get(0))?;
  let mut stmt=c.prepare("SELECT page,text,anchor_label,snapshot_sha256 FROM library_passages WHERE document_id=?1 ORDER BY ordinal LIMIT ?2 OFFSET ?3")?;
  let passages=stmt.query_map(params![id,limit.clamp(1,50) as i64,offset as i64],|r|Ok(PublicationPassage{page:r.get::<_,i64>(0)? as u32,text:r.get(1)?,anchor:r.get(2)?,snapshot_sha256:r.get(3)?}))?.collect::<Result<Vec<_>,_>>()?;
  Ok(PublicationPreview{document_id:id.into(),passages,total:total as usize,offset})
 }).map_err(|e|e.to_string())
}
pub fn text(format: &str, bytes: &[u8]) -> Result<Vec<(u32, String)>, String> {
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Publication exceeds 32 MB".into());
    }
    match format {
        "pdf" => crate::library::ingest::pdf_text(bytes),
        "docx" => {
            let mut archive =
                zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
            let mut entry = archive
                .by_name("word/document.xml")
                .map_err(|e| e.to_string())?;
            if entry.size() > 32 * 1024 * 1024 {
                return Err("DOCX text exceeds the extraction limit".into());
            }
            let mut xml = String::new();
            entry.read_to_string(&mut xml).map_err(|e| e.to_string())?;
            let mut reader = quick_xml::Reader::from_str(&xml);
            let mut output = String::new();
            let mut in_text = false;
            loop {
                match reader.read_event() {
                    Ok(quick_xml::events::Event::Start(tag))
                        if tag.local_name().as_ref() == b"t" =>
                    {
                        in_text = true
                    }
                    Ok(quick_xml::events::Event::Text(t)) if in_text => {
                        output.push_str(&t.decode().map_err(|e| e.to_string())?);
                    }
                    Ok(quick_xml::events::Event::CData(t)) if in_text => {
                        output.push_str(&t.decode().map_err(|e| e.to_string())?)
                    }
                    Ok(quick_xml::events::Event::GeneralRef(t)) if in_text => {
                        let reference = format!("&{};", t.decode().map_err(|e| e.to_string())?);
                        output.push_str(
                            &quick_xml::escape::unescape(&reference).map_err(|e| e.to_string())?,
                        );
                    }
                    Ok(quick_xml::events::Event::End(tag)) => match tag.local_name().as_ref() {
                        b"t" => in_text = false,
                        b"p" => output.push_str("\n\n"),
                        b"tc" => output.push('\t'),
                        b"tr" => output.push('\n'),
                        _ => {}
                    },
                    Ok(quick_xml::events::Event::Empty(tag)) => match tag.local_name().as_ref() {
                        b"tab" => output.push('\t'),
                        b"br" | b"cr" => output.push('\n'),
                        _ => {}
                    },
                    Ok(quick_xml::events::Event::DocType(_)) => {
                        return Err("DOCX external/custom entities are not supported".into());
                    }
                    Ok(quick_xml::events::Event::Eof) => break,
                    Err(e) => return Err(e.to_string()),
                    _ => {}
                }
            }
            if output.trim().is_empty() {
                return Err("Publication contains no searchable text".into());
            }
            Ok(sections(&output))
        }
        "html" => {
            let html = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            // Prefer publication content over navigation and preserve block
            // boundaries for stable section citations (not invented pages).
            let content =
                regex::Regex::new(r"(?is)<(?:main|article)\b[^>]*>(.*?)</(?:main|article)>")
                    .unwrap();
            let html = content
                .captures(html)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str())
                .unwrap_or(html);
            let blocks = regex::Regex::new(r"(?is)</(?:p|h[1-6]|div|li|tr|section)\s*>").unwrap();
            let separated = blocks.replace_all(html, "\n\n");
            let text = separated
                .split("\n\n")
                .map(super::government::clean_text)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            if text.len() < 50 {
                return Err("Publication contains no readable text".into());
            }
            Ok(sections(&text))
        }
        _ => {
            Err("Unsupported publication format; get a searchable PDF or DOCX and import it".into())
        }
    }
}
// DOCX/HTML have no trustworthy physical page numbers. The library's ordinal
// is a bounded section number; PDF extraction retains real PDF page numbers.
fn sections(text: &str) -> Vec<(u32, String)> {
    let mut output = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + 12000).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end < text.len() {
            let candidate = &text[start..end];
            if let Some(boundary) = candidate
                .rfind(char::is_whitespace)
                .filter(|index| *index > candidate.len() / 2)
            {
                end = start + boundary + candidate[boundary..].chars().next().unwrap().len_utf8();
            }
        }
        output.push((output.len() as u32 + 1, text[start..end].into()));
        start = end;
    }
    output
}
fn published_date(bytes: &[u8]) -> Option<String> {
    let html = std::str::from_utf8(bytes).ok()?;
    let tags = regex::Regex::new(r"(?is)<meta\b[^>]*>").ok()?;
    let name=regex::Regex::new(r#"(?i)(?:name|property)\s*=\s*["'](?:article:published_time|datepublished|dcterms\.issued|publishdate)["']"#).ok()?;
    let content = regex::Regex::new(r#"(?i)content\s*=\s*["']([^"']+)["']"#).ok()?;
    for tag in tags
        .find_iter(html)
        .filter(|tag| name.is_match(tag.as_str()))
    {
        let Some(value) = content.captures(tag.as_str()).and_then(|cap| cap.get(1)) else {
            continue;
        };
        let Some(date) = value.as_str().get(..10) else {
            continue;
        };
        if chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok() {
            return Some(date.into());
        }
    }
    None // Acquisition time and unlabelled dates are not publication dates.
}
pub async fn fetch(
    db: &Database,
    http: &HttpClient,
    id: &str,
    force_refresh: bool,
) -> Result<String, String> {
    if crate::opendata::offline(db)? {
        return Err("Offline mode prevents new downloads".into());
    }
    let (publisher,title,language,url,format,old,period,version)=db.with_connection(|c|c.query_row("SELECT publisher_id,title,language,url,format,document_id,period,version_date FROM government_publications WHERE id=?1",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,Option<String>>(6)?,r.get::<_,Option<String>>(7)?)))).map_err(|e|e.to_string())?;
    if let Some(old) = old {
        if !force_refresh && preview(db, &old, 0, 1)?.total > 0 {
            return Ok(old);
        }
    }
    if let Some(registry_id)=id.strip_prefix("register:") {
        if crate::opendata::packs::manifest::registers()?.registries.iter().any(|r|r.id==registry_id&&r.import_only) {
            return Err("This register requires a browser download; import the official HTML export".into());
        }
    }
    let source = format!("gov:{publisher}");
    let now = Utc::now().to_rfc3339();
    let result=async{
  let raw=super::government::gather_public_with_refresh(db,http,&source,&url,&CancellationToken::new(),force_refresh).await?;
  let version=if format=="html" {published_date(&raw.bytes).or(version)}else{version};
  db.with_connection(|c|c.execute("INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,?2,?3,200,?4,?5,?6,?7,'network')",params![raw.content_hash,source,raw.url,raw.content_type,raw.bytes.len() as i64,raw.bytes,raw.fetched_at.timestamp()]).map(|_|())).map_err(|e|e.to_string())?;
  persist_register(db,id,&format,&raw.bytes,&raw.content_hash)?;
  let pages=match text(&format,&raw.bytes){Ok(pages)=>pages,Err(error)=>{
   let original=crate::library::ingest::persist(db,&crate::library::ingest::LibraryDocument{logical_id:id,doc_type:"unsearchable_publication",issuer:&publisher,period:period.as_deref(),language:&language,url:&url,canonical_url:Some(&url),version_date:version.as_deref()},&raw.content_hash,&[])?;
   db.with_connection(|c|c.execute("UPDATE government_publications SET document_id=COALESCE(document_id,?2) WHERE id=?1",params![id,original]).map(|_|())).map_err(|e|e.to_string())?;
   return Err(error);
  }};
  let document=crate::library::ingest::persist(db,&crate::library::ingest::LibraryDocument{logical_id:id,doc_type:document_kind(&format),issuer:&publisher,period:period.as_deref(),language:&language,url:&url,canonical_url:Some(&url),version_date:version.as_deref()},&raw.content_hash,&pages)?;
  db.with_connection(|c|c.execute("UPDATE government_publications SET document_id=?2,error=NULL,last_attempt_at=?3,version_date=COALESCE(?4,version_date) WHERE id=?1",params![id,document,now,version]).map(|_|())).map_err(|e|e.to_string())?;
  let plan=crate::sources::connector::FetchPlan{url:url::Url::parse(&url).map_err(|e|e.to_string())?,cache_key:url,headers:vec![],max_age:Duration::from_secs(86400),force_refresh:false,offline:false};http.save_validated_cache(&source,&plan,&raw).map_err(|e|e.to_string())?;
  let _=title;Ok::<String,String>(document)
 }.await;
    if let Err(error) = &result {
        db.with_connection(|c| {
            c.execute(
                "UPDATE government_publications SET error=?2,last_attempt_at=?3 WHERE id=?1",
                params![id, error, now],
            )
            .map(|_| ())
        })
        .map_err(|e| e.to_string())?;
    }
    result
}
pub fn original(db: &Database, id: &str, path: &std::path::Path) -> Result<(), String> {
    let bytes=db.with_connection(|c|c.query_row("SELECT s.payload FROM library_meta d JOIN opendata_snapshots s ON s.sha256=d.sha256 WHERE d.document_id=?1",[id],|r|r.get::<_,Vec<u8>>(0))).map_err(|e|e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn register_import_updates_preserved_registry_rows_and_exact_document_without_a_network_check() {
        let db=Database::open_reference_in_memory().unwrap();
        super::super::government::seed(&db).unwrap();crate::opendata::set_offline(&db,true).unwrap();
        let directory=tempfile::tempdir().unwrap();let path=directory.path().join("register.html");
        let bytes=b"<main><table><tr><th>Name</th><th>Licence</th><th>Recorded value</th></tr><tr><td>TEST FIXTURE Accounting Firm</td><td>ABC123</td><td>1.2300</td></tr></table></main>";
        std::fs::write(&path,bytes).unwrap();
        let id=import_file(&db,"register:cma_registered_accounting_firms",&path).unwrap();
        assert_eq!(import_file(&db,"register:cma_registered_accounting_firms",&path).unwrap(),id);
        let local=super::super::items::page(&db,&super::super::items::SourceBrowseOptions {content_type:Some(super::super::items::SourceContentType::Registers),local_only:true,..Default::default()}).unwrap();
        assert!(local.items.iter().any(|item|matches!(item,super::super::items::SourceItem::Register {asset,..} if asset.preview.iter().any(|cell|cell=="1.2300"))));
        assert!(preview(&db,&id,0,1).unwrap().passages[0].text.contains("1.2300"));
        db.with_connection(|c| {
            assert_eq!(c.query_row("SELECT COUNT(*) FROM registry_entries WHERE registry_id='cma_registered_accounting_firms'",[],|r|r.get::<_,i64>(0))?,1);
            assert_eq!(c.query_row("SELECT COUNT(*) FROM fetch_log",[],|r|r.get::<_,i64>(0))?,0);
            assert!(c.query_row("SELECT last_attempt_at FROM government_publications WHERE id='register:cma_registered_accounting_firms'",[],|r|r.get::<_,Option<String>>(0))?.is_none());
            Ok(())
        }).unwrap();
    }
    #[test]
    fn selected_publication_import_is_offline_exact_idempotent_and_preserves_old_copy_on_failure() {
        let db = Database::open_reference_in_memory().unwrap();
        super::super::government::seed(&db).unwrap();
        crate::opendata::set_offline(&db, true).unwrap();
        db.with_connection(|c|c.execute("INSERT INTO government_publications(id,publisher_id,title,language,kind,url,listing_url,format,topics_json,first_seen_at,last_seen_at,generation) VALUES('gov:moh:recorded','moh','Recorded health publication','ar','publication','https://www.moh.gov.sa/recorded.pdf','https://www.moh.gov.sa/','pdf','[\"health\"]','2025-01-01','2025-01-01',1)",[]).map(|_|())).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("recorded.html");
        let bytes=b"<main><p>TEST FIXTURE ONLY: exact value 1.2300; no actual statistical claims. Recorded publication content.</p></main>";
        std::fs::write(&path, bytes).unwrap();
        let id = import_file(&db, "gov:moh:recorded", &path).unwrap();
        assert_eq!(import_file(&db, "gov:moh:recorded", &path).unwrap(), id);
        assert_eq!(document(&db, &id).unwrap().format, "html");
        assert_eq!(
            document(&db, &id).unwrap().title,
            "Recorded health publication"
        );
        let preview = preview(&db, &id, 0, 1).unwrap();
        assert!(preview.passages[0].text.contains("1.2300"));
        assert!(
            preview.passages[0]
                .anchor
                .as_deref()
                .is_some_and(|a| a.starts_with("Section"))
        );
        assert_eq!(
            page(
                &db,
                "publication health",
                Some("moh"),
                Some(" HEALTH "),
                true,
                0,
                1
            )
            .unwrap()
            .total,
            1
        );
        let exported = directory.path().join("original.html");
        original(&db, &id, &exported).unwrap();
        assert_eq!(std::fs::read(exported).unwrap(), bytes);
        std::fs::write(&path, b"<main><img src='scan.png'></main>").unwrap();
        assert!(import_file(&db, "gov:moh:recorded", &path).is_err());
        db.with_connection(|c|{
            let (selected,attempt):(String,Option<String>)=c.query_row("SELECT document_id,last_attempt_at FROM government_publications WHERE id='gov:moh:recorded'",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
            assert_eq!(selected,id);
            assert!(attempt.is_none());
            assert_eq!(c.query_row("SELECT COUNT(*) FROM fetch_log",[],|r|r.get::<_,i64>(0))?,0);
            assert_eq!(c.query_row("SELECT COUNT(*) FROM library_meta WHERE document_id=?1",[&id],|r|r.get::<_,i64>(0))?,1);
            Ok(())
        }).unwrap();
    }
    #[test]
    fn docx_preserves_exact_runs_entities_and_has_bounded_sections() {
        use std::io::Write;
        let xml = format!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>100.</w:t></w:r><w:r><w:t>0000 &amp; &#x627; &lt; 2</w:t></w:r></w:p>{}</w:body></w:document>"#,
            "<w:p><w:r><w:t>بيانات منشورة للاختبار وليست قيما فعلية</w:t></w:r></w:p>".repeat(300)
        );
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        let pages = text("docx", &zip.finish().unwrap().into_inner()).unwrap();
        assert!(pages.len() > 1);
        assert!(pages.iter().all(|(_, part)| part.len() <= 12000));
        let combined = pages
            .iter()
            .map(|(_, part)| part.as_str())
            .collect::<String>();
        assert!(combined.starts_with("100.0000 & ا < 2\n\n"));
        assert_eq!(combined.matches("بيانات منشورة للاختبار").count(), 300);
    }
    #[test]
    fn publication_html_preserves_unicode_and_rejects_unsupported() {
        assert_eq!(
            published_date(
                br#"<meta content="2025-04-02T10:00:00Z" property="article:published_time">"#
            )
            .as_deref(),
            Some("2025-04-02")
        );
        assert!(published_date(b"<title>Annual statistics 2025</title>").is_none());
        assert!(text("doc", b"not supported").is_err());
        assert!(!text("html","<main>إحصاءات رسمية وتفاصيل منشورة عن المملكة ومعلومات للاختبار فقط لا تستخدم كبيانات فعلية</main>".as_bytes()).unwrap().is_empty());
    }
    #[test]
    fn publication_filters_before_limiting_and_only_readable_copies_are_local() {
        let db = Database::open_reference_in_memory().unwrap();
        super::super::government::seed(&db).unwrap();
        db.with_connection(|c|{
            for (id,publisher,title) in [("first","moh","Health report"),("second","moe","Education report")] {c.execute("INSERT INTO government_publications(id,publisher_id,title,language,kind,url,listing_url,format,topics_json,first_seen_at,last_seen_at,generation) VALUES(?1,?2,?3,'en','publication','https://www.moh.gov.sa/test.pdf','https://www.moh.gov.sa/','pdf','[\"health\"]','2026-01-01','2026-01-01',1)",params![id,publisher,title])?;}
            Ok(())
        }).unwrap();
        let selected = page(&db, "Education", Some("moe"), Some(" HEALTH "), false, 0, 1).unwrap();
        assert_eq!(selected.total, 1);
        assert_eq!(selected.items[0].id, "second");
        assert_eq!(page(&db, "", None, None, true, 0, 50).unwrap().total, 0);
        let arabic = "ا".repeat(10001);
        let pages = text("html", &format!("<main>{arabic}</main>").into_bytes()).unwrap();
        assert_eq!(
            pages.into_iter().map(|(_, text)| text).collect::<String>(),
            arabic
        );
    }
}

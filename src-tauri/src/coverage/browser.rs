//! Read-only browsing of catalogue records and the data actually stored on this device.
use std::collections::{BTreeMap, BTreeSet};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    CatalogueCategorySummary, CatalogueDataset, CoverageLevel, DatasetColumnKind,
    DatasetColumnProfile, DatasetTableSummary, catalogue,
};
use crate::index::database::Database;

#[derive(Debug, Default, Clone, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogueBrowseOptions {
    pub query: Option<String>,
    pub source_id: Option<String>,
    pub publisher: Option<String>,
    pub category: Option<String>,
    pub frequency: Option<String>,
    pub level: Option<String>,
    pub licence: Option<String>,
    #[serde(default)]
    pub local_only: bool,
    #[serde(default)]
    pub offset: usize,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CataloguePublisher {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CataloguePage {
    pub datasets: Vec<CatalogueDataset>,
    pub total: usize,
    pub local_dataset_ids: Vec<String>,
    pub publishers: Vec<CataloguePublisher>,
    pub categories: Vec<CatalogueCategorySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatasetRowOrigin {
    pub snapshot_sha256: String,
    pub locator: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatasetRowsPage {
    pub rows: Vec<Vec<String>>,
    pub origins: Vec<DatasetRowOrigin>,
    pub total: u64,
    pub offset: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceAsset {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub issuer: String,
    pub updated_at: Option<String>,
    pub official_url: Option<String>,
    pub preview: Vec<String>,
}
#[derive(Debug,Clone,Serialize,Deserialize,TS)]
#[serde(rename_all="camelCase")]
#[ts(export)]
pub struct SourceAssetPage {pub items:Vec<SourceAsset>,pub total:usize,pub offset:usize,pub publishers:Vec<CataloguePublisher>,pub topics:Vec<String>}

pub fn normal_topic(value: &str) -> String {
    value
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn page(
    database: &Database,
    options: &CatalogueBrowseOptions,
) -> Result<CataloguePage, String> {
    page_inner(database, options, true)
}

/// Internal unbounded collection: combined Sources pagination happens only
/// after content-type and all other filters have been applied.
pub(crate) fn all(database: &Database, options: &CatalogueBrowseOptions) -> Result<CataloguePage, String> {
    page_inner(database, options, false)
}

fn page_inner(database: &Database, options: &CatalogueBrowseOptions, paginate: bool) -> Result<CataloguePage, String> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT dataset_id,source_id,native_id,publisher_id,publisher_name_en,publisher_name_ar,
             title_en,title_ar,description_en,description_ar,categories_json,tags_json,frequency,
             time_coverage,updated_at,resources_json,licence,licence_class,access,level,
             first_seen_at,last_seen_at,removed_at,
             EXISTS(SELECT 1 FROM dataset_tables t JOIN dataset_rows r ON r.table_id=t.table_id
                    WHERE t.dataset_id=dataset_catalogue.dataset_id AND t.n_rows>0 AND r.row_number>0)
             OR EXISTS(SELECT 1 FROM pack_series s JOIN pack_current p ON p.series_id=s.series_id
                    WHERE (dataset_catalogue.source_id='nsdp' AND s.source_id='nsdp_sdmx' AND s.series_id=native_id)
                       OR (dataset_catalogue.source_id='datasaudi' AND s.source_id='datasaudi'
                           AND substr(s.series_id,1,length('datasaudi:' || native_id || ':'))='datasaudi:' || native_id || ':')) AS local
             FROM dataset_catalogue WHERE removed_at IS NULL OR local ORDER BY dataset_id"
        )?;
        statement.query_map([], |row| Ok((catalogue::row_to_dataset(row)?, row.get::<_,bool>(23)?)))?
            .collect::<Result<Vec<_>,_>>()
    }).map_err(|error| error.to_string())?;
    let mut publishers = BTreeMap::new();
    let mut topics: BTreeMap<String, CatalogueCategorySummary> = BTreeMap::new();
    let mut matches = Vec::new();
    for (dataset, local) in records {
        if options
            .source_id
            .as_deref()
            .is_some_and(|id| id != dataset.source_id)
            || (options.local_only && !local)
        {
            continue;
        }
        let label = dataset
            .publisher_name_en
            .as_deref()
            .or(dataset.publisher_name_ar.as_deref())
            .unwrap_or(&dataset.source_id);
        let publisher = dataset.publisher_id.as_deref().unwrap_or(label).to_owned();
        publishers.insert(publisher.clone(), label.to_owned());
        let seen = dataset
            .categories
            .iter()
            .map(|value| normal_topic(value))
            .filter(|value| !value.is_empty())
            .collect::<BTreeSet<_>>();
        for topic in seen {
            let item = topics
                .entry(topic.clone())
                .or_insert(CatalogueCategorySummary {
                    label: topic,
                    count: 0,
                    mapped: 0,
                    downloaded: 0,
                    available: 0,
                    import_only: 0,
                });
            item.count += 1;
            if local {
                item.downloaded += 1;
            } else if dataset.resources.iter().any(|resource| resource.tabular)
                && dataset.access != super::DatasetAccess::ImportOnly
            {
                item.available += 1;
            }
            if dataset.level == CoverageLevel::L3 {
                item.mapped += 1;
            }
            if dataset.access == super::DatasetAccess::ImportOnly {
                item.import_only += 1;
            }
        }
        if options
            .publisher
            .as_deref()
            .is_some_and(|value| value != publisher && value != label)
            || options.category.as_deref().is_some_and(|value| {
                !dataset
                    .categories
                    .iter()
                    .any(|topic| normal_topic(topic) == normal_topic(value))
            })
            || options
                .frequency
                .as_deref()
                .is_some_and(|value| value != dataset.frequency)
            || options.level.as_deref().is_some_and(|value| {
                value.to_lowercase() != format!("{:?}", dataset.level).to_lowercase()
            })
            || options.licence.as_deref().is_some_and(|value| {
                value
                    != serde_json::to_value(dataset.licence_class)
                        .unwrap_or_default()
                        .as_str()
                        .unwrap_or_default()
            })
        {
            continue;
        }
        let searchable = format!(
            "{} {} {} {} {} {} {} {}",
            dataset.title_en.as_deref().unwrap_or_default(),
            dataset.title_ar.as_deref().unwrap_or_default(),
            dataset.native_id,
            dataset.description_en.as_deref().unwrap_or_default(),
            dataset.description_ar.as_deref().unwrap_or_default(),
            label,
            dataset.categories.join(" "),
            dataset.tags.join(" ")
        )
        .to_lowercase();
        if options.query.as_deref().is_some_and(|query| {
            !query
                .split_whitespace()
                .all(|term| searchable.contains(&term.to_lowercase()))
        }) {
            continue;
        }
        matches.push((dataset, local));
    }
    matches.sort_by(|(left, left_local), (right, right_local)| {
        right_local.cmp(left_local).then_with(|| {
            left.title_en
                .as_deref()
                .unwrap_or(&left.native_id)
                .to_lowercase()
                .cmp(
                    &right
                        .title_en
                        .as_deref()
                        .unwrap_or(&right.native_id)
                        .to_lowercase(),
                )
        })
    });
    let total = matches.len();
    let selected = matches
        .into_iter()
        .skip(if paginate { options.offset } else { 0 })
        .take(if paginate { options.limit.unwrap_or(50).clamp(1, 200) } else { usize::MAX })
        .collect::<Vec<_>>();
    Ok(CataloguePage {
        local_dataset_ids: selected
            .iter()
            .filter(|(_, local)| *local)
            .map(|(dataset, _)| dataset.dataset_id.clone())
            .collect(),
        datasets: selected.into_iter().map(|(dataset, _)| dataset).collect(),
        total,
        publishers: publishers
            .into_iter()
            .map(|(id, label)| CataloguePublisher { id, label })
            .collect(),
        categories: topics.into_values().collect(),
    })
}

fn prepared_series(
    database: &Database,
    dataset: &CatalogueDataset,
) -> Result<
    Vec<(
        String,
        String,
        Option<String>,
        Option<String>,
        i32,
        Option<String>,
        BTreeMap<String, String>,
    )>,
    String,
> {
    database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT s.series_id,s.label_en,s.label_ar,s.unit,s.scale,s.base_period,s.facets_json FROM pack_series s
             WHERE EXISTS(SELECT 1 FROM pack_current WHERE series_id=s.series_id)
             AND ((?1='nsdp' AND s.source_id='nsdp_sdmx' AND s.series_id=?2)
               OR (?1='datasaudi' AND s.source_id='datasaudi' AND substr(s.series_id,1,length('datasaudi:' || ?2 || ':'))='datasaudi:' || ?2 || ':'))
             ORDER BY s.series_id"
        )?;
        statement.query_map(params![dataset.source_id,dataset.native_id], |row| {
            let facets: String = row.get(6)?;
            let value:serde_json::Value=serde_json::from_str(&facets).unwrap_or_default();
            // Prepared DataSaudi packs wrap member labels and IDs separately;
            // generic imports store flat facets. Show labels, not ID metadata.
            let members=value.get("members").unwrap_or(&value).as_object().map(|members|members.iter().filter_map(|(key,value)|value.as_str().map(|label|(key.clone(),label.to_owned()))).collect()).unwrap_or_default();
            Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,members))
        })?.collect::<Result<Vec<_>,_>>()
    }).map_err(|error| error.to_string())
}

pub fn prepared_tables(
    database: &Database,
    dataset: &CatalogueDataset,
) -> Result<Vec<DatasetTableSummary>, String> {
    let mut tables = Vec::new();
    for (series_id, label, label_ar, unit, scale, base_period, facets) in
        prepared_series(database, dataset)?
    {
        let (count, first, last) = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT COUNT(*),MIN(period),MAX(period) FROM pack_current WHERE series_id=?1",
                    [&series_id],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, Option<String>>(2)?,
                        ))
                    },
                )
            })
            .map_err(|error| error.to_string())?;
        let mut columns = vec![
            DatasetColumnProfile {
                key: "period".into(),
                label_en: "Period".into(),
                label_ar: None,
                kind: DatasetColumnKind::Period,
                unit: "".into(),
                scale: 0,
                base_period: None,
                nulls: 0,
            },
            DatasetColumnProfile {
                key: "value".into(),
                label_en: label.clone(),
                label_ar,
                kind: DatasetColumnKind::Numeric,
                unit: unit.unwrap_or_else(|| "unknown".into()),
                scale,
                base_period,
                nulls: 0,
            },
        ];
        for key in facets.keys() {
            columns.push(DatasetColumnProfile {
                key: key.clone(),
                label_en: key.replace('_', " "),
                label_ar: None,
                kind: DatasetColumnKind::Dimension,
                unit: "".into(),
                scale: 0,
                base_period: None,
                nulls: 0,
            });
        }
        let mut preview = vec![
            columns
                .iter()
                .map(|column| column.label_en.clone())
                .collect(),
        ];
        for point in crate::opendata::packs::store::points(database, &series_id, 20)? {
            let mut cells = vec![point.period, point.value];
            cells.extend(facets.values().cloned());
            preview.push(cells);
        }
        let facet_label = facets.values().cloned().collect::<Vec<_>>().join(" · ");
        tables.push(DatasetTableSummary {
            table_id: format!("prepared:{series_id}"),
            sheet: Some(if facet_label.is_empty() {
                label
            } else {
                format!("{label} · {facet_label}")
            }),
            shape: "long".into(),
            n_rows: count as u64,
            n_cols: columns.len() as u64,
            period_range: first
                .zip(last)
                .map(|(first, last)| format!("{first}–{last}")),
            columns,
            unparsed_rows: 0,
            preview_rows: preview,
        });
    }
    Ok(tables)
}

pub fn rows(
    database: &Database,
    dataset_id: &str,
    table_id: &str,
    offset: usize,
    limit: usize,
) -> Result<DatasetRowsPage, String> {
    let limit = limit.clamp(1, 200);
    let dataset = catalogue::get(database, dataset_id)?.ok_or("Dataset not found")?;
    if let Some(series_id) = table_id.strip_prefix("prepared:") {
        let series = prepared_series(database, &dataset)?
            .into_iter()
            .find(|series| series.0 == series_id)
            .ok_or("Series does not belong to this dataset")?;
        return database.with_connection(|connection| {
            let total=connection.query_row("SELECT COUNT(*) FROM pack_current WHERE series_id=?1",[series_id],|row|row.get::<_,i64>(0))?;
            let mut statement=connection.prepare("SELECT period,value,snapshot_sha256,locator FROM pack_current WHERE series_id=?1 ORDER BY period DESC LIMIT ?2 OFFSET ?3")?;
            let values=statement.query_map(params![series_id,limit as i64,offset as i64],|row| {
                let mut cells=vec![row.get::<_,String>(0)?,row.get::<_,String>(1)?];cells.extend(series.6.values().cloned());
                Ok((cells,DatasetRowOrigin{snapshot_sha256:row.get(2)?,locator:row.get(3)?}))
            })?.collect::<Result<Vec<_>,_>>()?;
            Ok(DatasetRowsPage {rows:values.iter().map(|(cells,_)|cells.clone()).collect(),origins:values.into_iter().map(|(_,origin)|origin).collect(),total:total as u64,offset})
        }).map_err(|error|error.to_string());
    }
    database.with_connection(|connection| {
        let info=connection.query_row("SELECT n_rows,snapshot_sha256,profile_json FROM dataset_tables WHERE table_id=?1 AND dataset_id=?2",params![table_id,dataset_id],|row|Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?)))?;
        let profile:serde_json::Value=serde_json::from_str(&info.2).unwrap_or_default();
        let header=profile.get("headerRow").and_then(serde_json::Value::as_u64).unwrap_or(0);
        let mut statement=connection.prepare("SELECT cells_json,row_number FROM dataset_rows WHERE table_id=?1 AND row_number>?2 ORDER BY row_number LIMIT ?3 OFFSET ?4")?;
        let values=statement.query_map(params![table_id,header as i64,limit as i64,offset as i64],|row| {
            let cells:String=row.get(0)?;let number:i64=row.get(1)?;
            Ok((serde_json::from_str::<Vec<String>>(&cells).unwrap_or_default(),DatasetRowOrigin{snapshot_sha256:info.1.clone(),locator:format!("{table_id}#row={}",number+1)}))
        })?.collect::<Result<Vec<_>,_>>()?;
        Ok(DatasetRowsPage {rows:values.iter().map(|(cells,_)|cells.clone()).collect(),origins:values.into_iter().map(|(_,origin)|origin).collect(),total:info.0 as u64,offset})
    }).map_err(|error|error.to_string())
}

pub fn assets(database: &Database, kind: &str, query: &str) -> Result<Vec<SourceAsset>, String> {
    assets_inner(database,kind,query,100)
}
pub(crate) fn assets_inner(database:&Database,kind:&str,query:&str,limit:i64)->Result<Vec<SourceAsset>,String>{
    database.with_connection(|connection| {
        if kind=="documents" {
            let mut statement=connection.prepare("SELECT document_id,issuer,version_date,COALESCE(canonical_url,url),doc_type FROM library_meta WHERE EXISTS(SELECT 1 FROM library_passages WHERE document_id=library_meta.document_id) AND (?1='' OR instr(lower(document_id || ' ' || issuer || ' ' || doc_type),lower(?1))>0) ORDER BY version_date DESC,document_id LIMIT ?2")?;
            let mut items=statement.query_map(params![query,limit],|row|Ok(SourceAsset{id:row.get(0)?,kind:"document".into(),title:row.get(0)?,issuer:row.get(1)?,updated_at:row.get(2)?,official_url:row.get(3)?,preview:Vec::new()}))?.collect::<Result<Vec<_>,_>>()?;
            for item in &mut items {
                let mut passages=connection.prepare("SELECT text FROM library_passages WHERE document_id=?1 ORDER BY ordinal LIMIT 10")?;
                item.preview=passages.query_map([&item.id],|row|row.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()?;
            }
            Ok(items)
        } else if kind=="registers" {
            let mut statement=connection.prepare("SELECT registry_id,entry_key,COALESCE(name_en,name_ar,entry_key),category,licence_no,status,retrieved_at,raw_json,snapshot_sha256 FROM registry_entries r
                WHERE (?1='' OR instr(lower(COALESCE(name_en,'') || ' ' || COALESCE(name_ar,'') || ' ' || registry_id),lower(?1))>0)
                AND NOT EXISTS(SELECT 1 FROM registry_entries newer WHERE newer.registry_id=r.registry_id AND newer.entry_key=r.entry_key AND (newer.retrieved_at>r.retrieved_at OR (newer.retrieved_at=r.retrieved_at AND newer.snapshot_sha256>r.snapshot_sha256)))
                ORDER BY registry_id,entry_key LIMIT ?2")?;
            statement.query_map(params![query,limit],|row|{
                let registry:String=row.get(0)?;let key:String=row.get(1)?;
                let mut detail=[row.get::<_,Option<String>>(3)?,row.get::<_,Option<String>>(4)?,row.get::<_,Option<String>>(5)?].into_iter().flatten().collect::<Vec<_>>();
                let raw:serde_json::Value=serde_json::from_str(&row.get::<_,String>(7)?).unwrap_or_default();
                if let Some(name)=raw.get("nameAr").and_then(serde_json::Value::as_str) {if !detail.iter().any(|d|d==name){detail.push(name.into());}}
                for cell in raw.as_array().or_else(||raw.get("cells").and_then(serde_json::Value::as_array)).into_iter().flatten().filter_map(serde_json::Value::as_str) {if !detail.iter().any(|d|d==cell){detail.push(cell.into());}}
                detail.push(format!("Snapshot SHA256: {}",row.get::<_,String>(8)?));
                let url=crate::opendata::packs::manifest::registers().ok().and_then(|manifest|manifest.registries.into_iter().find(|entry|entry.id==registry).map(|entry|entry.url));
                Ok(SourceAsset{id:format!("{registry}:{key}"),kind:"register".into(),title:row.get(2)?,issuer:registry,updated_at:Some(row.get::<_,i64>(6)?.to_string()),official_url:url,preview:detail})
            })?.collect()
        } else { Err(rusqlite::Error::InvalidParameterName("Expected documents or registers".into())) }
    }).map_err(|error|error.to_string())
}
pub fn assets_page(database:&Database,kind:&str,query:&str,publisher:Option<&str>,topic:Option<&str>,offset:usize,limit:usize)->Result<SourceAssetPage,String>{
    let all=assets_inner(database,kind,query,-1)?;
    let register_topics=database.with_connection(|c|{let mut s=c.prepare("SELECT registry_id || ':' || entry_key,category FROM registry_entries WHERE category IS NOT NULL ORDER BY retrieved_at")?;s.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<Result<BTreeMap<_,_>,_>>()}).map_err(|e|e.to_string())?;
    let publishers=all.iter().map(|item|(item.issuer.clone(),item.issuer.clone())).collect::<BTreeMap<_,_>>().into_iter().map(|(id,label)|CataloguePublisher{id,label}).collect();
    let topics=if kind=="registers" {all.iter().filter_map(|item|register_topics.get(&item.id)).filter(|label|!label.trim().is_empty()).map(|label|normal_topic(label)).collect::<BTreeSet<_>>().into_iter().collect()}else{Vec::new()};
    let items=all.into_iter().filter(|item|publisher.is_none_or(|id|item.issuer==id)&&topic.is_none_or(|topic|register_topics.get(&item.id).is_some_and(|label|normal_topic(label)==normal_topic(topic)))).collect::<Vec<_>>();
    let total=items.len();Ok(SourceAssetPage{items:items.into_iter().skip(offset).take(limit.clamp(1,100)).collect(),total,offset,publishers,topics})
}

//! Typed, local-only Sources browsing. No network work happens while browsing.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    CatalogueDataset,
    browser::{self, CatalogueBrowseOptions, CataloguePublisher, SourceAsset},
    publications::{self, Publication},
};
use crate::index::database::Database;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceContentType {
    All,
    Datasets,
    Publications,
    Registers,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceBrowseOptions {
    pub query: Option<String>,
    pub publisher: Option<String>,
    pub topic: Option<String>,
    pub content_type: Option<SourceContentType>,
    #[serde(default)]
    pub local_only: bool,
    #[serde(default)]
    pub offset: usize,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SourceItem {
    Dataset {
        dataset: CatalogueDataset,
        local: bool,
    },
    Publication {
        publication: Publication,
    },
    Register {
        asset: SourceAsset,
        #[serde(rename = "publisherId")]
        publisher_id: String,
        publisher: String,
        topics: Vec<String>,
    },
}

impl SourceItem {
    fn content_type(&self) -> SourceContentType {
        match self {
            Self::Dataset { .. } => SourceContentType::Datasets,
            Self::Publication { publication } if publication.kind == "register" => {
                SourceContentType::Registers
            }
            Self::Publication { .. } => SourceContentType::Publications,
            Self::Register { .. } => SourceContentType::Registers,
        }
    }
    fn local(&self) -> bool {
        match self {
            Self::Dataset { local, .. } => *local,
            Self::Publication { publication } => publication.local,
            Self::Register { .. } => true,
        }
    }
    fn id(&self) -> &str {
        match self {
            Self::Dataset { dataset, .. } => &dataset.dataset_id,
            Self::Publication { publication } => &publication.id,
            Self::Register { asset, .. } => &asset.id,
        }
    }
    fn title(&self) -> &str {
        match self {
            Self::Dataset { dataset, .. } => dataset
                .title_en
                .as_deref()
                .or(dataset.title_ar.as_deref())
                .unwrap_or(&dataset.native_id),
            Self::Publication { publication } => &publication.title,
            Self::Register { asset, .. } => &asset.title,
        }
    }
    fn publisher(&self) -> (&str, &str) {
        match self {
            Self::Dataset { dataset, .. } => {
                let label = dataset
                    .publisher_name_en
                    .as_deref()
                    .or(dataset.publisher_name_ar.as_deref())
                    .unwrap_or(&dataset.source_id);
                (dataset.publisher_id.as_deref().unwrap_or(label), label)
            }
            Self::Publication { publication } => {
                (&publication.publisher_id, &publication.publisher)
            }
            Self::Register {
                publisher_id,
                publisher,
                ..
            } => (publisher_id, publisher),
        }
    }
    fn topics(&self) -> &[String] {
        match self {
            Self::Dataset { dataset, .. } => &dataset.categories,
            Self::Publication { publication } => &publication.topics,
            Self::Register { topics, .. } => topics,
        }
    }
    fn searchable(&self) -> String {
        let extra = match self {
            Self::Dataset { dataset, .. } => format!(
                "{} {} {} {} {}",
                dataset.title_ar.as_deref().unwrap_or_default(),
                dataset.description_en.as_deref().unwrap_or_default(),
                dataset.description_ar.as_deref().unwrap_or_default(),
                dataset.publisher_name_ar.as_deref().unwrap_or_default(),
                dataset.tags.join(" ")
            ),
            Self::Publication { publication } => publication.language.clone(),
            Self::Register { asset, .. } => format!("{} {}", asset.issuer, asset.preview.join(" ")),
        };
        format!(
            "{} {} {} {} {} {}",
            self.id(),
            self.title(),
            self.publisher().0,
            self.publisher().1,
            self.topics().join(" "),
            extra
        )
        .to_lowercase()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceItemsPage {
    pub items: Vec<SourceItem>,
    pub total: usize,
    pub offset: usize,
    pub publishers: Vec<CataloguePublisher>,
    pub topics: Vec<String>,
    /// Discovery indexes and publication pages never inflate this count.
    pub downloadable_dataset_count: usize,
}

pub fn page(db: &Database, options: &SourceBrowseOptions) -> Result<SourceItemsPage, String> {
    let kind = options.content_type.unwrap_or(SourceContentType::All);
    let government_publishers = super::government::coverage(db)?.publishers;
    let arabic_publishers = government_publishers
        .iter()
        .map(|p| (p.id.clone(), p.name_ar.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut items = Vec::new();
    if matches!(kind, SourceContentType::All | SourceContentType::Datasets) {
        let catalogue = browser::all(db, &CatalogueBrowseOptions::default())?;
        let local = catalogue
            .local_dataset_ids
            .into_iter()
            .collect::<BTreeSet<_>>();
        items.extend(catalogue.datasets.into_iter().map(|dataset| {
            let present = local.contains(&dataset.dataset_id);
            SourceItem::Dataset {
                dataset,
                local: present,
            }
        }));
    }
    if kind != SourceContentType::Datasets {
        items.extend(
            publications::all(db)?
                .into_iter()
                .map(|publication| SourceItem::Publication { publication }),
        );
    }
    if matches!(kind, SourceContentType::All | SourceContentType::Registers) {
        let categories=db.with_connection(|c| {
            let mut s=c.prepare("SELECT registry_id || ':' || entry_key,category FROM registry_entries WHERE category IS NOT NULL ORDER BY retrieved_at,snapshot_sha256")?;
            s.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<Result<BTreeMap<_,_>,_>>()
        }).map_err(|e|e.to_string())?;
        let publishers = &government_publishers;
        let manifests = crate::opendata::packs::manifest::registers()?.registries;
        for asset in browser::assets_inner(db, "registers", "", -1)? {
            let host = manifests
                .iter()
                .find(|m| m.id == asset.issuer)
                .and_then(|m| url::Url::parse(&m.url).ok())
                .and_then(|u| u.host_str().map(str::to_owned));
            let publisher = host.as_deref().and_then(|host| {
                publishers.iter().find(|p| {
                    p.hosts
                        .iter()
                        .any(|h| h.trim_start_matches("www.") == host.trim_start_matches("www."))
                })
            });
            let topics = categories
                .get(&asset.id)
                .map(|topic| vec![browser::normal_topic(topic)])
                .unwrap_or_default();
            items.push(SourceItem::Register {
                publisher_id: publisher
                    .map(|p| p.id.clone())
                    .unwrap_or_else(|| asset.issuer.clone()),
                publisher: publisher
                    .map(|p| p.name_en.clone())
                    .unwrap_or_else(|| asset.issuer.clone()),
                topics,
                asset,
            });
        }
    }
    items.retain(|item| {
        (kind == SourceContentType::All || item.content_type() == kind)
            && (!options.local_only || item.local())
    });
    let publishers = items
        .iter()
        .map(|item| {
            let (id, label) = item.publisher();
            (id.to_owned(), label.to_owned())
        })
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|(id, label)| CataloguePublisher { id, label })
        .collect();
    let topics = items
        .iter()
        .flat_map(|item| item.topics().iter().map(|t| browser::normal_topic(t)))
        .filter(|t| !t.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let query = options.query.as_deref().unwrap_or_default().to_lowercase();
    items.retain(|item| {
        options
            .publisher
            .as_deref()
            .is_none_or(|p| p == item.publisher().0 || p == item.publisher().1)
            && options.topic.as_deref().is_none_or(|topic| {
                item.topics()
                    .iter()
                    .any(|t| browser::normal_topic(t) == browser::normal_topic(topic))
            })
            && query.split_whitespace().all(|term| {
                format!(
                    "{} {}",
                    item.searchable(),
                    arabic_publishers
                        .get(item.publisher().0)
                        .map(String::as_str)
                        .unwrap_or_default()
                )
                .contains(term)
            })
    });
    items.sort_by(|a, b| {
        b.local()
            .cmp(&a.local())
            .then_with(|| a.title().to_lowercase().cmp(&b.title().to_lowercase()))
            .then_with(|| a.id().cmp(b.id()))
    });
    let total = items.len();
    let downloadable_dataset_count=items.iter().filter(|item|matches!(item,SourceItem::Dataset {dataset,..} if dataset.resources.iter().any(|r|r.tabular))).count();
    Ok(SourceItemsPage {
        items: items
            .into_iter()
            .skip(options.offset)
            .take(options.limit.unwrap_or(50).clamp(1, 200))
            .collect(),
        total,
        offset: options.offset,
        publishers,
        topics,
        downloadable_dataset_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    #[test]
    fn typed_content_filters_and_search_precede_combined_pagination() {
        let db = Database::open_reference_in_memory().unwrap();
        super::super::government::seed(&db).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES('test-only','saudi_registers','https://www.sama.gov.sa/recorded',200,'text/html',0,X'',1,'user_import')",[])?;
            for i in 0..220 {
                c.execute("INSERT INTO government_publications(id,publisher_id,title,language,kind,url,listing_url,format,topics_json,first_seen_at,last_seen_at,generation) VALUES(?1,'moh',?2,'ar','publication','https://www.moh.gov.sa/report.pdf','https://www.moh.gov.sa/','pdf','[\" Health  \" ,\"health\",\"\"]','2026-01-01','2026-01-01',1)",params![format!("recorded-{i}"),format!("Recorded health report {i:03}")])?;
            }
            c.execute("INSERT INTO registry_entries(registry_id,entry_key,name_en,category,licence_no,status,raw_json,snapshot_sha256,retrieved_at) VALUES('sama_licensed_banks','recorded','Recorded bank health',' Health  ',NULL,NULL,'{}','test-only',1)",[])?;
            Ok(())
        }).unwrap();
        let options = SourceBrowseOptions {
            query: Some("health bank".into()),
            publisher: Some("sama".into()),
            topic: Some("HEALTH".into()),
            content_type: Some(SourceContentType::Registers),
            local_only: true,
            limit: Some(1),
            ..Default::default()
        };
        let result = page(&db, &options).unwrap();
        assert_eq!(result.total, 1);
        assert!(
            matches!(&result.items[0],SourceItem::Register { asset,.. } if asset.id=="sama_licensed_banks:recorded")
        );
        assert_eq!(result.topics, vec!["health"]);
        let result = page(
            &db,
            &SourceBrowseOptions {
                query: Some("report 219".into()),
                publisher: Some("moh".into()),
                content_type: Some(SourceContentType::Publications),
                limit: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result.total, 1);
        assert!(
            matches!(&result.items[0],SourceItem::Publication { publication } if publication.id=="recorded-219")
        );
        assert_eq!(result.downloadable_dataset_count, 0);
        assert!(
            page(
                &db,
                &SourceBrowseOptions {
                    content_type: Some(SourceContentType::Publications),
                    local_only: true,
                    ..Default::default()
                }
            )
            .unwrap()
            .items
            .is_empty()
        );
        let result = page(
            &db,
            &SourceBrowseOptions {
                content_type: Some(SourceContentType::Publications),
                offset: 200,
                limit: Some(30),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result.items.len(), 20);
        assert_eq!(result.total, 220);
    }

    #[test]
    fn official_register_routes_are_discoverable_but_not_claimed_as_local() {
        let db = Database::open_reference_in_memory().unwrap();
        super::super::government::seed(&db).unwrap();
        let result = page(
            &db,
            &SourceBrowseOptions {
                content_type: Some(SourceContentType::Registers),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result.total, 4);
        assert_eq!(result.downloadable_dataset_count, 0);
        assert!(result.items.iter().all(|item|matches!(item,SourceItem::Publication { publication } if !publication.local&&publication.document_id.is_none())));
        assert!(
            page(
                &db,
                &SourceBrowseOptions {
                    content_type: Some(SourceContentType::Registers),
                    local_only: true,
                    ..Default::default()
                }
            )
            .unwrap()
            .items
            .is_empty()
        );
    }
}

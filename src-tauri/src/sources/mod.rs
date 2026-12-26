pub mod connector;
pub mod connectors;
pub mod coverage;
pub mod ecb_history;
mod gleif_collection;
pub mod http;
pub mod registry;
pub mod sync;

use crate::{contracts::AuthorityTier, models::ModelId};
#[derive(Debug)]
pub struct Source {
    pub id: &'static str,
    pub display_name: &'static str,
    pub authority: AuthorityTier,
    pub models: &'static [ModelId],
    pub credentials: &'static [&'static str],
    pub max_age_days: u32,
    pub public: bool,
}

pub struct SourceRegistry;
impl SourceRegistry {
    pub fn all(&self) -> &'static [Source] {
        registry::SOURCES
    }
    pub fn get(&self, id: &str) -> Option<&'static Source> {
        registry::SOURCES.iter().find(|source| source.id == id)
    }
}

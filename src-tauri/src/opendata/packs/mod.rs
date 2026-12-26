pub mod derive;
pub mod manifest;
pub mod period;
pub mod readiness;
pub mod reconcile;
pub mod store;
pub mod sync;

pub use derive::CardValue;
pub use manifest::{DataSaudiManifest, NsdpManifest, SourceTier};
pub use store::{ObservationInput, PackSourceStatus, PackStatus, SeriesInput};

#[derive(Debug, Clone)]
pub struct ParsedSource {
    pub publisher_as_of: Option<String>,
    pub series: Vec<SeriesInput>,
    pub observations: Vec<ObservationInput>,
}

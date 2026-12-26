pub mod ecb_fx;
pub mod etimad;
pub mod gdelt_doc;
pub mod gleif;
pub mod imf;
pub mod ofac;
pub mod opensanctions;
mod sanctions_common;
pub mod sec_edgar;
pub mod un_sanctions;
pub mod wikidata;
pub mod wikimedia_pageviews;
pub mod worldbank;

use super::connector::Connector;
pub fn get(id: &str) -> Option<Box<dyn Connector>> {
    match id {
        "ecb_fx" => Some(Box::new(ecb_fx::EcbFx)),
        "gdelt_doc" => Some(Box::new(gdelt_doc::GdeltDoc)),
        "gleif" => Some(Box::new(gleif::Gleif)),
        "imf" => Some(Box::new(imf::Imf)),
        "worldbank" => Some(Box::new(worldbank::WorldBank)),
        "wikidata" => Some(Box::new(wikidata::Wikidata)),
        "wikimedia_pageviews" => Some(Box::new(wikimedia_pageviews::WikimediaPageviews)),
        "ofac" => Some(Box::new(ofac::Ofac)),
        "un_sanctions" => Some(Box::new(un_sanctions::UnSanctions)),
        "sec_edgar" => Some(Box::new(sec_edgar::SecEdgar)),
        "etimad" => Some(Box::new(etimad::Etimad::from_environment())),
        "opensanctions" => Some(Box::new(opensanctions::OpenSanctions::from_environment())),
        _ => None,
    }
}

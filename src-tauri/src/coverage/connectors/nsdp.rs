use crate::{
    coverage::{CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass},
    index::database::Database,
};

pub fn from_pack_series(
    database: &Database,
    observed_at: &str,
) -> Result<Vec<CatalogueDataset>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT series_id,label_en,label_ar,freq,unit,publisher_link,first_period,last_period
                 FROM pack_series WHERE source_id='nsdp_sdmx' ORDER BY series_id",
            )?;
            statement
                .query_map([], |row| {
                    let series_id: String = row.get(0)?;
                    let first: Option<String> = row.get(6)?;
                    let last: Option<String> = row.get(7)?;
                    Ok(CatalogueDataset {
                        dataset_id: format!("nsdp:{series_id}"),
                        source_id: "nsdp".into(),
                        native_id: series_id,
                        publisher_id: Some("nsdp".into()),
                        publisher_name_en: Some("Saudi Arabia NSDP (Ministry of Finance)".into()),
                        publisher_name_ar: Some("صفحة البيانات الوطنية الموجزة".into()),
                        title_en: Some(row.get(1)?),
                        title_ar: row.get(2)?,
                        description_en: None,
                        description_ar: None,
                        categories: vec!["Official statistics".into()],
                        tags: row.get::<_, Option<String>>(4)?.into_iter().collect(),
                        frequency: crate::coverage::catalogue::normalise_frequency(&row.get::<_, String>(3)?).into(),
                        time_coverage: match (first, last) { (Some(first), Some(last)) => Some(format!("{first}–{last}")), _ => None },
                        updated_at: None,
                        resources: vec![CatalogueResource { id: "sdmx".into(), name: "NSDP SDMX series".into(), format: "xml".into(), url: row.get::<_, Option<String>>(5)?.unwrap_or_else(|| "https://www.mof.gov.sa/en/NSDP/Pages/statistics.aspx".into()), size: None, tabular: true }],
                        licence: None,
                        licence_class: LicenceClass::Unknown,
                        access: DatasetAccess::Api,
                        level: CoverageLevel::L3,
                        first_seen_at: observed_at.into(),
                        last_seen_at: observed_at.into(),
                        removed_at: None,
                    })
                })?
                .collect()
        })
        .map_err(|error| error.to_string())
}

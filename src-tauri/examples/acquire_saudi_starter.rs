//! Explicit release acquisition. Uses a new public-only in-memory store; never
//! opens the user's reference, portfolio or credential databases.
use nikti_lib::{
    coverage::{
        self,
        starter::{StarterManifest, export_tables},
    },
    index::database::Database,
};
use rusqlite::params;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::{collections::BTreeMap, io::Write, time::Duration};

const POLICY: &str = "https://www.stats.gov.sa/en/use-policy";
const SELECTION: &[(&str, &str)] = &[
    ("gastat_gdp_annual_total", "macroeconomics"),
    (
        "gastat_all_gdp_by_economic_activity_quarter",
        "macroeconomics",
    ),
    ("gastat_inflation", "macroeconomics"),
    ("sama_population_province_sex", "population"),
    ("non_saudi_population", "population"),
    ("dependency_ratio", "population"),
    ("gastat_unemployment_rate", "employment"),
    ("gastat_employment_population_ratio", "employment"),
    ("avg_monthly_wages_per_paid_employee", "employment"),
    ("gastat_trade_balance", "trade"),
    ("gastat_foreign_trade", "trade"),
    ("service_trade_balance", "trade"),
    ("gastat_fdi_inflow", "finance"),
    ("gastat_gross_fixed_capital", "finance"),
    ("saudi_life_expectancy", "health"),
    (
        "gastat_hajj_medical_facilities_provided_to_pilgrims",
        "health",
    ),
    ("gastat_education_training_survey", "education"),
    ("gastat_dwelling_electrical_energy_consumption", "energy"),
    ("renewable_energy_projects_all", "energy"),
    (
        "gastat_hajj_relative_distribution_external_pilgrims_by_method_of_transportation",
        "transport",
    ),
    (
        "umrah_number_of_licensed_hotels_and_their_classification",
        "tourism",
    ),
    (
        "umrah_total_umrah_performers_internal_external_by_sex_nationality",
        "tourism",
    ),
    ("building_permits", "housing"),
    ("gastat_economic_establishments", "industry"),
    ("gastat_physical_activity_150_minutes", "health"),
    (
        "gastat_participation_rate_sex_nationality_region",
        "employment",
    ),
    ("gastat_water_distributed_source", "water"),
    ("gastat_real_estate", "housing"),
    ("gastat_wpi", "macroeconomics"),
    (
        "gastat_contribution_of_digital_economy_to_gdp",
        "digital economy",
    ),
];
fn verified_gastat_route(route: &str) -> bool {
    url::Url::parse(route).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port_or_known_default() == Some(443)
            && matches!(
                url.host_str(),
                Some("www.stats.gov.sa" | "stats.gov.sa" | "database.stats.gov.sa")
            )
    })
}
async fn get(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let mut result = client.get(url).send().await;
    for retry in 1..3 {
        if result
            .as_ref()
            .is_ok_and(|r| r.status().is_success() || r.status().is_client_error())
        {
            break;
        }
        tokio::time::sleep(Duration::from_secs(retry)).await;
        result = client.get(url).send().await;
    }
    let response = result
        .map_err(|e| format!("{e:?}"))?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 50 * 1024 * 1024 {
        return Err("Public resource exceeds 50 MB".into());
    }
    Ok(bytes.to_vec())
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let output = args.next().ok_or(
        "Usage: cargo run --example acquire_saudi_starter -- OUTPUT.zip [REPLAY.zip | --extend-from BASE.zip]",
    )?;
    let (replay_path, extend) = match args.next() {
        Some(flag) if flag == "--extend-from" => (
            Some(
                args.next()
                    .ok_or("--extend-from requires a public starter ZIP")?,
            ),
            true,
        ),
        Some(path) => (Some(path), false),
        None => (None, false),
    };
    if args.next().is_some() {
        return Err("Unexpected acquisition arguments".into());
    }
    if std::path::Path::new(&output).exists() {
        return Err("Output already exists; use a new version/path".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .user_agent(nikti_lib::brand::USER_AGENT)
        .build()?;
    // Optional public archive replay is explicit and checksum-validated. This
    // allows deterministic preparation repairs without reacquiring live files.
    let replay = replay_path.map(|path| std::fs::read(path)).transpose()?;
    let mut archive = replay
        .as_ref()
        .map(|bytes| zip::ZipArchive::new(Cursor::new(bytes)))
        .transpose()?;
    if let Some(bytes) = &replay {
        let validation = Database::open_reference_in_memory()?;
        coverage::starter::install(&validation, bytes)?;
    }
    fn archived(
        archive: &mut zip::ZipArchive<Cursor<&Vec<u8>>>,
        name: &str,
    ) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut bytes = Vec::new();
        archive.by_name(name)?.read_to_end(&mut bytes)?;
        Ok(bytes)
    }
    let base_manifest = archive
        .as_mut()
        .map(|a| archived(a, "manifest.json"))
        .transpose()?
        .map(|bytes| serde_json::from_slice::<StarterManifest>(&bytes))
        .transpose()?;
    let captured = if !extend && let Some(manifest) = &base_manifest {
        manifest.captured_at.clone()
    } else {
        chrono::Utc::now().to_rfc3339()
    };
    let metadata = if let Some(a) = archive.as_mut() {
        archived(a, "datasaudi-cubes.json")?
    } else {
        get(&client, "https://api.datasaudi.sa/tesseract/cubes").await?
    };
    let raw_meta: serde_json::Value = serde_json::from_slice(&metadata)?;
    let mut catalogue = coverage::connectors::datasaudi_catalogue::parse(&metadata, &captured)?;
    let policy = if let Some(a) = archive.as_mut() {
        archived(a, "gastat-reuse-policy.html")?
    } else {
        get(&client, POLICY).await?
    };
    let snapshots = archive
        .as_mut()
        .filter(|_| !extend)
        .map(|a| archived(a, "opendata_snapshots.json"))
        .transpose()?
        .map(|bytes| serde_json::from_slice::<coverage::starter::StarterTable>(&bytes))
        .transpose()?;
    let policy_text = coverage::government::clean_text(std::str::from_utf8(&policy)?);
    if !policy_text.contains("including commercial use")
        || !policy_text.contains("GASTAT is acknowledged")
    {
        return Err("Could not verify GASTAT redistribution and attribution permission".into());
    }
    let db = Database::open_reference_in_memory()?;
    coverage::government::seed(&db)?;
    // Extension starts from a validated public archive in a fresh staging store.
    // Keep all prior original payloads, dates, IDs, exact values and licence notices;
    // only missing datasets are acquired. Never open a developer/user database.
    let (mut selected, mut sectors, mut notices) = if extend {
        coverage::starter::install(&db, replay.as_ref().ok_or("Missing extension base")?)?;
        let base = base_manifest.as_ref().ok_or("Missing extension manifest")?;
        (
            base.datasets.clone(),
            base.sectors.clone(),
            base.licences.clone(),
        )
    } else {
        (Vec::new(), Vec::new(), BTreeMap::new())
    };
    let mut failures = Vec::new();
    for (cube, sector) in SELECTION {
        if selected.iter().any(|id| id == &format!("datasaudi:{cube}")) {
            eprintln!("Retained public snapshot {cube}");
            continue;
        }
        let Some(dataset) = catalogue.iter_mut().find(|d| d.native_id == *cube) else {
            failures.push(format!("Metadata missing {cube}"));
            continue;
        };
        let original = raw_meta["cubes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == *cube)
            .unwrap();
        let source_link = original["annotations"]["source_link"]
            .as_str()
            .unwrap_or("");
        if !verified_gastat_route(source_link) {
            failures.push(format!("{cube}: no verified GASTAT publisher route"));
            continue;
        }
        let Some(resource) = dataset.resources.iter().find(|r| r.tabular).cloned() else {
            failures.push(format!("{cube}: no downloadable query"));
            continue;
        };
        eprintln!("Acquiring {cube} ({sector})");
        let acquired = if let Some(snapshots) = &snapshots {
            let url_index = snapshots
                .columns
                .iter()
                .position(|c| c == "url")
                .ok_or("Public snapshot lacks URL")?;
            let payload_index = snapshots
                .columns
                .iter()
                .position(|c| c == "payload")
                .ok_or("Public snapshot lacks payload")?;
            snapshots.rows.iter().find(|row|matches!(&row[url_index],coverage::starter::StarterCell::Text(url) if url==&resource.url)).and_then(|row|match &row[payload_index]{coverage::starter::StarterCell::Blob(bytes)=>Some(bytes.clone()),_=>None}).ok_or("Resource absent from validated public replay".into())
        } else {
            tokio::time::sleep(Duration::from_secs(1)).await;
            get(&client, &resource.url).await
        };
        let bytes = match acquired {
            Ok(b) => b,
            Err(e) => {
                failures.push(format!("{cube}: {e}"));
                continue;
            }
        };
        let mut read = match coverage::readers::read("json", &bytes) {
            Ok(r) if r.tables.iter().any(|t| t.rows.len() > 1) => r,
            Ok(_) => {
                failures.push(format!("{cube}: no observations"));
                continue;
            }
            Err(e) => {
                failures.push(format!("{cube}: {e}"));
                continue;
            }
        };
        // Retain original payloads, but prepare no more than ten recent years.
        for table in &mut read.tables {
            let Some(header) = table.rows.first() else {
                continue;
            };
            let time_columns = header
                .iter()
                .enumerate()
                .filter(|(_, h)| {
                    ["year", "month", "quarter", "date"]
                        .iter()
                        .any(|t| h.to_lowercase().contains(t))
                })
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            let year_regex = regex::Regex::new(r"(?:19|20|21)\d{2}").unwrap();
            let year = |row: &Vec<String>| {
                time_columns
                    .iter()
                    .filter_map(|i| row.get(*i))
                    .filter_map(|v| year_regex.find(v))
                    .filter_map(|v| v.as_str().parse::<i32>().ok())
                    .max()
            };
            if let Some(latest) = table.rows.iter().skip(1).filter_map(year).max() {
                let header = table.rows[0].clone();
                let data = table
                    .rows
                    .iter()
                    .skip(1)
                    .filter(|row| year(row).is_none_or(|y| y >= latest - 9))
                    .cloned()
                    .collect::<Vec<_>>();
                table.rows = std::iter::once(header).chain(data).collect();
            }
        }
        let hash = hex::encode(Sha256::digest(&bytes));
        dataset.licence = Some(format!(
            "GASTAT reuse policy: {POLICY}; attribution required; bounded subset via DataSaudi"
        ));
        dataset.licence_class = coverage::LicenceClass::Attribution;
        dataset.categories.push((*sector).into());
        dataset.description_en = Some(format!(
            "Bundled public snapshot {captured}. Prepared subset: up to 1,000 rows and ten latest years of available history. Original public payload retained. {}",
            dataset.description_en.as_deref().unwrap_or_default()
        ));
        let hash_clone = hash.clone();
        db.with_connection(|c|{
   c.execute("INSERT OR IGNORE INTO catalogue_sources(id,status) VALUES('datasaudi','ready')",[])?;
   c.execute("INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,'datasaudi',?2,200,'application/json',?3,?4,?5,'network')",params![hash_clone,resource.url,bytes.len() as i64,bytes,chrono::Utc::now().timestamp()])?;Ok(())
  })?;
        coverage::catalogue::persist_page(
            &db,
            "datasaudi",
            cube,
            &hash,
            &captured,
            std::slice::from_ref(dataset),
        )?;
        coverage::profile::profile_and_store(&db, dataset, &resource.id, &hash, read, &captured)?;
        let prepared_manifest = nikti_lib::opendata::packs::manifest::datasaudi()?;
        if let Some(query) = prepared_manifest
            .queries
            .iter()
            .find(|query| query.cube == *cube)
        {
            let mut parsed = nikti_lib::opendata::connectors::saudi::datasaudi::parse(
                &bytes,
                &hash,
                &prepared_manifest,
                query,
            )?;
            if let Some(latest) = parsed
                .observations
                .iter()
                .filter_map(|o| o.period.get(..4)?.parse::<i32>().ok())
                .max()
            {
                parsed.observations.retain(|o| {
                    o.period
                        .get(..4)
                        .and_then(|p| p.parse::<i32>().ok())
                        .is_none_or(|year| year >= latest - 9)
                });
            }
            nikti_lib::opendata::packs::store::persist(
                &db,
                "datasaudi",
                &prepared_manifest.manifest_version,
                prepared_manifest.tier,
                parsed.publisher_as_of.as_deref(),
                &parsed.series,
                &parsed.observations,
            )?;
        }
        eprintln!("Stored {cube}");
        notices.insert(dataset.dataset_id.clone(),format!("Source: GASTAT; retrieved through the official DataSaudi API. Original publisher: {source_link}. Permission: {POLICY}. Up to 1,000 published rows; bounded subset. Values and units retained verbatim; no estimates or substituted data."));
        selected.push(dataset.dataset_id.clone());
        if !sectors.contains(&sector.to_string()) {
            sectors.push(sector.to_string());
        }
    }
    for failure in &failures {
        eprintln!("NOT BUNDLED: {failure}");
    }
    if !(20..=30).contains(&selected.len())
        || sectors.len() < 10
        || (extend && selected.len() != SELECTION.len())
    {
        return Err(format!("Acquisition incomplete: {} datasets across {} sectors; refusing to create a deficient installer pack",selected.len(),sectors.len()).into());
    }
    // The new staging store also contains compile-time source identities. Exclude
    // every unused identity: the release archive only contains public starter data.
    let mut files = export_tables(&db)?;
    files.insert("gastat-reuse-policy.html".into(), policy);
    files.insert("datasaudi-cubes.json".into(), metadata);
    let inventory = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/coverage/ministry_directory.json"
    ))?;
    files.insert("ministry-directory.json".into(), inventory);
    let digests = files
        .iter()
        .map(|(name, bytes)| (name.clone(), hex::encode(Sha256::digest(bytes))))
        .collect();
    let manifest = StarterManifest {
        version: format!(
            "{}-{}",
            std::path::Path::new(&output)
                .file_stem()
                .unwrap()
                .to_string_lossy(),
            &captured[..10]
        ),
        captured_at: captured,
        datasets: selected,
        sectors,
        licences: notices,
        files: digests,
    };
    files.insert(
        "manifest.json".into(),
        serde_json::to_vec_pretty(&manifest)?,
    );
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        for (name, bytes) in files {
            writer.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )?;
            writer.write_all(&bytes)?;
        }
        writer.finish()?;
    }
    let bytes = buffer.into_inner();
    if bytes.len() > 50 * 1024 * 1024 {
        return Err("Starter compressed data exceeds 50 MB".into());
    }
    let verification = Database::open_reference_in_memory()?;
    let imported = coverage::starter::install(&verification, &bytes)?;
    if imported != manifest.datasets.len() {
        return Err("Fresh offline import did not match the release manifest".into());
    }
    if let Some(parent) = std::path::Path::new(&output).parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&output, &bytes)?;
    eprintln!(
        "Verified offline starter: {} datasets, {} sectors, {} bytes, SHA256 {}",
        manifest.datasets.len(),
        manifest.sectors.len(),
        bytes.len(),
        hex::encode(Sha256::digest(&bytes))
    );
    Ok(())
}
use std::io::Cursor;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_selection_is_real_unique_and_preserves_existing_ids() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/resources/saudi-starter-v2.zip"
        ))
        .unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut manifest = String::new();
        archive
            .by_name("manifest.json")
            .unwrap()
            .read_to_string(&mut manifest)
            .unwrap();
        let manifest: StarterManifest = serde_json::from_str(&manifest).unwrap();
        let mut metadata = Vec::new();
        archive
            .by_name("datasaudi-cubes.json")
            .unwrap()
            .read_to_end(&mut metadata)
            .unwrap();
        let raw: serde_json::Value = serde_json::from_slice(&metadata).unwrap();
        let catalogue =
            coverage::connectors::datasaudi_catalogue::parse(&metadata, &manifest.captured_at)
                .unwrap();
        let ids = SELECTION
            .iter()
            .map(|(cube, _)| format!("datasaudi:{cube}"))
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(ids.len(), 30);
        assert_eq!(ids.len(), SELECTION.len());
        assert!(
            manifest.datasets.iter().all(|id| ids.contains(id)),
            "Never remove a prior starter dataset"
        );
        for (cube, _) in SELECTION {
            let metadata = raw["cubes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|value| value["name"] == *cube)
                .unwrap();
            assert!(
                verified_gastat_route(metadata["annotations"]["source_link"].as_str().unwrap()),
                "Unverified publisher for {cube}"
            );
            let dataset = catalogue
                .iter()
                .find(|dataset| dataset.native_id == *cube)
                .unwrap();
            assert!(
                dataset.resources.iter().any(|resource| resource.tabular
                    && resource.url.starts_with("https://api.datasaudi.sa/")),
                "No official API resource for {cube}"
            );
        }
    }

    #[test]
    fn licence_scope_rejects_lookalike_or_unverified_publisher_routes() {
        assert!(verified_gastat_route(
            "https://database.stats.gov.sa/home/indicator/545"
        ));
        for route in [
            "https://stats.gov.sa.example.com/data",
            "https://example.com/stats.gov.sa",
            "https://unverified.stats.gov.sa/data",
            "http://stats.gov.sa/data",
            "https://user:password@stats.gov.sa/data",
            "https://stats.gov.sa:8443/data",
        ] {
            assert!(
                !verified_gastat_route(route),
                "Unexpected licence scope: {route}"
            );
        }
    }
}

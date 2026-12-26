use std::collections::BTreeMap;

use quick_xml::{Reader, events::Event};

use crate::opendata::packs::{ObservationInput, ParsedSource, SeriesInput, manifest::NsdpFileSpec};

#[derive(Debug, Clone)]
struct SeriesContext {
    indicator: String,
    frequency: String,
    unit_mult: i32,
    base_period: Option<String>,
}

pub fn parse(
    body: &[u8],
    snapshot_sha256: &str,
    file: &NsdpFileSpec,
    default_cadence: &str,
    default_grace: &str,
) -> Result<ParsedSource, String> {
    super::challenge::detect("application/xml", body, true)
        .map(|challenge| Err(format!("NSDP returned a challenge page: {challenge:?}")))
        .unwrap_or(Ok(()))?;
    let stem = file
        .name
        .rsplit_once('.')
        .map_or(file.name.as_str(), |(stem, _)| stem);
    let mut reader = Reader::from_reader(body);
    reader.config_mut().trim_text(true);
    let mut prepared = None;
    let mut reading_prepared = false;
    let mut context: Option<SeriesContext> = None;
    let mut by_series = BTreeMap::<String, SeriesInput>::new();
    let mut observations = Vec::new();
    loop {
        match reader
            .read_event()
            .map_err(|error| format!("invalid NSDP XML: {error}"))?
        {
            Event::Start(element) if element.local_name().as_ref() == b"Prepared" => {
                reading_prepared = true
            }
            Event::Text(text) if reading_prepared => {
                prepared = Some(
                    text.decode()
                        .map_err(|error| error.to_string())?
                        .into_owned(),
                );
                reading_prepared = false;
            }
            Event::Start(element) | Event::Empty(element)
                if element.local_name().as_ref() == b"Series" =>
            {
                let attributes = attributes(&reader, &element)?;
                let indicator = attributes
                    .get("INDICATOR")
                    .map(|value| value.trim().to_owned())
                    .filter(|value| !value.is_empty())
                    .ok_or("NSDP Series is missing INDICATOR")?;
                let frequency = attributes
                    .get("FREQ")
                    .cloned()
                    .ok_or("NSDP Series is missing FREQ")?;
                let unit_mult = attributes
                    .get("UNIT_MULT")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
                let base_period = attributes.get("BASE_PER").cloned();
                context = Some(SeriesContext {
                    indicator,
                    frequency,
                    unit_mult,
                    base_period,
                });
            }
            Event::Empty(element) | Event::Start(element)
                if element.local_name().as_ref() == b"Obs" =>
            {
                let Some(series) = context.as_ref() else {
                    return Err("NSDP Obs appeared outside Series".into());
                };
                let values = attributes(&reader, &element)?;
                let period = values
                    .get("TIME_PERIOD")
                    .cloned()
                    .ok_or("NSDP Obs is missing TIME_PERIOD")?;
                let value = values
                    .get("OBS_VALUE")
                    .cloned()
                    .ok_or("NSDP Obs is missing OBS_VALUE")?;
                let series_id = format!("nsdp:{stem}:{}:{}", series.indicator, series.frequency);
                let (label, kind, unit, precision) =
                    metadata(&series.indicator, &file.unit_currency, series.unit_mult);
                by_series
                    .entry(series_id.clone())
                    .or_insert_with(|| SeriesInput {
                        series_id: series_id.clone(),
                        source_id: "nsdp_sdmx".into(),
                        label_en: label.into(),
                        label_ar: None,
                        freq: series.frequency.clone(),
                        value_kind: kind.into(),
                        unit: Some(unit),
                        scale: series.unit_mult,
                        base_period: series.base_period.clone(),
                        display_precision: precision,
                        publisher: "Saudi Arabia NSDP (Ministry of Finance)".into(),
                        publisher_ar: Some("صفحة البيانات الوطنية الموجزة (وزارة المالية)".into()),
                        aggregator: None,
                        publisher_link: Some(
                            "https://mof.gov.sa/en/NSDP/Pages/statistics.aspx".into(),
                        ),
                        facets_json: "{}".into(),
                        notes_json: "[]".into(),
                        cadence: file
                            .cadence
                            .clone()
                            .unwrap_or_else(|| default_cadence.into()),
                        grace: file.grace.clone().unwrap_or_else(|| default_grace.into()),
                    });
                observations.push(ObservationInput {
                    series_id,
                    period: period.clone(),
                    value,
                    snapshot_sha256: snapshot_sha256.into(),
                    locator: format!("{}:{}:{period}", series.indicator, series.frequency),
                });
            }
            Event::End(element) if element.local_name().as_ref() == b"Series" => context = None,
            Event::DocType(_) => return Err("DTD is not permitted in NSDP files".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if by_series.is_empty() || observations.is_empty() {
        return Err("NSDP file contained no series observations".into());
    }
    Ok(ParsedSource {
        publisher_as_of: prepared,
        series: by_series.into_values().collect(),
        observations,
    })
}

fn attributes(
    reader: &Reader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let key = String::from_utf8_lossy(attribute.key.local_name().as_ref()).into_owned();
        let value = attribute
            .decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|error| error.to_string())?
            .into_owned();
        values.insert(key, value);
    }
    Ok(values)
}

fn metadata(
    indicator: &str,
    currency: &str,
    scale: i32,
) -> (&'static str, &'static str, String, u32) {
    match indicator {
        "PCPI_IX" => (
            "Consumer price index",
            "index",
            "index (2023 = 100)".into(),
            1,
        ),
        "PWPI_IX" => ("Wholesale price index", "index", "index".into(), 1),
        "FIRA_PA" => ("Repo rate", "percent", "%".into(), 2),
        "FPOLM_PA" => ("Reverse repo rate", "percent", "%".into(), 2),
        "LUR_Y_GE15_PT" => ("Unemployment rate", "percent", "%".into(), 2),
        "FSANL_PT" => ("Bank non-performing loan ratio", "percent", "%".into(), 2),
        _ if indicator.ends_with("_IX") => ("Saudi statistical index", "index", "index".into(), 1),
        _ if indicator.ends_with("_PT") || indicator.ends_with("_PA") => {
            ("Saudi statistical rate", "percent", "%".into(), 2)
        }
        _ if indicator.ends_with("_XDC") => (
            "Saudi statistical amount",
            "amount",
            format!("{currency} {}", scale_label(scale)),
            0,
        ),
        _ => (
            "Saudi statistical series",
            "amount",
            format!("{currency} {}", scale_label(scale)),
            2,
        ),
    }
}

fn scale_label(scale: i32) -> &'static str {
    match scale {
        3 => "thousand",
        6 => "million",
        9 => "billion",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, currency: &str) -> NsdpFileSpec {
        NsdpFileSpec {
            name: name.into(),
            unit_currency: currency.into(),
            cadence: None,
            grace: None,
        }
    }

    fn wrap(series: &str) -> String {
        format!(
            r#"<message:StructureSpecificData xmlns:message="urn:sdmx:org.sdmx.infomodel.message:2.1"><message:Header><message:Prepared>2026-08-31T00:00:00</message:Prepared></message:Header><DataSet>{series}</DataSet></message:StructureSpecificData>"#
        )
    }

    #[test]
    fn frequency_and_currency_are_part_of_identity() {
        let xml = wrap(
            r#"<Series INDICATOR="TB_XDC" FREQ="A" UNIT_MULT="6"><Obs TIME_PERIOD="2025" OBS_VALUE="1"/></Series><Series INDICATOR="TB_XDC" FREQ="M" UNIT_MULT="6"><Obs TIME_PERIOD="2026-07" OBS_VALUE="3830.223893"/></Series>"#,
        );
        let parsed = parse(
            xml.as_bytes(),
            "hash",
            &file("MET_Saudi_Arabia_USD.XML", "USD"),
            "P1M",
            "P21D",
        )
        .unwrap();
        assert_eq!(parsed.series.len(), 2);
        assert!(
            parsed
                .series
                .iter()
                .all(|series| series.unit.as_deref().unwrap().starts_with("USD"))
        );
        assert!(
            parsed
                .series
                .iter()
                .any(|series| series.series_id.ends_with(":A"))
        );
        assert!(
            parsed
                .series
                .iter()
                .any(|series| series.series_id.ends_with(":M"))
        );
    }

    #[test]
    fn trims_codes_and_labels_wholesale_not_producer_prices() {
        let xml = wrap(
            r#"<Series INDICATOR="LE_PLP_RATE " FREQ="Q"><Obs TIME_PERIOD="2026-Q2" OBS_VALUE="50"/></Series><Series INDICATOR="PWPI_IX" FREQ="M"><Obs TIME_PERIOD="2026-08" OBS_VALUE="100"/></Series>"#,
        );
        let parsed = parse(
            xml.as_bytes(),
            "hash",
            &file("PPI_Saudi_Arabia.xml", "SAR"),
            "P1M",
            "P21D",
        )
        .unwrap();
        assert!(
            parsed
                .series
                .iter()
                .any(|series| series.series_id.contains(":LE_PLP_RATE:Q"))
        );
        assert_eq!(
            parsed
                .series
                .iter()
                .find(|series| series.series_id.contains("PWPI_IX"))
                .unwrap()
                .label_en,
            "Wholesale price index"
        );
    }

    #[test]
    fn guaranteed_debt_code_is_kept_literal_not_named_total() {
        let xml = wrap(
            r#"<Series INDICATOR="SAU_CGD_TD_XDC" FREQ="Q" UNIT_MULT="6"><Obs TIME_PERIOD="2026-Q2" OBS_VALUE="0"/></Series>"#,
        );
        let parsed = parse(
            xml.as_bytes(),
            "hash",
            &file("CGD_Saudi_Arabia.xml", "SAR"),
            "P1M",
            "P21D",
        )
        .unwrap();
        assert_ne!(parsed.series[0].label_en, "Total government debt");
        assert_eq!(parsed.observations[0].value, "0");
    }
}

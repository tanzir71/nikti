use std::collections::{BTreeMap, BTreeSet};

use quick_xml::{Reader, XmlVersion, events::Event};

use crate::coverage::{RawTable, ReadTables};

pub fn read(body: &[u8]) -> Result<ReadTables, String> {
    let mut reader = Reader::from_reader(body);
    let decoder = reader.decoder();
    let mut series = BTreeMap::<String, String>::new();
    let mut headers = BTreeSet::from(["period".to_owned(), "value".to_owned()]);
    let mut records = Vec::<BTreeMap<String, String>>::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) | Ok(Event::Empty(event)) => {
                let local = event.local_name();
                if local.as_ref() == b"Series" {
                    series.clear();
                    for attribute in event.attributes().flatten() {
                        let key = String::from_utf8_lossy(attribute.key.local_name().as_ref())
                            .into_owned();
                        let value = attribute
                            .decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)
                            .map_err(|error| error.to_string())?
                            .into_owned();
                        headers.insert(key.clone());
                        series.insert(key, value);
                    }
                } else if local.as_ref() == b"Obs" {
                    let mut record = series.clone();
                    for attribute in event.attributes().flatten() {
                        let key = attribute.key.local_name();
                        let value = attribute
                            .decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)
                            .map_err(|error| error.to_string())?
                            .into_owned();
                        match key.as_ref() {
                            b"TIME_PERIOD" => {
                                record.insert("period".into(), value);
                            }
                            b"OBS_VALUE" => {
                                record.insert("value".into(), value);
                            }
                            _ => {}
                        }
                    }
                    if record.contains_key("period") && record.contains_key("value") {
                        records.push(record);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => return Err(format!("invalid SDMX-ML: {error}")),
        }
    }
    if records.is_empty() {
        return Err("SDMX document contains no observations".into());
    }
    let headers = headers.into_iter().collect::<Vec<_>>();
    let mut rows = vec![headers.clone()];
    rows.extend(records.into_iter().map(|record| {
        headers
            .iter()
            .map(|header| record.get(header).cloned().unwrap_or_default())
            .collect()
    }));
    Ok(ReadTables {
        tables: vec![RawTable {
            sheet: None,
            rows,
            footnote_rows: Vec::new(),
        }],
        hidden_sheets: Vec::new(),
        encoding: Some("utf-8".into()),
    })
}

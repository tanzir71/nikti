use super::super::connector::ConnectorError;
use quick_xml::{Reader, events::Event};
use std::collections::BTreeMap;

#[derive(Debug)]
pub(crate) struct XmlRecord {
    pub values: BTreeMap<String, Vec<String>>,
}

impl XmlRecord {
    pub fn first(&self, keys: &[&str]) -> Option<&str> {
        keys.iter()
            .find_map(|key| {
                self.values
                    .get(*key)
                    .and_then(|values| values.first())
                    .map(String::as_str)
            })
            .filter(|value| !value.trim().is_empty())
    }
    pub fn all(&self, keys: &[&str]) -> Vec<String> {
        keys.iter()
            .flat_map(|key| self.values.get(*key).into_iter().flatten())
            .filter(|value| !value.trim().is_empty())
            .cloned()
            .collect()
    }
}

pub(crate) fn records(bytes: &[u8], entry_tags: &[&str]) -> Result<Vec<XmlRecord>, ConnectorError> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut active: Option<(String, usize, BTreeMap<String, Vec<String>>)> = None;
    let mut stack = Vec::<String>::new();
    let mut output = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                let tag = local(event.name().as_ref());
                stack.push(tag.clone());
                if active.is_none()
                    && entry_tags
                        .iter()
                        .any(|candidate| tag.eq_ignore_ascii_case(candidate))
                {
                    active = Some((tag, stack.len(), BTreeMap::new()));
                }
            }
            Ok(Event::Text(text)) => {
                if let (Some((_, _, values)), Some(tag)) = (active.as_mut(), stack.last()) {
                    let value = text
                        .xml_content(quick_xml::XmlVersion::Implicit1_0)
                        .map_err(|error| ConnectorError::ShapeDrift(error.to_string()))?
                        .trim()
                        .to_owned();
                    if !value.is_empty() {
                        values.entry(tag.clone()).or_default().push(value);
                    }
                }
            }
            Ok(Event::End(event)) => {
                let tag = local(event.name().as_ref());
                if active.as_ref().is_some_and(|(entry, depth, _)| {
                    entry.eq_ignore_ascii_case(&tag) && *depth == stack.len()
                }) {
                    let (_, _, values) = active.take().expect("active record");
                    output.push(XmlRecord { values });
                }
                stack.pop();
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => return Err(ConnectorError::ShapeDrift(error.to_string())),
        }
    }
    if output.is_empty() {
        return Err(ConnectorError::ShapeDrift(
            "sanctions XML contains no list records".into(),
        ));
    }
    Ok(output)
}

fn local(name: &[u8]) -> String {
    let value = String::from_utf8_lossy(name);
    value.rsplit(':').next().unwrap_or(&value).to_owned()
}

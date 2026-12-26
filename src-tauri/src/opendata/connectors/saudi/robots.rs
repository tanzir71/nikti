#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    allow: bool,
    pattern: String,
}

/// Evaluate the robots.txt groups that apply to the public-reference client.
/// A named product group wins over `*`; within a group, the longest
/// matching Allow/Disallow rule wins and Allow wins ties.
pub fn path_allowed(body: &str, path: &str) -> bool {
    let groups = parse(body);
    let named = groups
        .iter()
        .filter(|(agents, _)| agents.iter().any(|agent| agent == crate::brand::ID))
        .flat_map(|(_, rules)| rules.iter())
        .collect::<Vec<_>>();
    let rules = if named.is_empty() {
        groups
            .iter()
            .filter(|(agents, _)| agents.iter().any(|agent| agent == "*"))
            .flat_map(|(_, rules)| rules.iter())
            .collect::<Vec<_>>()
    } else {
        named
    };
    rules
        .into_iter()
        .filter(|rule| !rule.pattern.is_empty() && pattern_matches(&rule.pattern, path))
        .max_by(|left, right| {
            pattern_weight(&left.pattern)
                .cmp(&pattern_weight(&right.pattern))
                .then_with(|| left.allow.cmp(&right.allow))
        })
        .is_none_or(|rule| rule.allow)
}

fn parse(body: &str) -> Vec<(Vec<String>, Vec<Rule>)> {
    let mut groups = Vec::<(Vec<String>, Vec<Rule>)>::new();
    let mut agents = Vec::new();
    let mut rules = Vec::new();
    for raw in body.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if key == "user-agent" {
            if !rules.is_empty() {
                groups.push((std::mem::take(&mut agents), std::mem::take(&mut rules)));
            }
            agents.push(value.to_ascii_lowercase());
        } else if matches!(key.as_str(), "allow" | "disallow") && !agents.is_empty() {
            rules.push(Rule {
                allow: key == "allow",
                pattern: value.to_owned(),
            });
        }
    }
    if !agents.is_empty() {
        groups.push((agents, rules));
    }
    groups
}

fn pattern_weight(pattern: &str) -> usize {
    pattern
        .chars()
        .filter(|character| !matches!(character, '*' | '$'))
        .count()
}

fn pattern_matches(pattern: &str, path: &str) -> bool {
    let anchored = pattern.ends_with('$');
    let pattern = pattern.trim_end_matches('$');
    let parts = pattern.split('*').collect::<Vec<_>>();
    let mut cursor = 0usize;
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        let Some(relative) = path[cursor..].find(part) else {
            return false;
        };
        if index == 0 && !pattern.starts_with('*') && relative != 0 {
            return false;
        }
        cursor += relative + part.len();
    }
    !anchored || cursor == path.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disallow_and_longer_allow_are_honoured() {
        let robots = "User-agent: *\nDisallow: /private/\nAllow: /private/public/\n";
        assert!(!path_allowed(robots, "/private/report.pdf"));
        assert!(path_allowed(robots, "/private/public/report.pdf"));
        assert!(path_allowed(robots, "/open/report.pdf"));
    }

    #[test]
    fn named_group_wins_and_root_disallow_blocks() {
        let robots = concat!("User-agent: *\nAllow: /\n\nUser-agent: ", crate::brand::product_name!(), "\nDisallow: /\n");
        assert!(!path_allowed(robots, "/tesseract/data.jsonrecords"));
    }

    #[test]
    fn empty_disallow_allows_everything() {
        assert!(path_allowed(
            "User-agent: *\nDisallow:\n",
            "/en/NSDP/SDMX/CPI.xml"
        ));
    }
}

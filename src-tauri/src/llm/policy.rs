use std::{collections::BTreeMap, net::IpAddr};

use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderTier {
    Local,
    Cloud,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataClass {
    Pseudonymized,
    Confidential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallSite {
    Resolve,
    ProviderPreflight,
    ThreadConversation,
    FindingNarration,
    Grounding,
    SkillSelection,
    SkillPlanning,
    SkillNarration,
    DocumentSlot,
    FileInsight,
    CallScreen,
    PilotPlanning,
    ClaimExtraction,
    RelationshipExtraction,
    EntailmentJudgement,
    PortfolioMembership,
    Choose,
    Phrase,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloudPolicy {
    pub allowed_host: Option<String>,
    pub confidential_cloud_enabled: bool,
}

impl CloudPolicy {
    pub fn allows(&self, url: &Url) -> bool {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && self
                .allowed_host
                .as_deref()
                .zip(url.host_str())
                .is_some_and(|(allowed, host)| allowed.eq_ignore_ascii_case(host))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDecision {
    pub tier: ProviderTier,
}

pub fn authorize(
    base_url: &Url,
    data_class: DataClass,
    call_site: CallSite,
    policy: &CloudPolicy,
) -> Result<PolicyDecision, PolicyError> {
    // The usual local provider tier also includes a private LAN. A
    // transcript or Pilot request may only reach this device.
    if call_site == CallSite::PilotPlanning && !on_device(base_url) {
        return Err(PolicyError::PilotOnDeviceOnly);
    }
    if call_site == CallSite::CallScreen && !on_device(base_url) {
        return Err(PolicyError::CallScreenOnDeviceOnly);
    }
    let tier = derive_provider_tier(base_url);
    if tier == ProviderTier::Local {
        return Ok(PolicyDecision { tier });
    }
    if !policy.allows(base_url) {
        return Err(PolicyError::CloudDisabled);
    }
    if call_site == CallSite::FileInsight {
        return Err(PolicyError::LocalInsightOnly);
    }
    if call_site == CallSite::PortfolioMembership {
        return Err(PolicyError::PortfolioDataCannotLeaveDevice);
    }
    if data_class == DataClass::Confidential && !policy.confidential_cloud_enabled {
        return Err(PolicyError::ConfidentialCloudRefused);
    }
    Ok(PolicyDecision { tier })
}

pub(crate) fn on_device(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
}

pub fn derive_provider_tier(base_url: &Url) -> ProviderTier {
    let Some(host) = base_url.host_str() else {
        return ProviderTier::Cloud;
    };
    if host.eq_ignore_ascii_case("localhost") {
        return ProviderTier::Local;
    }
    if let Ok(address) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        let private = match address {
            IpAddr::V4(address) => {
                address.is_loopback() || address.is_private() || address.is_link_local()
            }
            IpAddr::V6(address) => {
                address.is_loopback()
                    || address.is_unique_local()
                    || address.is_unicast_link_local()
            }
        };
        return if private {
            ProviderTier::Local
        } else {
            ProviderTier::Cloud
        };
    }
    ProviderTier::Cloud
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedEntity {
    pub token: String,
    pub names: Vec<String>,
    pub cr_numbers: Vec<String>,
    pub tadawul_symbols: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PseudonymizedPayload {
    pub text: String,
    pub local_mapping: BTreeMap<String, String>,
}

pub fn pseudonymize(
    input: &str,
    entities: &[ProtectedEntity],
) -> Result<PseudonymizedPayload, PolicyError> {
    let mut replacements = Vec::new();
    let mut mapping = BTreeMap::new();
    for (index, entity) in entities.iter().enumerate() {
        let placeholder = format!("[E{}]", index + 1);
        mapping.insert(placeholder.clone(), entity.token.clone());
        for value in entity
            .names
            .iter()
            .chain(&entity.cr_numbers)
            .chain(&entity.tadawul_symbols)
            .chain(std::iter::once(&entity.token))
        {
            if !value.trim().is_empty() {
                replacements.push((value.clone(), placeholder.clone()));
            }
        }
    }
    replacements.sort_by(|left, right| {
        right
            .0
            .len()
            .cmp(&left.0.len())
            .then_with(|| left.0.cmp(&right.0))
    });

    let mut text = input.to_string();
    for (protected, placeholder) in &replacements {
        text = replace_case_insensitive(&text, protected, placeholder);
    }
    let lowercase = text.to_lowercase();
    if let Some((leak, _)) = replacements
        .iter()
        .find(|(protected, _)| lowercase.contains(&protected.to_lowercase()))
    {
        return Err(PolicyError::PseudonymizationLeak(leak.clone()));
    }
    Ok(PseudonymizedPayload {
        text,
        local_mapping: mapping,
    })
}

fn replace_case_insensitive(input: &str, needle: &str, replacement: &str) -> String {
    let pattern = regex::RegexBuilder::new(&regex::escape(needle))
        .case_insensitive(true)
        .build()
        .expect("escaped literal is a valid regex");
    pattern.replace_all(input, replacement).into_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    #[error("cloud inference is disabled for this host")]
    CloudDisabled,
    #[error("confidential data cannot reach a cloud provider without explicit permission")]
    ConfidentialCloudRefused,
    #[error("portfolio membership can never reach a cloud provider")]
    PortfolioDataCannotLeaveDevice,
    #[error("file insight excerpts require a local model")]
    LocalInsightOnly,
    #[error("call screening requires a model on this device")]
    CallScreenOnDeviceOnly,
    #[error("Pilot planning requires a model on this device")]
    PilotOnDeviceOnly,
    #[error("pseudonymization left protected value in outbound payload: {0}")]
    PseudonymizationLeak(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pilot_cannot_use_a_lan_or_allowed_cloud_model() {
        let policy = CloudPolicy {
            allowed_host: Some("models.example".into()),
            confidential_cloud_enabled: true,
        };
        let check = |address: &str| authorize(
            &Url::parse(address).unwrap(),
            DataClass::Confidential,
            CallSite::PilotPlanning,
            &policy,
        );
        assert!(check("http://127.0.0.1:11434/v1").is_ok());
        for addr in ["http://192.168.1.8/v1", "https://models.example/v1"] {
            assert_eq!(check(addr).unwrap_err(), PolicyError::PilotOnDeviceOnly);
        }
    }

    #[test]
    fn calls_stay_on_the_device_even_if_other_model_access_is_enabled() {
        let policy = CloudPolicy {
            allowed_host: Some("models.example".into()),
            confidential_cloud_enabled: true,
        };
        let allowed = |address: &str| {
            authorize(
                &Url::parse(address).unwrap(),
                DataClass::Confidential,
                CallSite::CallScreen,
                &policy,
            )
        };
        for url in [
            "http://127.0.0.1:1234",
            "http://[::1]:11434/v1",
            "http://localhost:1234",
        ] {
            assert!(allowed(url).is_ok());
        }
        for url in [
            "https://models.example",
            "http://192.168.1.10",
            "http://localhost.example",
            "http://[fd00::1]",
        ] {
            assert_eq!(allowed(url), Err(PolicyError::CallScreenOnDeviceOnly));
        }
    }

    #[test]
    fn cloud_permission_is_for_one_exact_https_host_only() {
        let policy = CloudPolicy {
            allowed_host: Some("models.example".into()),
            ..Default::default()
        };
        let request = |url: &str, site| {
            authorize(
                &Url::parse(url).unwrap(),
                DataClass::Pseudonymized,
                site,
                &policy,
            )
        };
        assert!(request("https://models.example/v1", CallSite::ProviderPreflight).is_ok());
        for url in [
            "https://sub.models.example",
            "https://models.example.invalid",
            "http://models.example",
            "https://models.example@other.example",
        ] {
            assert_eq!(
                request(url, CallSite::ProviderPreflight),
                Err(PolicyError::CloudDisabled)
            );
        }
        assert_eq!(
            request("https://models.example", CallSite::PortfolioMembership),
            Err(PolicyError::PortfolioDataCannotLeaveDevice)
        );
        assert_eq!(
            request("https://models.example", CallSite::FileInsight),
            Err(PolicyError::LocalInsightOnly)
        );
        assert_eq!(
            derive_provider_tier(&Url::parse("http://[::1]/v1").unwrap()),
            ProviderTier::Local
        );
    }

    #[test]
    fn provider_tier_is_derived_from_url() {
        assert_eq!(
            derive_provider_tier(&Url::parse("http://127.0.0.1:1234/v1").unwrap()),
            ProviderTier::Local
        );
        assert_eq!(
            derive_provider_tier(&Url::parse("http://192.168.1.5:8000/v1").unwrap()),
            ProviderTier::Local
        );
        assert_eq!(
            derive_provider_tier(&Url::parse("https://openrouter.ai/api/v1").unwrap()),
            ProviderTier::Cloud
        );
        assert_eq!(
            derive_provider_tier(&Url::parse("https://lm-studio.example.com/v1").unwrap()),
            ProviderTier::Cloud
        );
    }

    #[test]
    fn confidential_call_cannot_reach_cloud_by_default() {
        let policy = CloudPolicy {
            allowed_host: Some("openrouter.ai".into()),
            confidential_cloud_enabled: false,
        };
        let result = authorize(
            &Url::parse("https://openrouter.ai/api/v1").unwrap(),
            DataClass::Confidential,
            CallSite::ClaimExtraction,
            &policy,
        );
        assert_eq!(result.unwrap_err(), PolicyError::ConfidentialCloudRefused);
    }

    #[test]
    fn local_features_do_not_require_cloud_configuration() {
        let result = authorize(
            &Url::parse("http://localhost:1234/v1").unwrap(),
            DataClass::Confidential,
            CallSite::ClaimExtraction,
            &CloudPolicy::default(),
        )
        .unwrap();
        assert_eq!(result.tier, ProviderTier::Local);
    }

    #[test]
    fn pseudonymization_removes_names_cr_numbers_and_symbols() {
        let payload = pseudonymize(
            "Alpha Trading LLC (CR 1010457789, 2222) reports revenue from شركة بيتا التجارية.",
            &[
                ProtectedEntity {
                    token: "alpha".into(),
                    names: vec!["Alpha Trading LLC".into()],
                    cr_numbers: vec!["1010457789".into()],
                    tadawul_symbols: vec!["2222".into()],
                },
                ProtectedEntity {
                    token: "beta".into(),
                    names: vec!["شركة بيتا التجارية".into()],
                    cr_numbers: vec![],
                    tadawul_symbols: vec![],
                },
            ],
        )
        .unwrap();
        assert_eq!(
            payload.text,
            "[E1] (CR [E1], [E1]) reports revenue from [E2]."
        );
        for protected in [
            "Alpha Trading LLC",
            "1010457789",
            "2222",
            "شركة بيتا التجارية",
        ] {
            assert!(!payload.text.contains(protected));
        }
    }
}

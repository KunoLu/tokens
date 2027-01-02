//! Attribute existing Codex messages, never count the gateway as another client.
use super::{CostSource, UnifiedMessage};
use crate::{
    pricing::PricingService,
    speed::{InferenceSpeed, SpeedSource},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::BufReader,
    path::PathBuf,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub requested: String,
    pub tier: String,
}

impl Route {
    pub fn nonstandard_tier(&self) -> Option<&str> {
        match self.tier.as_str() {
            "" | "default" | "standard" => None,
            tier => Some(tier),
        }
    }
}

pub(crate) fn is_route(model: &str) -> bool {
    model.starts_with("group/") || model.starts_with("auto/")
}

// Only the response object ID sent to the client is shared with Codex.
// `rid` is the upstream request ID, not an alternative join key.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Record {
    agent: String,
    source: String,
    status: u16,
    rejected: bool,
    err: String,
    req: String,
    provider: String,
    model: String,
    served: String,
    tier_served: String,
}

fn identifier(value: &str) -> bool {
    value.len() <= 128
        && value.split("/").all(|segment| {
            !matches!(segment, "" | "." | "..")
                && !segment.ends_with(":")
                && !matches!(segment.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic())
                && segment
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-._:+".contains(&c))
        })
}

impl Record {
    fn apply(self, message: &mut UnifiedMessage, pricing: Option<&PricingService>) {
        // Magpie logs auto/glm-5.3 as group/auto-glm-5-3 (autoref_test.go).
        // This checks a response-ID match, never derives the served model.
        let requested = &message.model_id;
        if !is_route(requested) {
            return;
        }
        let same_route = self.req == *requested
            || requested.strip_prefix("auto/").is_some_and(|name| {
                self.req == format!("group/auto-{}", name.to_ascii_lowercase().replace('.', "-"))
            });
        let model = if self.served.is_empty() {
            self.model
        } else {
            self.served
        };
        if self.agent != "codex"
            || !self.source.is_empty()
            || self.rejected
            || !self.err.is_empty()
            || !(200..300).contains(&self.status)
            || !same_route
            || !identifier(requested)
            || !identifier(&self.provider)
            || self.provider.contains('/')
            || !identifier(&model)
            || crate::pricing::lookup::is_routing_label(&model)
        {
            return;
        }
        let requested = std::mem::replace(&mut message.model_id, model);
        message.provider_id = self.provider;
        if !self.tier_served.is_empty() {
            message.inference_speed =
                InferenceSpeed::codex(Some(&self.tier_served)).map(|speed| InferenceSpeed {
                    source: SpeedSource::Reported,
                    ..speed
                });
        }
        message.route = Some(Box::new(Route {
            requested,
            tier: self.tier_served,
        }));
        if !message.has_authoritative_cost() {
            message.cost = 0.0;
            message.cost_source = CostSource::Unknown;
            crate::apply_pricing_if_available(message, pricing);
        }
    }
}

#[test]
fn canonical_auto_group_keeps_original_route_and_reported_cost() {
    let mut msg = UnifiedMessage::new(
        "codex",
        "auto/gpt-6.1-sol",
        "magpie",
        "session",
        0,
        Default::default(),
        1.25,
    );
    msg.mark_provider_reported_cost();
    let record = |req: &str| Record {
        agent: "codex".into(),
        provider: "codex".into(),
        status: 200,
        req: req.into(),
        served: "gpt-6-astra".into(),
        ..Default::default()
    };
    record("group/another").apply(&mut msg, None);
    assert!(msg.route.is_none());
    record("group/auto-gpt-6-1-sol").apply(&mut msg, None);
    assert_eq!(msg.model_id, "gpt-6-astra");
    assert_eq!(msg.route.unwrap().requested, "auto/gpt-6.1-sol");
    assert_eq!(msg.cost, 1.25);
}

#[test]
fn invalid_ledger_rows_keep_the_requested_route() {
    let row = serde_json::json!({
        "agent": "codex", "status": 200, "req": "group/primary",
        "provider": "openai", "served": "gpt-5"
    });
    for (field, value) in [
        ("status", serde_json::json!(503)),
        ("rejected", serde_json::json!(true)),
        ("err", serde_json::json!("request failed")),
        ("source", serde_json::json!("diagnostic")),
        ("agent", serde_json::json!("claude")),
        ("req", serde_json::json!("group/unrelated")),
        ("served", serde_json::json!("group/recursive")),
        ("served", serde_json::json!("/Users/local/pricing.json")),
        ("provider", serde_json::json!("C:/Users/local")),
    ] {
        let mut rejected = row.clone();
        rejected[field] = value;
        let mut message = UnifiedMessage::new(
            "codex",
            "group/primary",
            "magpie",
            "session",
            0,
            Default::default(),
            0.0,
        );
        serde_json::from_value::<Record>(rejected)
            .unwrap()
            .apply(&mut message, None);
        assert_eq!(
            (&*message.model_id, &*message.provider_id),
            ("group/primary", "magpie")
        );
        assert!(message.route.is_none(), "{field}");
    }
}

/// Rollout copies share a dedup key. Conflicting evidence for the same key
/// must stay ambiguous across cache hits, appends and cross-file merges.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Responses(HashMap<String, ResponseEvidence>);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct ResponseEvidence {
    ids: BTreeSet<String>,
    turn_conflict: bool,
}

impl Responses {
    pub fn record(&mut self, key: String, id: String, turn_conflict: bool) {
        let evidence = self.0.entry(key).or_default();
        if !id.trim().is_empty() {
            evidence.ids.insert(id);
        }
        evidence.turn_conflict |= turn_conflict;
    }

    pub fn merge(&mut self, other: Self) {
        for (key, other) in other.0 {
            let evidence = self.0.entry(key).or_default();
            evidence.ids.extend(other.ids);
            evidence.turn_conflict |= other.turn_conflict;
        }
    }

    pub fn resolve(
        self,
        messages: &mut [UnifiedMessage],
        home: &str,
        use_env: bool,
        pricing: Option<&PricingService>,
    ) {
        if self.0.is_empty() {
            return;
        }
        let config = use_env
            .then(|| std::env::var_os("XDG_CONFIG_HOME"))
            .flatten()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| PathBuf::from(home).join(".config"));
        let path = config.join("magpie/usage.jsonl");
        let mut candidates = HashMap::new();
        for (index, message) in messages.iter().enumerate() {
            let Some(evidence) = message.dedup_key.as_ref().and_then(|key| self.0.get(key)) else {
                continue;
            };
            // Keep conflicting IDs in the exclusion set even if this message
            // cannot be attributed. A different message may also claim one.
            let eligible =
                !evidence.turn_conflict && evidence.ids.len() == 1 && is_route(&message.model_id);
            for id in &evidence.ids {
                candidates
                    .entry(id.as_str())
                    .and_modify(|slot| *slot = None)
                    .or_insert_with(|| eligible.then_some(index));
            }
        }
        if !candidates.values().any(Option::is_some) {
            return;
        }
        if !path.is_file() {
            return;
        }
        let Ok(file) = File::open(&path) else {
            return;
        };
        let mut matches = HashMap::new();
        let result = super::utils::read_json_lines(&mut BufReader::new(file), &mut |_, line| {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                return;
            };
            let Some(id) = value.get("response_id").and_then(serde_json::Value::as_str) else {
                return;
            };
            if let Some(&Some(index)) = candidates.get(id) {
                // Even an unusable row rules out a unique response match.
                matches
                    .entry(index)
                    .and_modify(|slot| *slot = None)
                    .or_insert_with(|| serde_json::from_value::<Record>(value).ok());
            }
        });
        // A read failure can hide a second record for a response ID.
        if result.is_err() {
            return;
        }
        for (index, row) in matches {
            if let Some(row) = row {
                row.apply(&mut messages[index], pricing);
            }
        }
    }
}

#[test]
fn conflicting_rollout_copy_vetoes_response_in_either_merge_order() {
    let mut accepted = Responses::default();
    accepted.record("dedup".into(), "same-id".into(), false);
    let mut conflicting = Responses::default();
    conflicting.record("dedup".into(), "same-id".into(), true);

    let mut reverse = conflicting.clone();
    reverse.merge(accepted.clone());
    accepted.merge(conflicting);

    assert_eq!(accepted, reverse);
    assert!(accepted.0["dedup"].turn_conflict);
    assert_eq!(
        accepted.0["dedup"].ids,
        BTreeSet::from(["same-id".to_string()])
    );
}

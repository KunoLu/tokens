//! Mistral Vibe and vibe-acp share a unified journal. A generation's manifest
//! timestamps the journal segment by path, not by generation number.

use super::utils::{
    for_each_json_line, parse_timestamp_str, read_file_or_none, split_inclusive_usage,
};
use super::{normalize_workspace_key, workspace_label_from_key, UnifiedMessage};
use serde_json::Value;
use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// The cache and parser must see exactly the same set of rotating files.
pub(crate) fn vibe_related_paths(meta: &Path) -> Vec<(String, PathBuf)> {
    let Some(root) = meta.parent() else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for (dir, depth) in [("generations", 2), ("journal", 1)] {
        for entry in WalkDir::new(root.join(dir))
            .follow_root_links(false)
            .min_depth(depth)
            .max_depth(depth)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let matches = if dir == "journal" {
                path.extension().is_some_and(|ext| ext == "jsonl")
            } else {
                entry.file_name() == "manifest.json"
            };
            if !matches {
                continue;
            }
            if let Ok(relative) = path.strip_prefix(root) {
                let key = relative.to_string_lossy().replace('\\', "/");
                files.push((key, entry.into_path()));
            }
        }
    }
    files.sort_unstable();
    files
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&read_file_or_none(path)?).ok()
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

pub fn parse_vibe_session(path: &Path) -> Vec<UnifiedMessage> {
    let Some(meta) = read_json(path) else {
        return Vec::new();
    };
    let session_id = text(&meta["session_id"]);
    let Some(session) = session_id.or_else(|| path.parent()?.file_name()?.to_str()) else {
        return Vec::new();
    };
    let config = &meta["config"];
    // active_model is a local configuration alias, even when it looks like a model ID.
    let model = text(&config["model_name"]).unwrap_or("unknown");
    let provider = text(&config["provider"])
        .or_else(|| crate::provider_identity::inferred_provider_from_model_delimited(model))
        .unwrap_or("unknown");
    let workspace = text(&meta["origin_directory"]).and_then(normalize_workspace_key);
    let fallback = ["start_time", "end_time"]
        .into_iter()
        .find_map(|key| text(&meta[key]).and_then(parse_timestamp_str));

    let files = vibe_related_paths(path);
    let mut timestamps = HashMap::new();
    for (_, manifest) in files
        .iter()
        .filter(|(key, _)| key.starts_with("generations/"))
    {
        let Some(data) = read_json(manifest) else {
            continue;
        };
        // Match against discovered files only; never open a path from the manifest.
        if let (Some(segment), Some(time)) = (
            text(&data["recovery_journal_segment"]["path"]),
            text(&data["created_at"]).and_then(parse_timestamp_str),
        ) {
            timestamps.insert(segment.replace('\\', "/"), time);
        }
    }

    let mut messages = Vec::new();
    let mut seen = HashSet::new();
    let mut journals: Vec<_> = files
        .into_iter()
        .filter(|(key, _)| key.starts_with("journal/"))
        .collect();
    // Let dated copies claim their hashes first. Stable chronological order
    // also resolves ties between dated copies without relying on filenames.
    journals.sort_by_key(|(key, _)| match timestamps.get(key) {
        Some(&timestamp) => (false, timestamp),
        None => (true, 0),
    });
    for (key, journal) in journals {
        let manifest_time = timestamps.get(&key).copied();
        let Some(timestamp) = manifest_time.or(fallback) else {
            continue;
        };
        for_each_json_line(&journal, &mut |_, line| {
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                return;
            };
            // The following core_input echoes the same usage with a different hash.
            if record["type"] != "action_result" {
                return;
            }
            let usage = &record["payload"]["result"]["result"]["usage"];
            let count = |key: &str| usage[key].as_i64().unwrap_or_default();
            let tokens = split_inclusive_usage(
                count("input_tokens"),
                count("cached_input_tokens"),
                count("cache_write_tokens"),
                count("output_tokens"),
                count("reasoning_tokens"),
            );
            if tokens.total() == 0 {
                return;
            }
            let record_hash = text(&record["record_sha256"]);
            if record_hash.is_some_and(|hash| !seen.insert(hash.to_owned())) {
                return;
            }
            // Folder names are useful labels, but only an explicit ID proves
            // that records from separate scan roots belong to the same session.
            let dedup_key = session_id.zip(record_hash).map(|(_, hash)| {
                let evidence = if manifest_time.is_some() {
                    "manifest"
                } else {
                    "fallback"
                };
                format!("vibe:{evidence}:{hash}")
            });
            let mut message = UnifiedMessage::new_with_dedup(
                "vibe", model, provider, session, timestamp, tokens, 0.0, dedup_key,
            );
            message.set_workspace(
                workspace.clone(),
                workspace.as_deref().and_then(workspace_label_from_key),
            );
            messages.push(message);
        });
    }
    messages
}

/// Pick a copy after reading the per-file caches. Keep the fallback copy
/// available in its own cache when a manifest-backed copy disappears.
pub(crate) fn dedup_session_copies(
    messages: impl IntoIterator<Item = UnifiedMessage>,
) -> Vec<UnifiedMessage> {
    let mut unique = Vec::new();
    let mut copies = HashMap::new();
    for message in messages {
        let Some((evidence, hash)) = message
            .dedup_key
            .as_deref()
            .and_then(|key| key.strip_prefix("vibe:"))
            .and_then(|key| key.split_once(':'))
        else {
            unique.push(message);
            continue;
        };
        // The manifest dates this record, even if its copy lacks attribution.
        let time_rank = (evidence != "manifest", message.timestamp);
        // Keep model and provider from one observation. Prefer a reported
        // charge, then a known model and provider, with stable time tie-breaks.
        let attribution_rank = (
            !message.has_authoritative_cost(),
            message.model_id == "unknown",
            message.provider_id == "unknown",
            time_rank,
        );
        match copies.entry((message.session_id.clone(), hash.to_owned())) {
            Entry::Vacant(slot) => {
                slot.insert((time_rank, attribution_rank, unique.len()));
                unique.push(message);
            }
            Entry::Occupied(mut slot) => {
                let (best_time, best_attribution, index) = slot.get_mut();
                if attribution_rank < *best_attribution {
                    *best_attribution = attribution_rank;
                    unique[*index] = message;
                }
                *best_time = (*best_time).min(time_rank);
                unique[*index].set_timestamp(best_time.1);
            }
        }
    }
    unique
}

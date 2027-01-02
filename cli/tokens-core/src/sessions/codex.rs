//! Codex CLI session parser
//!
//! Parses JSONL files from `~/.codex/sessions/` and its sibling
//! `~/.codex/archived_sessions/` (where Codex CLI moves older sessions). Both
//! directories share an identical JSONL schema, so a single parser handles
//! both; the scan-root wiring that discovers `archived_sessions` lives in
//! `crate::scanner`. In-file `session_meta` or a standard rollout filename
//! identifies copies of the same thread. A matching basename alone does not
//! identify an otherwise anonymous rollout.
//! Note: This parser has stateful logic to track model and delta calculations.

use super::utils::{
    extract_i64, extract_string, file_modified_timestamp_ms, is_zst_path, parse_timestamp_value,
    session_id_from_path,
};
use super::{magpie, normalize_workspace_key, workspace_label_from_key, UnifiedMessage};
use crate::provider_identity::inferred_provider_from_model;
use crate::speed::InferenceSpeed;
use crate::TokenBreakdown;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::ops::Bound::{Excluded, Included};
use std::path::Path;

/// Agents-tab bucket for a regular interactive Codex thread. Codex stamps each
/// spawned thread with a random `agent_nickname` (a scientist/philosopher
/// name), which is a per-session alias rather than a role, so the parser
/// collapses them to a single name instead of letting every thread become its
/// own Agents row.
pub const CODEX_DEFAULT_AGENT: &str = "Codex";
/// Agents-tab bucket for threads Codex started itself: any `source.subagent`
/// variant, e.g. the `thread_spawn` workers of Ultra mode's orchestrated team.
/// Guardian reviews have their own bucket.
pub const CODEX_SUBAGENT_AGENT: &str = "Codex Subagent";
/// Agents-tab bucket for guardian review threads. Codex tags the same
/// `source.subagent.other: "guardian"` thread `thread_source: "guardian_review"`
/// in newer builds (seen from 0.150) but `"subagent"` in older ones; both land
/// here so the row does not split by Codex version.
pub const CODEX_GUARDIAN_AGENT: &str = "Codex Guardian";
/// Agents-tab bucket for `codex exec` headless runs.
pub const CODEX_HEADLESS_AGENT: &str = "Codex Headless";

/// Codex entry structure (from JSONL files)
#[derive(Debug, Deserialize)]
pub struct CodexEntry {
    #[serde(rename = "type")]
    pub entry_type: String,
    pub timestamp: Option<String>,
    pub payload: Option<CodexPayload>,
}

#[derive(Debug, Deserialize)]
pub struct CodexPayload {
    pub id: Option<String>,
    pub forked_from_id: Option<String>,
    /// `session_meta` only: the client that created the thread. Codex
    /// app-server stamps it from the `initialize` request's `clientInfo.name`,
    /// so a thread OpenClaw drove carries `"openclaw"` here.
    pub originator: Option<String>,
    #[serde(rename = "type")]
    pub payload_type: Option<String>,
    pub model: Option<String>,
    pub model_name: Option<String>,
    pub model_info: Option<CodexModelInfo>,
    pub info: Option<CodexInfo>,
    pub turn_id: Option<String>,
    /// Unix timestamp (seconds) from `task_started` events. Legacy Codex turns
    /// may use UUID v4 ids, so this is their only causal ordering signal.
    /// Confirmed against codex-rs (`TurnStartedEvent::started_at`, serialized
    /// under `task_started`): documented as "Unix timestamp (in seconds)",
    /// `Option<i64>`. Deserialized leniently anyway: int/float values coerce
    /// to `i64`, and any other JSON type (string, object, ...) decodes as
    /// `None` rather than failing the whole `task_started` entry. A strict
    /// `Option<i64>` would make a wrong-typed value reject deserialization of
    /// the entire JSONL line, silently dropping the rest of that payload too.
    #[serde(default, deserialize_with = "deserialize_lenient_i64")]
    pub started_at: Option<i64>,
    pub source: Option<Value>,
    /// Thread origin from session_meta. `"user"` marks a human-initiated fork
    /// (e.g. a VS Code "fork conversation"), which replays parent history but
    /// never emits a `task_started` for the child's own turn.
    pub thread_source: Option<String>,
    /// Current working directory from session_meta.
    pub cwd: Option<String>,
    /// Provider identity from session_meta (e.g. "openai", "azure")
    pub model_provider: Option<String>,
    /// Free-text body of an `event_msg` `user_message` payload. Used to detect
    /// human turn boundaries: real human input is plain text, whereas
    /// system-injected context (`<environment_context>`, `<system-reminder>`,
    /// `<user_instructions>`, …) begins with `<`.
    pub message: Option<String>,
    /// Settings snapshots identify their owner, including in copied fork history.
    pub thread_id: Option<String>,
    pub thread_settings: Option<Value>,
    pub response_id: Option<String>,
    pub usage: Option<CodexTokenUsage>,
}

/// Lenient `Option<i64>` deserializer for `CodexPayload::started_at`. Coerces
/// JSON integers and floats to `i64`; any other type (string, bool, object,
/// array) or `null`/absent decodes as `None` instead of failing the entry.
fn deserialize_lenient_i64<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value.and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_u64().map(|u| u as i64))
            .or_else(|| v.as_f64().map(|f| f as i64))
    }))
}

#[derive(Debug, Deserialize)]
pub struct CodexModelInfo {
    pub slug: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CodexInfo {
    pub model: Option<String>,
    pub model_name: Option<String>,
    pub last_token_usage: Option<CodexTokenUsage>,
    pub total_token_usage: Option<CodexTokenUsage>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct CodexTokenUsage {
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cached_input_tokens: Option<i64>,
    pub cache_read_input_tokens: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_lenient_i64")]
    pub cache_write_input_tokens: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_lenient_i64")]
    pub cache_creation_input_tokens: Option<i64>,
    pub reasoning_output_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
}

impl CodexTokenUsage {
    fn has_breakdown_counters(&self) -> bool {
        matches!(self.input_tokens, Some(0..))
            || matches!(self.output_tokens, Some(0..))
            || matches!(self.cached_input_tokens, Some(0..))
            || matches!(self.cache_read_input_tokens, Some(0..))
            || matches!(self.cache_write_input_tokens, Some(0..))
            || matches!(self.cache_creation_input_tokens, Some(0..))
            || matches!(self.reasoning_output_tokens, Some(0..))
    }

    fn has_counters(&self) -> bool {
        self.has_breakdown_counters() || reported_total_tokens(self).is_some()
    }

    fn is_explicit_zero(&self) -> bool {
        // A subset counter cannot prove zero usage. No reported counter may
        // contradict the aggregate or the pair of primary zero counters.
        (self.total_tokens == Some(0)
            || (self.input_tokens == Some(0) && self.output_tokens == Some(0)))
            && [
                self.input_tokens,
                self.output_tokens,
                self.cached_input_tokens,
                self.cache_read_input_tokens,
                self.cache_write_input_tokens,
                self.cache_creation_input_tokens,
                self.reasoning_output_tokens,
                self.total_tokens,
            ]
            .into_iter()
            .flatten()
            .all(|counter| counter == 0)
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub(crate) struct CodexTotals {
    input: i64,
    output: i64,
    cached: i64,
    cache_write: i64,
    reasoning: i64,
}

impl CodexTotals {
    pub(crate) fn from_usage(usage: &CodexTokenUsage) -> Self {
        let input = usage.input_tokens.unwrap_or(0).max(0);
        let output = usage.output_tokens.unwrap_or(0).max(0);
        let cached = usage
            .cached_input_tokens
            .unwrap_or(0)
            .max(usage.cache_read_input_tokens.unwrap_or(0))
            .max(0);
        let cache_write = usage
            .cache_write_input_tokens
            .unwrap_or(0)
            .max(usage.cache_creation_input_tokens.unwrap_or(0))
            .max(0);

        // Codex's cache counts are subsets of input. TRAE's creation counter
        // can also appear with disjoint input, so normalize to inclusive
        // input before comparing or subtracting cumulative snapshots.
        let input = if usage.cache_creation_input_tokens.is_some() {
            let all_cache = cached.saturating_add(cache_write);
            let extra = input
                .checked_add(output)
                .zip(usage.total_tokens)
                .and_then(|(base, total)| total.checked_sub(base));
            let disjoint = match extra {
                Some(0) => 0,
                Some(extra) if extra == all_cache || extra == cache_write => extra,
                _ if usage.cached_input_tokens.is_none() => all_cache,
                _ => 0,
            };
            input.saturating_add(disjoint)
        } else {
            input
        };
        Self {
            input,
            output,
            cached,
            cache_write,
            reasoning: usage.reasoning_output_tokens.unwrap_or(0).max(0),
        }
    }

    fn delta_from(self, previous: Self) -> Option<Self> {
        if self.input < previous.input
            || self.output < previous.output
            || self.cached < previous.cached
            || self.cache_write < previous.cache_write
            || self.reasoning < previous.reasoning
        {
            return None;
        }

        Some(Self {
            input: self.input - previous.input,
            output: self.output - previous.output,
            cached: self.cached - previous.cached,
            cache_write: self.cache_write - previous.cache_write,
            reasoning: self.reasoning - previous.reasoning,
        })
    }

    fn saturating_add(self, other: Self) -> Self {
        Self {
            input: self.input.saturating_add(other.input),
            output: self.output.saturating_add(other.output),
            cached: self.cached.saturating_add(other.cached),
            cache_write: self.cache_write.saturating_add(other.cache_write),
            reasoning: self.reasoning.saturating_add(other.reasoning),
        }
    }

    fn total(self) -> i64 {
        self.input
            .saturating_add(self.output)
            .saturating_add(self.cached)
            .saturating_add(self.cache_write)
            .saturating_add(self.reasoning)
    }

    fn is_within(self, baseline: Self) -> bool {
        self.input <= baseline.input
            && self.output <= baseline.output
            && self.cached <= baseline.cached
            && self.cache_write <= baseline.cache_write
            && self.reasoning <= baseline.reasoning
    }

    fn looks_like_stale_regression(self, previous: Self, last: Self) -> bool {
        let previous_total = previous.total();
        let current_total = self.total();
        let last_total = last.total();

        if previous_total <= 0 || current_total <= 0 || last_total <= 0 {
            return false;
        }

        // Some Codex token_count snapshots arrive slightly out of order: the cumulative
        // total regresses by roughly one recent increment, then resumes from the true
        // higher watermark on the next row. Treat those as stale snapshots rather than
        // hard resets so we do not count `last_token_usage` twice.
        current_total.saturating_mul(100) >= previous_total.saturating_mul(98)
            || current_total.saturating_add(last_total.saturating_mul(2)) >= previous_total
    }

    pub(crate) fn into_tokens(self) -> TokenBreakdown {
        // Clamp cached to not exceed input to prevent inflated totals when
        // malformed data reports more cached tokens than input tokens.
        let clamped_cached = self.cached.min(self.input).max(0);
        let uncached_input = (self.input - clamped_cached).max(0);
        let clamped_write = self.cache_write.clamp(0, uncached_input);
        // `reasoning_output_tokens` is a SUBSET of `output_tokens`, not a
        // sibling of it: every Codex snapshot satisfies
        // `total_tokens == input_tokens + output_tokens`, with the reasoning
        // count never added on top. `TokenBreakdown` buckets are additive —
        // `total()` sums output and reasoning, and `compute_cost` prices their
        // sum at the output rate — so carrying the raw output through while
        // also filling `reasoning` counted every reasoning token twice and
        // billed it twice. Split it out instead, clamped so a malformed row
        // claiming more reasoning than output cannot drive the bucket negative.
        //
        // This is a Codex-specific correction. Providers that genuinely report
        // reasoning as a disjoint bucket (Gemini's `thoughtsTokenCount` beside
        // `candidatesTokenCount`) must keep feeding it unmodified.
        let clamped_reasoning = self.reasoning.max(0).min(self.output.max(0));
        TokenBreakdown {
            input: uncached_input - clamped_write,
            output: (self.output.max(0) - clamped_reasoning).max(0),
            cache_read: clamped_cached,
            cache_write: clamped_write,
            reasoning: clamped_reasoning,
        }
    }
}

/// Inference speed scoped to the model named by a settings snapshot.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ModelSpeed {
    pub model: String,
    pub speed: InferenceSpeed,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct CodexParseState {
    pub current_model: Option<String>,
    /// Explicit thread selection, scoped to its model. Not a served-tier report.
    #[serde(default)]
    pub selected_speed: Option<ModelSpeed>,
    /// Capture at turn_context so a settings change does not relabel a running turn.
    #[serde(default)]
    pub turn_speed: Option<ModelSpeed>,
    #[serde(default)]
    pub pending_turn_settings: bool,
    #[serde(default)]
    pub current_turn_start_ms: Option<i64>,
    #[serde(default)]
    pub last_accepted_token_timestamp_ms: Option<i64>,
    pub previous_totals: Option<CodexTotals>,
    pub session_is_headless: bool,
    /// Set when session_meta marks a thread Codex started itself (any
    /// `source.subagent` variant, or `thread_source: "subagent"`), as opposed
    /// to a human-initiated fork (`thread_source: "user"`). Guardian reviews
    /// set `session_is_guardian` instead.
    #[serde(default)]
    pub session_is_subagent: bool,
    /// Set when session_meta marks a guardian review thread. Never cleared, so
    /// a later session_meta in the same rollout cannot move its usage back
    /// into the interactive bucket.
    #[serde(default)]
    pub session_is_guardian: bool,
    pub session_id_from_meta: Option<String>,
    pub session_forked_from_id: Option<String>,
    pub forked_child_session_id: Option<String>,
    pub forked_child_replay_session_id: Option<String>,
    pub session_provider: Option<String>,
    pub session_agent: Option<String>,
    pub session_workspace_key: Option<String>,
    pub session_workspace_label: Option<String>,
    pub forked_child_waiting_for_turn_context: bool,
    pub forked_child_inherited_baseline: Option<CodexTotals>,
    pub forked_child_inherited_reported_total: Option<i64>,
    /// Set when a human `user_message` event is seen; consumed by the next
    /// token_count-derived message to mark it as a turn start. `#[serde(default)]`
    /// keeps a pending turn alive across incremental re-parses of appended chunks.
    #[serde(default)]
    pub pending_turn_start: bool,
    /// `turn_id`s announced by a `task_started` event while a forked child is
    /// still skipping its replayed parent history. The child's own turn is
    /// preceded by `task_started`; replayed parent turns are not. Used only to
    /// disambiguate a same-millisecond turn, where the UUID v7 timestamp ties
    /// and the random tail is meaningless — there, only a task-started turn_id
    /// ends the skip. Cleared when the skip ends or a new fork begins.
    /// `#[serde(default)]` keeps it across incremental re-parses.
    #[serde(default)]
    pub forked_child_task_started_turn_ids: std::collections::HashSet<String>,
    /// Set when the active forked child is a human-initiated (`thread_source:
    /// "user"`) fork. Such forks replay parent history but never emit a
    /// `task_started`, so the same-millisecond gate cannot lean on
    /// `task_started` to recognize the child's own turn — there the millisecond
    /// prefix tie is enough (a user fork's replayed parent turns carry the
    /// parent's millisecond prefix, not the child's). `#[serde(default)]` keeps
    /// it across incremental re-parses.
    #[serde(default)]
    pub forked_child_is_user_fork: bool,
    /// Set when `session_meta.originator` names OpenClaw: this rollout records
    /// turns OpenClaw drove through Codex app-server, so its usage belongs to
    /// the `openclaw` client. Messages are emitted with `client = "openclaw"`
    /// and the Codex thread id as their session id; the codex lane hands them
    /// to the openclaw lane, which replaces OpenClaw's own last-response-only
    /// mirror of those turns with them. `#[serde(default)]` keeps the decision
    /// across incremental re-parses of appended chunks.
    #[serde(default)]
    pub session_owned_by_openclaw: bool,
    /// `turn_id` of the turn being read, from its `task_started` /
    /// `turn_context`. Attributes each token_count to the turn that produced
    /// it, which is the granularity OpenClaw's transcript mirror uses when it
    /// refers back to a Codex thread. `#[serde(default)]` keeps the current
    /// turn across incremental re-parses.
    #[serde(default)]
    pub current_turn_id: Option<String>,
    /// Legacy turns use the `task_started` clock instead of UUIDv7 ordering.
    #[serde(default)]
    pub(crate) current_turn_started_at: Option<i64>,
    /// True while `current_turn_id` came from a `task_started` that neither
    /// a `turn_context` nor any usage has followed yet. A `turn_context`
    /// without an id then keeps the announced one; once the turn has a
    /// `turn_context` or has produced usage, a `turn_context` without an id
    /// starts a turn that has none. `#[serde(default)]` keeps it across
    /// incremental re-parses.
    #[serde(default)]
    pub turn_id_announced_by_task_started: bool,
    /// The turns this rollout has recorded usage for so far; see
    /// [`CodexTurnCoverage`]. `#[serde(default)]` keeps it across incremental
    /// re-parses, since a mirror row for an earlier turn still has to yield.
    #[serde(default)]
    pub turn_coverage: CodexTurnCoverage,
    /// Thread id announced by a `codex exec --json` capture's `thread.started`
    /// line. Headless usage lines carry no session identity or timestamp of
    /// their own, so this is what ties them to the thread (and to its
    /// rollout, which records the same turns). Fork (missuo/tokens).
    #[serde(default)]
    pub headless_thread_id: Option<String>,
    /// Usage lines seen so far under `headless_thread_id`; the ordinal that
    /// makes each one's dedup key unique within the thread.
    #[serde(default)]
    pub headless_turn_ordinal: u32,
    /// A response immediately followed by `compacted`, awaiting its snapshot.
    #[serde(default)]
    pub(crate) pending_compaction: Option<PendingUsage>,
    /// Do not let an inherited record consume a pending child response.
    #[serde(default)]
    pub(crate) pending_inherited_response: Option<PendingUsage>,
    /// Replay evidence, not a decision about which ancestors exist this scan.
    #[serde(default)]
    pub inherited: Vec<InheritedUsage>,
    #[serde(default)]
    pub inherited_model: Option<String>,
    #[serde(default)]
    pub inherited_provider: Option<String>,
}

impl CodexParseState {
    fn selected_speed_for_current_model(&self) -> Option<ModelSpeed> {
        self.selected_speed
            .as_ref()
            .filter(|selection| self.current_model.as_ref() == Some(&selection.model))
            .cloned()
    }
}

/// Dedup-key prefix of usage read from a `codex exec --json` capture.
pub(crate) const CODEX_HEADLESS_CAPTURE_KEY_PREFIX: &str = "codex:headless-capture:";

/// The creation time a UUIDv7 thread id encodes, in Unix milliseconds.
///
/// Codex thread ids are UUIDv7, whose first 48 bits are the creation time.
/// That is a stable date for usage that records no timestamp, unlike the
/// capture file's mtime, which moves every time the file is copied, synced or
/// touched and so re-dated the same usage onto a new day each time.
pub(crate) fn uuid_v7_timestamp_ms(id: &str) -> Option<i64> {
    let bytes = id.as_bytes();
    let is_uuid = bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        });
    if !is_uuid || bytes[14] != b'7' {
        return None;
    }
    let high = i64::from_str_radix(&id[..8], 16).ok()?;
    let low = i64::from_str_radix(&id[9..13], 16).ok()?;
    Some((high << 16) | low)
}

/// The thread id a `codex exec --json` `thread.started` line announces.
fn headless_thread_started_id(line: &str) -> Option<String> {
    if !line.contains("thread.started") {
        return None;
    }
    let mut bytes = line.as_bytes().to_vec();
    let value: Value = simd_json::from_slice(&mut bytes).ok()?;
    if value.get("type").and_then(Value::as_str) != Some("thread.started") {
        return None;
    }
    extract_string(value.get("thread_id")).filter(|id| !id.trim().is_empty())
}

/// Which of a thread's turns a rollout recorded usage for.
///
/// OpenClaw mirrors each Codex app-server turn into its own transcript as one
/// row with the last response's usage, keyed by `(thread id, turn id)`, and
/// the lanes replace such a row with the rollout's complete record of that
/// turn. The replacement has to be per turn, not per thread: a rollout that
/// is truncated, or that had turns appended after it was read, covers only
/// some of the turns its thread's mirror rows describe, and a mirror row for
/// a turn the rollout does not hold is the only record of that turn.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub(crate) struct PendingUsage {
    totals: CodexTotals,
    compacted: bool,
    response_id: String,
    turn_id: Option<String>,
    thread_id: Option<String>,
}

impl PendingUsage {
    fn from_payload(payload: &mut CodexPayload) -> Option<Self> {
        Some(Self {
            totals: CodexTotals::from_usage(payload.usage.as_ref()?),
            compacted: false,
            response_id: payload.response_id.take()?,
            turn_id: payload.turn_id.take(),
            thread_id: payload.thread_id.take(),
        })
    }

    fn bound_turn<'a>(
        &'a self,
        context_turn: Option<&'a str>,
        count_turn: Option<&'a str>,
    ) -> Result<Option<&'a str>, ()> {
        bound_turn([context_turn, count_turn, self.turn_id.as_deref()])
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CodexTurnCoverage {
    pub responses: magpie::Responses,
    /// Turn ids a usage message was emitted under.
    pub turn_ids: std::collections::HashSet<String>,
    /// Usage was emitted with no turn id in effect. Rollouts written before
    /// Codex stamped `turn_id` on `turn_context` look like this; such a
    /// rollout can only be matched to its mirror rows thread-wide.
    pub without_turn_id: bool,
}

impl CodexTurnCoverage {
    fn record(&mut self, turn_id: Option<&str>) {
        match turn_id {
            Some(turn_id) => {
                self.turn_ids.insert(turn_id.to_string());
            }
            None => self.without_turn_id = true,
        }
    }
}

/// Client id the `codex` parser tags rollouts OpenClaw drove with.
pub(crate) const OPENCLAW_CLIENT_ID: &str = "openclaw";

/// Codex thread id from a rollout filename, `rollout-<timestamp>-<uuid>.jsonl`
/// (or its compressed form, `rollout-<timestamp>-<uuid>.jsonl.zst`).
///
/// Used where a rollout's ownership comes from its location rather than its
/// `session_meta.originator`, so the parser did not already put the thread id
/// on its messages. Returns `None` for any other spelling rather than guessing.
pub(crate) fn thread_id_from_rollout_path(path: &Path) -> Option<String> {
    let path = uncompressed_rollout_path(path);
    let stem = path.file_stem()?.to_str()?;
    rollout_thread_from_stem(stem).map(str::to_owned)
}

fn rollout_thread_from_stem(stem: &str) -> Option<&str> {
    let stem = stem.strip_prefix("rollout-")?;
    // `2026-08-30T10-00-00-` is 20 chars; everything after is the thread id.
    let candidate = stem.get(20..)?;
    let is_uuid = candidate.len() == 36
        && candidate
            .bytes()
            .enumerate()
            .all(|(index, byte)| match index {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_hexdigit(),
            });
    is_uuid.then_some(candidate)
}

pub(crate) fn rollout_response_key(client: &str, owner: &str, response_id: &str) -> String {
    format!("{client}:response:{owner}:{response_id}")
}

/// Anonymous rollouts in different directories are not proven copies. A
/// plain file and its `.zst` variant use the same uncompressed path here.
pub(crate) fn rollout_path_scope(uncompressed_path: &Path) -> String {
    #[cfg(windows)]
    let hash = crate::message_cache::windows_path_digest(uncompressed_path).finalize();
    #[cfg(not(windows))]
    let hash = Sha256::digest(uncompressed_path.as_os_str().as_encoded_bytes());
    format!("file-{hash:x}")
}

/// True when a `session_meta.originator` identifies OpenClaw as the client
/// that drove the thread. OpenClaw sends `clientInfo.name: "openclaw"` on the
/// app-server handshake; the comparison ignores case so a capitalized
/// product name (`"OpenClaw"`) matches too.
fn codex_originator_is_openclaw(originator: Option<&str>) -> bool {
    originator
        .map(str::trim)
        .is_some_and(|value| value.eq_ignore_ascii_case("openclaw"))
}

#[derive(Debug, Clone)]
pub(crate) struct ParsedCodexFile {
    pub messages: Vec<UnifiedMessage>,
    /// A selected, thread-owned token_count increment explicitly reported zero usage.
    pub has_explicit_zero_token_count: bool,
    pub fallback_timestamp_indices: Vec<usize>,
    pub consumed_offset: u64,
    pub parse_succeeded: bool,
    /// True when model-less token_count rows were emitted without a later model.
    pub unresolved_model_events: bool,
    pub state: CodexParseState,
}

pub(crate) fn codex_workspace_from_cwd(cwd: &str) -> (Option<String>, Option<String>) {
    let workspace_key = normalize_codex_workspace_key(cwd);
    let workspace_label = workspace_key.as_deref().and_then(workspace_label_from_key);

    if workspace_label.is_none() {
        return (None, None);
    }

    (workspace_key, workspace_label)
}

fn normalize_codex_workspace_key(raw: &str) -> Option<String> {
    let normalized = normalize_workspace_key(raw)?;
    if normalized.chars().any(char::is_control) {
        return None;
    }

    if looks_like_explicit_workspace_path(&normalized) {
        Some(normalized)
    } else {
        None
    }
}

fn looks_like_explicit_workspace_path(path: &str) -> bool {
    if path.starts_with("//") || path.starts_with('/') {
        return true;
    }

    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/'
}

fn parse_codex_reader<R: BufRead>(
    mut reader: R,
    path: &Path,
    fallback_timestamp: i64,
    start_offset: u64,
    mut state: CodexParseState,
    history_turn: Option<fn(&str) -> bool>,
) -> ParsedCodexFile {
    let uncompressed_path = uncompressed_rollout_path(path);
    let session_id = session_id_from_path(&uncompressed_path);
    let session_id = session_id.as_str();
    let filename_thread = rollout_thread_from_stem(session_id);
    let path_scope = OnceCell::new();
    let mut messages = Vec::with_capacity(64);
    let mut fallback_timestamp_indices = Vec::new();
    let mut buffer = Vec::with_capacity(4096);
    let mut line = Vec::with_capacity(4096);
    let mut consumed_offset = start_offset;
    let mut parse_succeeded = true;
    let mut pending_model_messages = Vec::new();
    let mut unresolved_model_events = false;
    let mut has_explicit_zero_token_count = false;

    loop {
        line.clear();
        let bytes_read = match reader.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(bytes_read) => bytes_read,
            Err(_) => {
                parse_succeeded = false;
                break;
            }
        };
        consumed_offset += bytes_read as u64;

        let Ok(line) = std::str::from_utf8(&line) else {
            parse_succeeded = false;
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let pending_turn_settings = std::mem::take(&mut state.pending_turn_settings);
        let mut replayed_record = state.pending_inherited_response.take();
        let mut handled = false;
        buffer.clear();
        buffer.extend_from_slice(trimmed.as_bytes());
        if let Ok(entry) = simd_json::from_slice::<CodexEntry>(&mut buffer) {
            if let Some(mut payload) = entry.payload {
                let payload_model = extract_model(&payload);
                let is_token_count = entry.entry_type == "event_msg"
                    && payload.payload_type.as_deref() == Some("token_count");
                let info_model = if is_token_count {
                    payload.info.as_ref().and_then(extract_model_from_info)
                } else {
                    None
                };
                let event_model = payload_model.clone().or(info_model.clone());
                let same_inherited_context = entry.entry_type == "turn_context"
                    && payload.turn_id.is_some()
                    && payload.turn_id == state.current_turn_id
                    && event_model.is_some()
                    && event_model == state.inherited_model;
                let same_compaction_context = entry.entry_type == "turn_context"
                    && payload.turn_id.is_some()
                    && payload.turn_id == state.current_turn_id
                    && payload_model.is_some()
                    && payload_model == state.current_model;
                let repeated_turn_context =
                    same_compaction_context && !state.turn_id_announced_by_task_started;

                // The turn the following token_count rows belong to. Both
                // `task_started` and `turn_context` start a turn, so each
                // replaces the current id — with `None` when it carries no
                // `turn_id`, as older Codex wrote them, so that turn's usage
                // is not attributed to the previous turn. The one exception:
                // a `turn_context` without an id keeps the id its own
                // `task_started` announced just before it.
                if entry.entry_type == "event_msg"
                    && payload.payload_type.as_deref() == Some("task_started")
                {
                    state.current_turn_id = payload.turn_id.clone();
                    state.current_turn_started_at =
                        state.current_turn_id.as_ref().and(payload.started_at);
                    state.turn_id_announced_by_task_started = state.current_turn_id.is_some();
                } else if entry.entry_type == "turn_context" {
                    if payload.turn_id.is_some() {
                        if state.current_turn_id != payload.turn_id {
                            state.current_turn_started_at = None;
                        }
                        state.current_turn_id = payload.turn_id.clone();
                    } else if !state.turn_id_announced_by_task_started {
                        state.current_turn_id = None;
                        state.current_turn_started_at = None;
                    }
                    state.turn_id_announced_by_task_started = false;
                }

                if entry.entry_type == "event_msg"
                    && payload.payload_type.as_deref() == Some("thread_settings_applied")
                {
                    let owner = state
                        .forked_child_session_id
                        .as_deref()
                        .or(state.session_id_from_meta.as_deref())
                        .unwrap_or(session_id);
                    let thread_matches = payload.thread_id.as_deref() == Some(owner);
                    let owns_snapshot = thread_matches
                        || (payload.thread_id.is_none()
                            && !state.forked_child_waiting_for_turn_context);
                    if owns_snapshot {
                        // A snapshot replaces the preference, including unset/unsupported
                        // tiers. Never carry Fast through a switch back to auto/defaults.
                        state.selected_speed =
                            payload.thread_settings.as_ref().and_then(|settings| {
                                let model = settings.get("model")?.as_str()?;
                                let speed = InferenceSpeed::codex(
                                    settings.get("service_tier").and_then(Value::as_str),
                                )?;
                                Some(ModelSpeed {
                                    model: model.to_string(),
                                    speed,
                                })
                            });
                        if pending_turn_settings && thread_matches {
                            state.turn_speed = state.selected_speed_for_current_model();
                        }
                    }
                    handled = true;
                }

                if state.skip_replayed_entry(
                    &entry.entry_type,
                    payload.payload_type.as_deref(),
                    payload.id.as_deref(),
                    payload.turn_id.as_deref(),
                    payload.started_at,
                ) {
                    if entry.entry_type == "session_meta"
                        && payload.id.is_some()
                        && payload.id == state.forked_child_replay_session_id
                    {
                        state.inherited_provider = payload.model_provider.take();
                    }
                    if let Some(model) = event_model {
                        state.inherited_model = Some(model);
                    }
                    if entry.entry_type == "token_usage_record" {
                        state.pending_inherited_response = PendingUsage::from_payload(&mut payload);
                    } else if entry.entry_type == "compacted" {
                        if let Some(record) = &mut replayed_record {
                            record.compacted = true;
                        }
                        state.pending_inherited_response = replayed_record;
                    } else if is_token_count {
                        if let Some(info) = payload.info.as_ref() {
                            remember_forked_child_inherited_baseline(
                                &mut state,
                                info,
                                entry.timestamp.as_deref(),
                                payload.turn_id.as_deref(),
                                replayed_record,
                            );
                        }
                    } else {
                        state.pending_inherited_response = replayed_record.filter(|record| {
                            record.compacted
                                && (entry.entry_type == "world_state"
                                    || same_inherited_context
                                    || (payload.payload_type.as_deref()
                                        == Some("thread_settings_applied")
                                        && payload.thread_id.is_some()
                                        && payload.thread_id.as_deref()
                                            == record
                                                .thread_id
                                                .as_deref()
                                                .or(state.session_forked_from_id.as_deref())))
                        });
                    }
                    continue;
                }

                if entry.entry_type == "token_usage_record" {
                    let recorded_owner = payload.thread_id.as_deref();
                    if state.forked_child_inherited_baseline.is_some()
                        && (recorded_owner.is_some()
                            && recorded_owner == state.session_forked_from_id.as_deref()
                            || recorded_owner.is_none()
                                && turn_order_relative_to_thread(
                                    payload.turn_id.as_deref(),
                                    state.forked_child_session_id.as_deref(),
                                )
                                .is_some_and(|order| order.is_lt()))
                    {
                        state.pending_inherited_response = PendingUsage::from_payload(&mut payload);
                        continue;
                    }
                    let owner = state
                        .forked_child_session_id
                        .as_deref()
                        .or(state.session_id_from_meta.as_deref())
                        .or(filename_thread);
                    state.pending_compaction = if owner
                        .zip(recorded_owner)
                        .is_some_and(|(owner, recorded)| owner != recorded)
                    {
                        None
                    } else {
                        PendingUsage::from_payload(&mut payload)
                    };
                } else if entry.entry_type == "compacted" {
                    if let Some(record) = &mut state.pending_compaction {
                        record.compacted = true;
                    }
                } else if !is_token_count {
                    let owner = state
                        .forked_child_session_id
                        .as_deref()
                        .or(state.session_id_from_meta.as_deref())
                        .unwrap_or(session_id);
                    let compaction_metadata = entry.entry_type == "world_state"
                        || same_compaction_context
                        || (entry.entry_type == "event_msg"
                            && payload.payload_type.as_deref() == Some("thread_settings_applied")
                            && payload.thread_id.as_deref() == Some(owner));
                    if !state
                        .pending_compaction
                        .as_ref()
                        .is_some_and(|record| record.compacted && compaction_metadata)
                    {
                        state.pending_compaction = None;
                    }
                }

                if !pending_model_messages.is_empty()
                    && event_model.is_none()
                    && !is_token_count
                    && entry.entry_type != "session_meta"
                {
                    flush_pending_model_messages_as_unknown(
                        &mut pending_model_messages,
                        &mut messages,
                        &mut fallback_timestamp_indices,
                        &mut unresolved_model_events,
                    );
                }

                if entry.entry_type == "session_meta" {
                    // Only the file's own metadata decides ownership. A forked
                    // child replays its parent's `session_meta` too, and that
                    // copy is skipped by the replay gate above, so a child the
                    // user forked in Codex from an OpenClaw-driven thread stays
                    // Codex usage.
                    if codex_originator_is_openclaw(payload.originator.as_deref()) {
                        state.session_owned_by_openclaw = true;
                    }
                    if codex_source_is_exec(payload.source.as_ref()) {
                        state.session_is_headless = true;
                    }
                    if let Some(ref id) = payload.id {
                        if state.session_id_from_meta.as_ref() != Some(id) {
                            state.selected_speed = None;
                            state.turn_speed = None;
                        }
                        state.session_id_from_meta = Some(id.clone());
                    }
                    state.start_fork_from_meta(
                        payload.id.as_deref(),
                        payload.forked_from_id.as_deref(),
                        payload.source.as_ref(),
                        payload.thread_source.as_deref(),
                    );
                    if let Some(ref provider) = payload.model_provider {
                        state.session_provider = Some(provider.clone());
                    }
                    if codex_thread_is_guardian(
                        payload.thread_source.as_deref(),
                        payload.source.as_ref(),
                    ) {
                        state.session_is_guardian = true;
                    } else if codex_thread_is_subagent(
                        payload.thread_source.as_deref(),
                        payload.source.as_ref(),
                    ) {
                        state.session_is_subagent = true;
                    }
                    // Codex's per-thread `agent_nickname` is a random alias
                    // (Popper, Dirac, …), not a role; bucket by thread kind
                    // instead so the Agents tab stays aggregateable.
                    state.session_agent = Some(
                        if state.session_is_guardian {
                            CODEX_GUARDIAN_AGENT
                        } else if state.session_is_subagent {
                            CODEX_SUBAGENT_AGENT
                        } else {
                            CODEX_DEFAULT_AGENT
                        }
                        .to_string(),
                    );
                    if let Some(ref cwd) = payload.cwd {
                        let (workspace_key, workspace_label) = codex_workspace_from_cwd(cwd);
                        state.session_workspace_key = workspace_key;
                        state.session_workspace_label = workspace_label;
                    }
                }
                // Extract model from turn_context
                if entry.entry_type == "turn_context" {
                    state.current_model = payload_model.clone();
                    if !repeated_turn_context {
                        state.turn_speed = state.selected_speed_for_current_model();
                        state.pending_turn_settings =
                            state.current_model.is_some() && state.turn_speed.is_none();
                    }
                    let turn_start_ms = parse_codex_entry_timestamp(entry.timestamp.as_deref());
                    state.current_turn_start_ms = turn_start_ms;
                    state.last_accepted_token_timestamp_ms = turn_start_ms;
                    if let Some(model) = state.current_model.clone() {
                        flush_pending_model_messages(
                            &mut pending_model_messages,
                            &mut messages,
                            &mut fallback_timestamp_indices,
                            &model,
                            &mut state.turn_coverage.responses,
                        );
                    }
                    handled = true;
                }

                // A human `user_message` event starts a new turn. The event
                // itself carries no tokens, so we defer the flag to the next
                // token_count-derived message (the assistant's reply). This
                // counts `codex exec` one-shots too: they are headless but still
                // carry a real human prompt, so each is one turn. Only
                // system-injected messages (leading `<`, e.g.
                // <environment_context>, <system-reminder>) are excluded as
                // non-human input. Forked-child replays of the parent prompt
                // arrive before turn_context and are skipped by the
                // `forked_child_waiting_for_turn_context` branch above, so they
                // never reach here.
                if entry.entry_type == "event_msg"
                    && payload.payload_type.as_deref() == Some("user_message")
                {
                    if codex_message_is_human_turn(payload.message.as_deref()) {
                        state.pending_turn_start = true;
                        // Defensively reset the start-anchor cursor here too.
                        // Normally `turn_context` resets it every turn (see
                        // above), but a resumed/compacted session can emit a
                        // `token_count` after this `user_message` with no
                        // intervening `turn_context`. Without this reset the
                        // cursor would still hold the previous turn's last
                        // token time and bridge backward across the idle gap.
                        state.last_accepted_token_timestamp_ms =
                            parse_codex_entry_timestamp(entry.timestamp.as_deref());
                    }
                    handled = true;
                }

                if entry.entry_type == "history_mutation"
                    && history_turn.is_some_and(|is_human| is_human(trimmed))
                {
                    state.pending_turn_start = true;
                    handled = true;
                }

                // Process token_count events
                if is_token_count {
                    let Some(info) = payload.info else {
                        continue;
                    };

                    let model = payload_model
                        .or(info_model)
                        .or_else(|| state.current_model.clone());
                    if let Some(ref model) = model {
                        state.current_model = Some(model.clone());
                        flush_pending_model_messages(
                            &mut pending_model_messages,
                            &mut messages,
                            &mut fallback_timestamp_indices,
                            model,
                            &mut state.turn_coverage.responses,
                        );
                    }

                    // Use last_token_usage as the primary increment source.
                    // Upstream totals are mutable snapshots (compaction, context-window
                    // capping can rewrite them), so we only use total_token_usage for
                    // dedup and monotonicity checks — never as a direct delta source.
                    let total_snapshot = info.total_token_usage.as_ref();
                    let last_snapshot = info.last_token_usage.as_ref();
                    let raw_totals = total_snapshot.map(CodexTotals::from_usage);
                    // Empty cumulative objects can match a replay, but cannot
                    // establish or replace a cumulative baseline.
                    let total_usage = raw_totals
                        .filter(|_| total_snapshot.is_some_and(CodexTokenUsage::has_counters));
                    // Match compaction against the raw shapes: the producer can
                    // write {} for either snapshot, even before any baseline.
                    let last_usage = last_snapshot.map(CodexTotals::from_usage);
                    let matches_compaction = replayed_record.is_none()
                        && state.pending_compaction.as_ref().is_some_and(|record| {
                            record.compacted
                                && raw_totals == Some(state.previous_totals.unwrap_or_default())
                                && last_usage == Some(CodexTotals::default())
                        });
                    if !matches_compaction
                        && total_usage.is_none()
                        && !last_snapshot.is_some_and(CodexTokenUsage::has_counters)
                    {
                        continue;
                    }
                    // Forked child logs can replay more than one parent
                    // token_count row after the first child turn_context,
                    // often with child-local timestamps. Keep the inherited
                    // baseline active until totals move beyond it.
                    if !matches_compaction {
                        if forked_child_should_skip_inherited_snapshot(
                            &state,
                            total_snapshot,
                            raw_totals,
                        ) {
                            // A late parent replay neither settles nor cancels
                            // the child's pending compaction.
                            if let Some(model) = event_model {
                                state.inherited_model = Some(model);
                            }
                            state.remember_inherited_usage(
                                raw_totals,
                                last_usage,
                                entry.timestamp.as_deref(),
                                payload.turn_id.as_deref(),
                                replayed_record,
                                true,
                            );
                            continue;
                        }
                        state.forked_child_inherited_baseline = None;
                        state.forked_child_inherited_reported_total = None;
                    }
                    let record = state.pending_compaction.take();
                    let compaction = record.as_ref().filter(|_| matches_compaction);

                    let (tokens, next_totals) = if let Some(record) = compaction {
                        (
                            record.totals.into_tokens(),
                            total_usage.or(state.previous_totals),
                        )
                    } else {
                        match (total_usage, last_usage, state.previous_totals) {
                            // Both present with previous baseline (standard path)
                            (Some(total), Some(last), Some(previous)) => {
                                if total == previous {
                                    continue;
                                }
                                if total.delta_from(previous).is_none()
                                    && total.looks_like_stale_regression(previous, last)
                                {
                                    continue;
                                }
                                (last.into_tokens(), Some(total))
                            }
                            // Both present, first event — use last (NOT full total) to
                            // avoid overcounting tokens carried from a resumed session.
                            (Some(total), Some(last), None) => (last.into_tokens(), Some(total)),
                            // Only total, have previous (defensive — upstream schema
                            // requires both when info is present)
                            (Some(total), None, Some(previous)) => {
                                if total == previous {
                                    continue;
                                }
                                if let Some(delta) = total.delta_from(previous) {
                                    (delta.into_tokens(), Some(total))
                                } else {
                                    state.previous_totals = Some(total);
                                    continue;
                                }
                            }
                            // Only total, first event, no last — legacy/degraded path
                            (Some(total), None, None) => (total.into_tokens(), Some(total)),
                            // Only last, have previous
                            (None, Some(last), Some(previous)) => {
                                (last.into_tokens(), Some(previous.saturating_add(last)))
                            }
                            // Only last, no previous
                            (None, Some(last), None) => (last.into_tokens(), None),
                            // Neither
                            (None, None, _) => continue,
                        }
                    };

                    // Skip zero-token snapshots without advancing the baseline so
                    // that post-compaction zero totals don't inflate later deltas.
                    if tokens.total() == 0 {
                        if !has_explicit_zero_token_count && compaction.is_none() {
                            // Only the snapshot used for this increment can
                            // suppress per-response fallback without tokens.
                            has_explicit_zero_token_count = last_snapshot
                                .filter(|usage| usage.has_counters())
                                .or(total_snapshot)
                                .is_some_and(CodexTokenUsage::is_explicit_zero);
                        }
                        continue;
                    }

                    state.previous_totals = next_totals;

                    let parsed_timestamp = parse_codex_entry_timestamp(entry.timestamp.as_deref());
                    let timestamp = state
                        .last_accepted_token_timestamp_ms
                        .unwrap_or_else(|| parsed_timestamp.unwrap_or(fallback_timestamp));
                    let duration_ms = duration_between_ms(
                        state.last_accepted_token_timestamp_ms,
                        parsed_timestamp,
                    );

                    let agent = if state.session_is_headless {
                        Some(CODEX_HEADLESS_AGENT.to_string())
                    } else {
                        state.session_agent.clone()
                    };

                    let provider = state
                        .session_provider
                        .as_deref()
                        .or_else(|| model.as_deref().and_then(inferred_provider_from_model))
                        .unwrap_or("openai");

                    // A rollout OpenClaw drove is OpenClaw's usage: tag it so
                    // and key it by the Codex thread id, which is what
                    // OpenClaw's transcript mirror names when it refers back
                    // to this thread.
                    let (client, message_session_id) = if state.session_owned_by_openclaw {
                        (
                            OPENCLAW_CLIENT_ID,
                            state.session_id_from_meta.as_deref().unwrap_or(session_id),
                        )
                    } else {
                        ("codex", session_id)
                    };
                    let mut message = UnifiedMessage::new_with_agent(
                        client,
                        model.clone().unwrap_or_else(|| "unknown".to_string()),
                        provider,
                        message_session_id.to_string(),
                        timestamp,
                        tokens,
                        0.0,
                        agent,
                    );
                    message.duration_ms = duration_ms;
                    state.turn_coverage.record(state.current_turn_id.as_deref());
                    // The announced turn has produced usage, so it is under
                    // way: a `turn_context` without an id that comes later
                    // starts another turn, not this one.
                    state.turn_id_announced_by_task_started = false;
                    message.inference_speed = state
                        .turn_speed
                        .as_ref()
                        .filter(|selection| model.as_ref() == Some(&selection.model))
                        .map(|selection| selection.speed);
                    // Apply a deferred human-turn marker from a preceding
                    // user_message to this assistant reply — the first
                    // token-bearing message after the human input.
                    if state.pending_turn_start {
                        message.is_turn_start = true;
                        state.pending_turn_start = false;
                    }
                    let identity = if let Some(record) = compaction {
                        let owner = state
                            .forked_child_session_id
                            .as_deref()
                            .or(state.session_id_from_meta.as_deref())
                            .or(filename_thread)
                            .or(record.thread_id.as_deref())
                            .unwrap_or_else(|| {
                                path_scope.get_or_init(|| rollout_path_scope(&uncompressed_path))
                            });
                        TokenCountIdentity::Exact(rollout_response_key(
                            "codex",
                            owner,
                            &record.response_id,
                        ))
                    } else {
                        let meta_owner = state.session_id_from_meta.as_deref();
                        let owner = meta_owner.or(filename_thread).unwrap_or_else(|| {
                            path_scope.get_or_init(|| rollout_path_scope(&uncompressed_path))
                        });
                        if let Some(totals) = total_usage {
                            // Distinct live fork turns can reach identical totals.
                            // Keep parent scope for unordered legacy rollouts.
                            let scope = state
                                .session_forked_from_id
                                .as_deref()
                                .filter(|_| {
                                    !turn_order_relative_to_thread(
                                        state.current_turn_id.as_deref(),
                                        state.forked_child_session_id.as_deref(),
                                    )
                                    .is_some_and(|order| order.is_ge())
                                })
                                .unwrap_or(owner);
                            TokenCountIdentity::Cumulative {
                                scope: Cow::Borrowed(scope),
                                totals,
                            }
                        } else if let Some(ended_at) = parsed_timestamp {
                            TokenCountIdentity::TimedLast {
                                owner: Cow::Borrowed(owner),
                                turn: payload
                                    .turn_id
                                    .as_deref()
                                    .filter(|id| !id.is_empty())
                                    .or(state.current_turn_id.as_deref())
                                    .unwrap_or_default()
                                    .into(),
                                ended_at,
                            }
                        } else {
                            // Position distinguishes repeated increments.
                            // Without metadata, matching positions in files
                            // with the same name need not hold the same row.
                            let row_start = consumed_offset - bytes_read as u64;
                            let key = if meta_owner.is_some() {
                                format!("codex:token_count-offset:{owner}:{row_start}")
                            } else {
                                let hash = Sha256::digest(trimmed.as_bytes());
                                format!("codex:token_count-offset:{owner}:{row_start}:{hash:x}")
                            };
                            TokenCountIdentity::Exact(key)
                        }
                    };
                    message.set_workspace(
                        state.session_workspace_key.clone(),
                        state.session_workspace_label.clone(),
                    );
                    if let Some(timestamp_ms) = parsed_timestamp {
                        if state
                            .last_accepted_token_timestamp_ms
                            .is_none_or(|cursor_ms| timestamp_ms > cursor_ms)
                        {
                            state.last_accepted_token_timestamp_ms = Some(timestamp_ms);
                        }
                    }
                    let response_claim = if client == "codex" {
                        compaction
                            .or_else(|| {
                                record.as_ref().filter(|record| {
                                    !record.compacted && last_usage == Some(record.totals)
                                })
                            })
                            .map(|record| ResponseClaim {
                                id: record.response_id.clone(),
                                // A second copy must not revive a wrong-turn ID.
                                turn_conflict: record
                                    .bound_turn(
                                        state.current_turn_id.as_deref(),
                                        payload.turn_id.as_deref(),
                                    )
                                    .is_err(),
                            })
                    } else {
                        None
                    };
                    if model.is_some() {
                        message.dedup_key = Some(identity.into_key(&message));
                        record_response(
                            &mut state.turn_coverage.responses,
                            &message,
                            response_claim,
                        );
                        messages.push(message);
                        if parsed_timestamp.is_none() {
                            fallback_timestamp_indices.push(messages.len() - 1);
                        }
                    } else {
                        pending_model_messages.push(PendingModelMessage {
                            message,
                            identity: identity.into_owned(),
                            response_claim,
                            used_fallback_timestamp: parsed_timestamp.is_none(),
                            infer_provider: state.session_provider.is_none(),
                        });
                    }
                    handled = true;
                }
            }

            // Mark session_meta as handled (even if payload was processed above)
            if entry.entry_type == "session_meta" {
                handled = true;
            }
        }

        if handled {
            continue;
        }

        if state.forked_child_waiting_for_turn_context {
            let mut json_probe = trimmed.as_bytes().to_vec();
            if simd_json::from_slice::<Value>(&mut json_probe).is_ok() {
                continue;
            }
        }

        if let Some(thread_id) = headless_thread_started_id(trimmed) {
            if state.headless_thread_id.as_deref() != Some(thread_id.as_str()) {
                state.headless_thread_id = Some(thread_id);
                state.headless_turn_ordinal = 0;
            }
            continue;
        }

        let headless_message = parse_codex_headless_line(
            trimmed,
            session_id,
            &mut state.current_model,
            fallback_timestamp,
            state.session_provider.as_deref(),
            &state.session_agent,
            state.session_is_headless,
        );
        if !pending_model_messages.is_empty() {
            if let Some(model) = state.current_model.clone() {
                flush_pending_model_messages(
                    &mut pending_model_messages,
                    &mut messages,
                    &mut fallback_timestamp_indices,
                    &model,
                    &mut state.turn_coverage.responses,
                );
            } else {
                flush_pending_model_messages_as_unknown(
                    &mut pending_model_messages,
                    &mut messages,
                    &mut fallback_timestamp_indices,
                    &mut unresolved_model_events,
                );
            }
        }

        if let Some((mut msg, mut used_fallback_timestamp)) = headless_message {
            msg.set_workspace(
                state.session_workspace_key.clone(),
                state.session_workspace_label.clone(),
            );
            // A capture names its thread up front. Key its usage by thread and
            // ordinal so copies of the same capture collapse, and so the codex
            // lane can defer to the thread's rollout, which records the same
            // turns with real timestamps. Without a thread id the line keeps
            // the old file-scoped identity.
            if let Some(thread_id) = state.headless_thread_id.clone() {
                state.headless_turn_ordinal = state.headless_turn_ordinal.saturating_add(1);
                msg.session_id = thread_id.clone();
                msg.dedup_key = Some(format!(
                    "{CODEX_HEADLESS_CAPTURE_KEY_PREFIX}{thread_id}:{}",
                    state.headless_turn_ordinal
                ));
                if used_fallback_timestamp {
                    if let Some(created_ms) = uuid_v7_timestamp_ms(&thread_id) {
                        msg.set_timestamp(created_ms);
                        used_fallback_timestamp = false;
                    }
                }
            }
            messages.push(msg);
            if used_fallback_timestamp {
                fallback_timestamp_indices.push(messages.len() - 1);
            }
            continue;
        }

        let mut json_probe = trimmed.as_bytes().to_vec();
        if simd_json::from_slice::<Value>(&mut json_probe).is_err() {
            parse_succeeded = false;
            continue;
        }
    }

    flush_pending_model_messages_as_unknown(
        &mut pending_model_messages,
        &mut messages,
        &mut fallback_timestamp_indices,
        &mut unresolved_model_events,
    );

    ParsedCodexFile {
        messages,
        has_explicit_zero_token_count,
        fallback_timestamp_indices,
        consumed_offset,
        parse_succeeded,
        unresolved_model_events,
        state,
    }
}

fn codex_source_is_exec(source: Option<&Value>) -> bool {
    source.and_then(Value::as_str) == Some("exec")
}

fn codex_thread_is_guardian(thread_source: Option<&str>, source: Option<&Value>) -> bool {
    thread_source == Some("guardian_review")
        || source
            .and_then(|source| source.get("subagent"))
            .and_then(|subagent| subagent.get("other"))
            .and_then(Value::as_str)
            == Some("guardian")
}

/// Any `source.subagent` variant counts, not only the `thread_spawn` shape
/// `forked_from_id_from_source` reads, so a subagent kind the parser does not
/// model still stays out of the interactive bucket.
fn codex_thread_is_subagent(thread_source: Option<&str>, source: Option<&Value>) -> bool {
    thread_source == Some("subagent") || source.and_then(|source| source.get("subagent")).is_some()
}

fn forked_from_id_from_source(source: Option<&Value>) -> Option<&str> {
    source?
        .get("subagent")?
        .get("thread_spawn")?
        .get("parent_thread_id")?
        .as_str()
        .filter(|id| !id.is_empty())
}

impl CodexParseState {
    pub(crate) fn start_fork_from_meta(
        &mut self,
        id: Option<&str>,
        forked_from_id: Option<&str>,
        source: Option<&Value>,
        thread_source: Option<&str>,
    ) {
        let Some(parent_id) = forked_from_id
            .filter(|id| !id.is_empty())
            .or_else(|| forked_from_id_from_source(source))
        else {
            return;
        };
        let repeated_active_child_meta = !self.forked_child_waiting_for_turn_context
            && id.is_some()
            && self.forked_child_session_id.as_deref() == id;
        self.session_forked_from_id = Some(parent_id.to_string());
        self.forked_child_session_id = id.map(str::to_string);
        if !repeated_active_child_meta {
            self.forked_child_waiting_for_turn_context = true;
            self.forked_child_replay_session_id = None;
            self.forked_child_inherited_baseline = None;
            self.forked_child_inherited_reported_total = None;
            self.forked_child_task_started_turn_ids.clear();
            self.forked_child_is_user_fork = thread_source == Some("user");
        }
    }

    pub(crate) fn skip_replayed_entry(
        &mut self,
        entry_type: &str,
        event_type: Option<&str>,
        id: Option<&str>,
        turn_id: Option<&str>,
        started_at: Option<i64>,
    ) -> bool {
        if !self.forked_child_waiting_for_turn_context {
            return false;
        }

        match entry_type {
            "turn_context" if forked_child_turn_starts_own_session(self, turn_id) => {
                self.forked_child_waiting_for_turn_context = false;
                self.forked_child_replay_session_id = None;
                self.forked_child_task_started_turn_ids.clear();
                self.forked_child_is_user_fork = false;
                if let Some(id) = &self.forked_child_session_id {
                    self.session_id_from_meta = Some(id.clone());
                }
                return false;
            }
            "event_msg" if event_type == Some("task_started") => {
                // A nested child can replay ancestor task_started events.
                if let Some(turn_id) = turn_id
                    .filter(|id| forked_child_task_starts_own_session(self, Some(id), started_at))
                {
                    self.forked_child_task_started_turn_ids
                        .insert(turn_id.to_string());
                }
            }
            "session_meta" => {
                // The copied metadata marks a replayed ancestor transcript.
                if let Some(id) = id.filter(|id| {
                    self.forked_child_session_id
                        .as_deref()
                        .is_some_and(|child_id| child_id != *id)
                }) {
                    self.forked_child_replay_session_id = Some(id.to_string());
                }
            }
            _ => {}
        }
        true
    }
}

fn turn_order_relative_to_thread(
    turn_id: Option<&str>,
    thread_id: Option<&str>,
) -> Option<std::cmp::Ordering> {
    let turn = uuid_v7_timestamp_ms(turn_id?)?;
    let thread = uuid_v7_timestamp_ms(thread_id?)?;
    Some(turn.cmp(&thread))
}

fn forked_child_turn_starts_own_session(state: &CodexParseState, turn_id: Option<&str>) -> bool {
    if state.forked_child_replay_session_id.is_none() {
        // An ordered turn can prove replay even without copied session_meta.
        return !turn_order_relative_to_thread(turn_id, state.forked_child_session_id.as_deref())
            .is_some_and(|order| order.is_lt());
    }

    let Some(child_session_id) = state.forked_child_session_id.as_deref() else {
        return true;
    };

    match (turn_id, codex_uuid_v7_order_key(child_session_id)) {
        (Some(turn_id), Some(child_key)) => {
            let Some(turn_key) = codex_uuid_v7_order_key(turn_id) else {
                // Nested child logs can replay legacy UUID v4 turns from an
                // ancestor. Only a child-local task_started event may end the
                // replay gate for a non-v7 subagent turn. Human forks do not
                // emit task_started, so retain their existing fallback.
                return state.forked_child_is_user_fork
                    || state.forked_child_task_started_turn_ids.contains(turn_id);
            };
            // Compare only the UUID v7 48-bit millisecond timestamp (the first
            // 12 hex of the order key), not the full id. The child's own turn is
            // minted at or after its session_meta and the replayed parent turns
            // strictly earlier, so the millisecond prefix is the causal signal;
            // the version nibble + random tail of two independently-minted v7
            // UUIDs is a coin flip.
            match turn_key[..12].cmp(&child_key[..12]) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                // Same millisecond: the timestamp ties and the random tail
                // cannot order the child's own turn against a replayed parent
                // turn that happens to share the fork's millisecond. A subagent
                // fork announces its own turn with a `task_started` event while
                // replayed parent turns are not, so only a task-started turn_id
                // ends the skip there — otherwise an equal-prefix replayed parent
                // turn would be miscounted as child-local. A human (`thread_source:
                // "user"`) fork never emits `task_started`, but its replayed
                // parent turns carry the *parent's* millisecond prefix rather
                // than the child's, so reaching this equal-prefix branch already
                // means the turn shares the child's fork millisecond and is the
                // child's own turn — end the skip.
                //
                // Residual (accepted): for a user fork this resolves on
                // millisecond-prefix equality alone. If a replayed parent turn
                // were itself minted within the exact same 1ms as the child's
                // fork (so it shares the *child's* prefix, not the parent's),
                // this branch would end the skip one turn early. That requires a
                // sub-millisecond, human-paced fork coincidence and is accepted;
                // subagent forks are hardened separately via `task_started`,
                // which user forks do not emit.
                std::cmp::Ordering::Equal => {
                    state.forked_child_is_user_fork
                        || state.forked_child_task_started_turn_ids.contains(turn_id)
                }
            }
        }
        _ => true,
    }
}

fn forked_child_task_starts_own_session(
    state: &CodexParseState,
    turn_id: Option<&str>,
    started_at: Option<i64>,
) -> bool {
    let (Some(turn_id), Some(child_session_id)) =
        (turn_id, state.forked_child_session_id.as_deref())
    else {
        return false;
    };
    let Some(child_key) = codex_uuid_v7_order_key(child_session_id) else {
        return true;
    };

    if let Some(turn_key) = codex_uuid_v7_order_key(turn_id) {
        return turn_key[..12] >= child_key[..12];
    }

    let Some(started_at) = started_at else {
        return false;
    };
    let Ok(child_started_at_ms) = i64::from_str_radix(&child_key[..12], 16) else {
        return false;
    };

    // `child_started_at_ms / 1000` floors to the child's fork second, so a
    // legacy replay whose `started_at` lands in that same integer second
    // (but strictly before the child's sub-second fork instant) is admitted.
    started_at >= child_started_at_ms / 1000
}

fn codex_uuid_v7_order_key(id: &str) -> Option<String> {
    let mut parts = id.split('-');
    let first = parts.next()?;
    let second = parts.next()?;
    let third = parts.next()?;
    let fourth = parts.next()?;
    let fifth = parts.next()?;

    if parts.next().is_some()
        || first.len() != 8
        || second.len() != 4
        || third.len() != 4
        || fourth.len() != 4
        || fifth.len() != 12
        || !third.starts_with('7')
    {
        return None;
    }

    let mut key = String::with_capacity(32);
    for part in [first, second, third, fourth, fifth] {
        if !part.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        key.push_str(&part.to_ascii_lowercase());
    }
    Some(key)
}

fn parse_codex_entry_timestamp(timestamp: Option<&str>) -> Option<i64> {
    timestamp
        .and_then(|ts| chrono::DateTime::parse_from_rfc3339(ts).ok())
        .map(|dt| dt.timestamp_millis())
}

fn duration_between_ms(start_ms: Option<i64>, end_ms: Option<i64>) -> Option<i64> {
    let duration = end_ms?.saturating_sub(start_ms?);
    (duration > 0).then_some(duration)
}

/// Request evidence captured at the accounting event, before report timestamps
/// or later model metadata can change which thread and turn a row belongs to.
enum TokenCountIdentity<'a> {
    Exact(String),
    Cumulative {
        scope: Cow<'a, str>,
        totals: CodexTotals,
    },
    TimedLast {
        owner: Cow<'a, str>,
        turn: Cow<'a, str>,
        ended_at: i64,
    },
}

impl TokenCountIdentity<'_> {
    fn into_owned(self) -> TokenCountIdentity<'static> {
        match self {
            Self::Exact(key) => TokenCountIdentity::Exact(key),
            Self::Cumulative { scope, totals } => TokenCountIdentity::Cumulative {
                scope: Cow::Owned(scope.into_owned()),
                totals,
            },
            Self::TimedLast {
                owner,
                turn,
                ended_at,
            } => TokenCountIdentity::TimedLast {
                owner: Cow::Owned(owner.into_owned()),
                turn: Cow::Owned(turn.into_owned()),
                ended_at,
            },
        }
    }

    fn into_key(self, message: &UnifiedMessage) -> String {
        let provider = &message.provider_id;
        let model = &message.model_id;
        match self {
            Self::Exact(key) => key,
            // Forks can replay one cumulative snapshot at many local times.
            Self::Cumulative { scope, totals } => format!(
                "codex:token_count-total:{}:{scope}:{}:{}:{}:{}:{}:{model}",
                scope.len(),
                totals.input,
                totals.output,
                totals.cached,
                totals.cache_write,
                totals.reasoning,
            ),
            Self::TimedLast {
                owner,
                turn,
                ended_at,
            } => {
                let tokens = &message.tokens;
                format!(
                    "codex:token_count:{}:{owner}:{ended_at}:{}:{turn}:{}:{provider}:{}:{}:{}:{}:{}:{model}",
                    owner.len(),
                    turn.len(),
                    provider.len(),
                    tokens.input,
                    tokens.output,
                    tokens.cache_read,
                    tokens.cache_write,
                    tokens.reasoning,
                )
            }
        }
    }
}

fn bound_turn<'a>(turns: impl IntoIterator<Item = Option<&'a str>>) -> Result<Option<&'a str>, ()> {
    let mut turns = turns.into_iter().flatten().filter(|turn| !turn.is_empty());
    let first = turns.next();
    if first.is_some_and(|first| turns.any(|turn| turn != first)) {
        return Err(());
    }
    Ok(first)
}

#[derive(Debug, Clone, serde::Serialize, Deserialize)]
struct ResponseClaim {
    id: String,
    turn_conflict: bool,
}

struct PendingModelMessage {
    message: UnifiedMessage,
    identity: TokenCountIdentity<'static>,
    response_claim: Option<ResponseClaim>,
    used_fallback_timestamp: bool,
    infer_provider: bool,
}

fn record_response(
    responses: &mut magpie::Responses,
    message: &UnifiedMessage,
    response_claim: Option<ResponseClaim>,
) {
    if let (Some(key), Some(claim)) = (&message.dedup_key, response_claim) {
        responses.record(key.clone(), claim.id, claim.turn_conflict);
    }
}

fn flush_pending_model_messages(
    pending_model_messages: &mut Vec<PendingModelMessage>,
    messages: &mut Vec<UnifiedMessage>,
    fallback_timestamp_indices: &mut Vec<usize>,
    model: &str,
    responses: &mut magpie::Responses,
) {
    let inferred_provider = OnceCell::new();
    for PendingModelMessage {
        mut message,
        identity,
        response_claim,
        used_fallback_timestamp,
        infer_provider,
    } in pending_model_messages.drain(..)
    {
        if model != "unknown" {
            message.model_id.replace_range(.., model);
            if infer_provider {
                let provider =
                    inferred_provider.get_or_init(|| inferred_provider_from_model(model));
                if let Some(provider) = provider {
                    message.provider_id.replace_range(.., provider);
                }
            }
        }
        message.dedup_key = Some(identity.into_key(&message));
        record_response(responses, &message, response_claim);
        messages.push(message);
        if used_fallback_timestamp {
            fallback_timestamp_indices.push(messages.len() - 1);
        }
    }
}

fn flush_pending_model_messages_as_unknown(
    pending_model_messages: &mut Vec<PendingModelMessage>,
    messages: &mut Vec<UnifiedMessage>,
    fallback_timestamp_indices: &mut Vec<usize>,
    unresolved_model_events: &mut bool,
) {
    if pending_model_messages.is_empty() {
        return;
    }

    *unresolved_model_events = true;
    flush_pending_model_messages(
        pending_model_messages,
        messages,
        fallback_timestamp_indices,
        "unknown",
        &mut magpie::Responses::default(),
    );
}

/// Parse a Codex `.jsonl` (or compressed `.jsonl.zst`) rollout with stateful
/// tracking.
pub fn parse_codex_file(path: &Path) -> Vec<UnifiedMessage> {
    parse_codex_file_incremental(path, 0, CodexParseState::default()).messages
}

/// Upper bound on the decoded size of one compressed rollout. The archive is
/// decoded as a stream, so this does not bound memory; it stops a corrupt or
/// hostile archive from expanding without end. Real rollouts stay far below it.
pub(crate) const MAX_CODEX_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024;

/// The name a compressed rollout had before Codex compressed it in place:
/// `rollout-….jsonl.zst` -> `rollout-….jsonl`. Identities derived from the
/// file name (the fallback session id, the rollout thread id) then agree
/// between the plain and compressed copies of one session, so the dedup keys
/// built from them collapse the copies instead of counting both.
pub(crate) fn uncompressed_rollout_path(path: &Path) -> Cow<'_, Path> {
    if is_zst_path(path) {
        Cow::Owned(path.with_extension(""))
    } else {
        Cow::Borrowed(path)
    }
}

/// Reader that remembers whether the stream beneath it ever failed. The
/// rollout parser treats an I/O error and a malformed line alike, but for an
/// archive they differ: a zstd decode error means the archive is corrupt or
/// truncated, and none of its usage can be trusted.
struct FailureTrackingReader<R> {
    inner: R,
    failed: bool,
}

impl<R: Read> Read for FailureTrackingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let result = self.inner.read(buf);
        if let Err(error) = &result {
            if error.kind() != std::io::ErrorKind::Interrupted {
                self.failed = true;
            }
        }
        result
    }
}

/// Parse a zstd-compressed Codex rollout (`.jsonl.zst`). An archive is
/// immutable and decoded whole, so there is no byte offset to resume from: a
/// non-zero `start_offset` is refused and the caller reparses from the start.
/// A corrupt, truncated or oversized archive contributes no usage at all
/// rather than whatever prefix decoded before the failure.
fn parse_codex_archive(
    path: &Path,
    fallback_timestamp: i64,
    start_offset: u64,
    state: CodexParseState,
    history_turn: Option<fn(&str) -> bool>,
) -> ParsedCodexFile {
    let unusable = |state: CodexParseState| ParsedCodexFile {
        messages: Vec::new(),
        has_explicit_zero_token_count: false,
        fallback_timestamp_indices: Vec::new(),
        consumed_offset: start_offset,
        parse_succeeded: false,
        unresolved_model_events: false,
        state,
    };
    if start_offset != 0 {
        return unusable(state);
    }

    let decoder = match std::fs::File::open(path).and_then(zstd::stream::read::Decoder::new) {
        Ok(decoder) => decoder,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "Skipping Codex archive");
            return unusable(state);
        }
    };
    let initial_state = state.clone();
    let mut reader = BufReader::new(FailureTrackingReader {
        inner: decoder.take(MAX_CODEX_ARCHIVE_BYTES + 1),
        failed: false,
    });
    let parsed = parse_codex_reader(
        &mut reader,
        path,
        fallback_timestamp,
        0,
        state,
        history_turn,
    );
    if reader.get_ref().failed {
        tracing::warn!(path = %path.display(), "Skipping corrupt or truncated Codex archive");
        return unusable(initial_state);
    }
    if parsed.consumed_offset > MAX_CODEX_ARCHIVE_BYTES {
        tracing::warn!(path = %path.display(), "Skipping Codex archive over the decoded size limit");
        return unusable(initial_state);
    }
    parsed
}

fn reported_total_tokens(usage: &CodexTokenUsage) -> Option<i64> {
    usage.total_tokens.filter(|total| *total >= 0)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct InheritedUsage {
    total: CodexTotals,
    last: CodexTotals,
    timestamp: i64,
    ancestor: Option<String>,
    model: Option<String>,
    follows_previous: bool,
    late_replay: bool,
    epoch: u32,
    compacted: bool,
    turn_id: Option<String>,
    response_claim: Option<ResponseClaim>,
}

impl InheritedUsage {
    fn group(&self) -> (Option<&str>, CodexTotals, CodexTotals) {
        match self.response_claim.as_ref().filter(|_| self.compacted) {
            Some(claim) => (
                Some(&claim.id),
                CodexTotals::default(),
                CodexTotals::default(),
            ),
            None => (None, self.total, self.last),
        }
    }

    fn coverage_epoch(&self) -> u32 {
        if self.compacted {
            0
        } else {
            self.epoch
        }
    }

    fn preference(&self) -> (bool, bool, bool) {
        let matched_response = self
            .response_claim
            .as_ref()
            .is_some_and(|claim| !claim.turn_conflict && !claim.id.trim().is_empty());
        (
            !self.follows_previous && !matched_response,
            self.turn_id.is_none(),
            self.model.is_none(),
        )
    }
}

impl CodexParseState {
    fn remember_inherited_usage(
        &mut self,
        total: Option<CodexTotals>,
        last: Option<CodexTotals>,
        timestamp: Option<&str>,
        count_turn: Option<&str>,
        record: Option<PendingUsage>,
        late_replay: bool,
    ) {
        let (Some(total), Some(snapshot_last)) = (total, last) else {
            return;
        };
        // A child's mtime cannot date a replayed increment.
        let Some(timestamp) = parse_codex_entry_timestamp(timestamp) else {
            return;
        };
        let context_turn = self.current_turn_id.as_deref().filter(|turn| {
            !late_replay && !self.forked_child_task_started_turn_ids.contains(*turn)
        });
        let count_turn_id = bound_turn([context_turn, count_turn]).ok().flatten();
        // Copied metadata can still be active in an intermediate parent's
        // own turns. Only use the older owner for turns predating that parent.
        let parent = self.session_forked_from_id.as_deref();
        let ancestor = self.forked_child_replay_session_id.as_deref().filter(|id| {
            Some(*id) != parent
                && turn_order_relative_to_thread(count_turn_id, parent)
                    .or_else(|| {
                        // For UUIDv4 turns use the same seconds precision as the replay gate.
                        let started = self
                            .current_turn_started_at
                            .filter(|_| count_turn_id.is_some() && count_turn_id == context_turn)?;
                        Some(started.cmp(&(uuid_v7_timestamp_ms(parent?)? / 1000)))
                    })
                    .is_some_and(|order| order.is_lt())
        });
        let owner = ancestor.or(parent);
        let record = record.filter(|record| {
            record
                .thread_id
                .as_deref()
                .is_none_or(|id| Some(id) == owner)
        });
        let compacted = record.as_ref().filter(|record| {
            record.compacted
                && !record.response_id.trim().is_empty()
                && snapshot_last == CodexTotals::default()
                && total == self.forked_child_inherited_baseline.unwrap_or_default()
        });
        let last = compacted.map_or(snapshot_last, |record| record.totals);
        let is_compaction = compacted.is_some();
        if (last.input == 0 && last.output == 0) || (!is_compaction && !last.is_within(total)) {
            return;
        }
        let record =
            record.filter(|record| is_compaction || (!record.compacted && record.totals == last));
        let response_turn = record
            .as_ref()
            .map(|record| record.bound_turn(context_turn, count_turn));
        let is_child_turn = |turn| {
            late_replay
                && (Some(turn) == self.current_turn_id.as_deref()
                    || turn_order_relative_to_thread(
                        Some(turn),
                        self.forked_child_session_id.as_deref(),
                    )
                    .is_some_and(|order| order.is_ge()))
        };
        let turn_id = count_turn_id
            .or_else(|| response_turn.and_then(Result::ok).flatten())
            .filter(|turn| !is_child_turn(turn))
            .map(str::to_owned);
        let turn_conflict = response_turn
            .is_some_and(|turn| turn.is_err() || turn.ok().flatten().is_some_and(is_child_turn));
        let response_claim = record.map(|record| ResponseClaim {
            id: record.response_id,
            turn_conflict,
        });
        let previous = self
            .inherited
            .last()
            .filter(|previous| previous.ancestor.as_deref().or(parent) == owner);
        let model = self
            .inherited_model
            .as_ref()
            .or(self.current_model.as_ref());
        // A late snapshot repeating the prefix of an earlier summary is
        // still part of that range. Within the actual replay, apply the
        // normal Codex reset heuristic to a previous modeled observation.
        let reset = previous.is_some_and(|previous| {
            !is_compaction
                && previous.late_replay == late_replay
                && previous.model.is_some()
                && total.delta_from(previous.total).is_none()
                && !total.looks_like_stale_regression(previous.total, last)
        });
        self.inherited.push(InheritedUsage {
            total,
            last,
            timestamp,
            ancestor: ancestor.map(str::to_owned),
            model: model.cloned(),
            follows_previous: previous
                .is_some_and(|prev| total.delta_from(prev.total) == Some(last)),
            late_replay,
            epoch: previous.map_or(0, |prev| prev.epoch.saturating_add(u32::from(reset))),
            compacted: is_compaction,
            turn_id,
            response_claim,
        });
    }
}

/// An increment covers `(total - last, total]` in each cumulative counter.
#[derive(Default)]
struct InheritedCoverage {
    input: BTreeMap<i64, i64>,
    output: BTreeMap<i64, i64>,
    cached: BTreeMap<i64, i64>,
    cache_write: BTreeMap<i64, i64>,
    reasoning: BTreeMap<i64, i64>,
}

impl InheritedCoverage {
    fn add(&mut self, total: CodexTotals, last: CodexTotals) -> CodexTotals {
        CodexTotals {
            input: cover(&mut self.input, total.input, last.input),
            output: cover(&mut self.output, total.output, last.output),
            cached: cover(&mut self.cached, total.cached, last.cached),
            cache_write: cover(&mut self.cache_write, total.cache_write, last.cache_write),
            reasoning: cover(&mut self.reasoning, total.reasoning, last.reasoning),
        }
    }
}

/// Add an interval to the disjoint union, returning only its uncovered length.
fn cover(ranges: &mut BTreeMap<i64, i64>, mut end: i64, last: i64) -> i64 {
    if last == 0 {
        return 0;
    }
    let mut start = end - last;
    let mut uncovered = last;
    if let Some((&left, &right)) = ranges.range(..=start).next_back() {
        if right >= end {
            return 0;
        }
        if right >= start {
            uncovered -= right - start;
            start = left;
        }
    }
    while let Some((&left, &right)) = ranges.range((Excluded(start), Included(end))).next() {
        uncovered -= right.min(end) - left;
        end = end.max(right);
        ranges.remove(&left);
    }
    ranges.insert(start, end);
    uncovered
}

struct ReplayCopy<'a> {
    owner: &'a str,
    row: &'a InheritedUsage,
    state: &'a CodexParseState,
    path: &'a Path,
    epoch: i64,
}

/// Siblings may start replaying after a reset, so their local reset numbers
/// need not match. Only a shared, unambiguous response with identical
/// counters can align their ranges.
fn align_replay_epochs(copies: &mut [ReplayCopy<'_>]) {
    if !copies.iter().any(|copy| copy.epoch != 0) {
        return;
    }

    // An edge stores how far the source's local epoch zero is from its
    // parent's. Moving that origin preserves every later reset in the source.
    fn root(links: &mut [(usize, i64)], index: usize) -> (usize, i64) {
        let mut root = index;
        let mut offset = 0;
        while links[root].0 != root {
            let (next, delta) = links[root];
            root = next;
            offset += delta;
        }
        links[index] = (root, offset);
        (root, offset)
    }

    let mut by_source = HashMap::new();
    let mut by_response = BTreeMap::new();
    let mut links = Vec::new();
    for copy in copies.iter() {
        let Some(claim) = copy.row.response_claim.as_ref().filter(|claim| {
            !copy.row.compacted && !claim.turn_conflict && !claim.id.trim().is_empty()
        }) else {
            continue;
        };
        let index = *by_source.entry((copy.owner, copy.path)).or_insert_with(|| {
            let index = links.len();
            links.push((index, 0));
            index
        });
        let (peer, peer_epoch) = *by_response
            .entry((copy.owner, claim.id.as_str(), copy.row.total, copy.row.last))
            .or_insert((index, copy.epoch));
        let (left, left_offset) = root(&mut links, index);
        let (right, right_offset) = root(&mut links, peer);
        if left != right {
            links[left] = (right, right_offset + peer_epoch - left_offset - copy.epoch);
        }
    }
    let mut origins = vec![0; links.len()];
    for index in 0..links.len() {
        let (group, offset) = root(&mut links, index);
        origins[group] = origins[group].min(offset);
    }
    for copy in copies.iter_mut().filter(|copy| !copy.row.compacted) {
        if let Some(&index) = by_source.get(&(copy.owner, copy.path)) {
            let (group, offset) = links[index];
            copy.epoch += offset - origins[group];
        }
    }
}

/// Only the first surviving generation below a missing rollout supplies its
/// history. Reconcile before date filtering so a restored original wins on
/// its own dates.
pub(crate) fn recover_orphan_usage<'a>(
    sources: impl Iterator<Item = (&'a Path, &'a CodexParseState)> + Clone,
    represented_elsewhere: impl Iterator<Item = &'a str>,
) -> (Vec<(UnifiedMessage, Option<String>)>, magpie::Responses) {
    let present: std::collections::HashSet<_> = sources
        .clone()
        .filter_map(|(path, state)| {
            state
                .session_id_from_meta
                .as_deref()
                .map(Cow::Borrowed)
                .or_else(|| {
                    state
                        .headless_thread_id
                        .is_none()
                        .then(|| thread_id_from_rollout_path(path).map(Cow::Owned))
                        .flatten()
                })
        })
        .chain(represented_elsewhere.map(Cow::Borrowed))
        .collect();
    let mut copies = Vec::new();
    for (path, state) in sources {
        let Some(parent) = state.session_forked_from_id.as_deref() else {
            continue;
        };
        if present.contains(parent) || state.session_owned_by_openclaw {
            continue;
        }
        for row in &state.inherited {
            let owner = row.ancestor.as_deref().unwrap_or(parent);
            if !present.contains(owner) {
                copies.push(ReplayCopy {
                    owner,
                    row,
                    state,
                    path,
                    epoch: i64::from(row.coverage_epoch()),
                });
            }
        }
    }
    align_replay_epochs(&mut copies);
    copies.sort_unstable_by_key(|copy| {
        (
            copy.owner,
            copy.epoch,
            copy.row.group(),
            copy.row.preference(),
            copy.row.timestamp,
            copy.state.session_id_from_meta.as_deref(),
            copy.path,
        )
    });

    let mut recovered = Vec::new();
    let mut responses = magpie::Responses::default();
    for thread in
        copies.chunk_by(|left, right| left.owner == right.owner && left.epoch == right.epoch)
    {
        let mut counts: Vec<_> = thread
            .chunk_by(|left, right| left.row.group() == right.row.group())
            .collect();
        // Account for evidenced increments first. Even a summary ending at
        // exactly the same total can fill uncovered counters.
        counts.sort_unstable_by_key(|copies| (copies[0].row.preference(), copies[0].row.group()));
        let mut covered = InheritedCoverage::default();
        for copies in counts {
            let ReplayCopy {
                owner,
                row,
                state,
                epoch,
                ..
            } = copies[0];
            let last = if row.compacted {
                row.last
            } else {
                covered.add(row.total, row.last)
            };
            let tokens = last.into_tokens();
            if tokens.total() == 0 {
                continue;
            }
            let model = row.model.as_deref().unwrap_or("unknown");
            let provider = state
                .inherited_provider
                .as_deref()
                .or_else(|| inferred_provider_from_model(model))
                .unwrap_or("openai");
            let mut message = UnifiedMessage::new_with_agent(
                "codex",
                model,
                provider,
                owner,
                row.timestamp,
                tokens,
                0.0,
                None,
            );
            let key = match row.group().0 {
                Some(response) => rollout_response_key("codex", owner, response),
                None => {
                    let cumulative = TokenCountIdentity::Cumulative {
                        scope: Cow::Borrowed(owner),
                        totals: row.total,
                    }
                    .into_key(&message);
                    format!("{cumulative}:replay:{epoch}:{:?}", row.last)
                }
            };
            let turn = bound_turn(
                copies
                    .iter()
                    .filter(|copy| copy.row.last == row.last)
                    .map(|copy| copy.row.turn_id.as_deref()),
            );
            for copy in copies {
                if let Some(claim) = &copy.row.response_claim {
                    responses.record(
                        key.clone(),
                        claim.id.clone(),
                        claim.turn_conflict
                            || last != row.last
                            || copy.row.last != row.last
                            || turn.is_err(),
                    );
                }
            }
            message.dedup_key = Some(key);
            let turn = turn
                .ok()
                .flatten()
                .filter(|_| last == row.last)
                .map(str::to_owned);
            recovered.push((message, turn));
        }
    }
    (recovered, responses)
}

fn remember_forked_child_inherited_baseline(
    state: &mut CodexParseState,
    info: &CodexInfo,
    timestamp: Option<&str>,
    count_turn: Option<&str>,
    record: Option<PendingUsage>,
) {
    let Some(total_usage) = info.total_token_usage.as_ref() else {
        return;
    };

    let totals = CodexTotals::from_usage(total_usage);
    state.remember_inherited_usage(
        Some(totals),
        info.last_token_usage.as_ref().map(CodexTotals::from_usage),
        timestamp,
        count_turn,
        record,
        false,
    );
    if total_usage.has_counters() {
        state.previous_totals = Some(totals);
        state.forked_child_inherited_baseline = Some(totals);
        state.forked_child_inherited_reported_total = reported_total_tokens(total_usage);
    }
}

fn forked_child_should_skip_inherited_snapshot(
    state: &CodexParseState,
    total_usage: Option<&CodexTokenUsage>,
    totals: Option<CodexTotals>,
) -> bool {
    if let (Some(usage), Some(baseline)) =
        (total_usage, state.forked_child_inherited_reported_total)
    {
        if reported_total_tokens(usage).is_some_and(|total| total <= baseline) {
            return true;
        }
    }

    if let (Some(totals), Some(baseline)) = (totals, state.forked_child_inherited_baseline) {
        return totals.is_within(baseline);
    }

    false
}

pub(crate) fn parse_codex_file_incremental(
    path: &Path,
    start_offset: u64,
    state: CodexParseState,
) -> ParsedCodexFile {
    parse_rollout(path, start_offset, state, None)
}

pub(super) fn parse_rollout(
    path: &Path,
    start_offset: u64,
    state: CodexParseState,
    history_turn: Option<fn(&str) -> bool>,
) -> ParsedCodexFile {
    let fallback_timestamp = file_modified_timestamp_ms(path);
    if is_zst_path(path) {
        return parse_codex_archive(path, fallback_timestamp, start_offset, state, history_turn);
    }

    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(_) => {
            return ParsedCodexFile {
                messages: Vec::new(),
                has_explicit_zero_token_count: false,
                fallback_timestamp_indices: Vec::new(),
                consumed_offset: start_offset,
                parse_succeeded: false,
                unresolved_model_events: false,
                state,
            };
        }
    };

    if file.seek(SeekFrom::Start(start_offset)).is_err() {
        return ParsedCodexFile {
            messages: Vec::new(),
            has_explicit_zero_token_count: false,
            fallback_timestamp_indices: Vec::new(),
            consumed_offset: start_offset,
            parse_succeeded: false,
            unresolved_model_events: false,
            state,
        };
    }

    let reader = BufReader::new(file);
    parse_codex_reader(
        reader,
        path,
        fallback_timestamp,
        start_offset,
        state,
        history_turn,
    )
}

fn extract_model(payload: &CodexPayload) -> Option<String> {
    payload
        .model_info
        .as_ref()
        .and_then(|mi| mi.slug.clone())
        .filter(|s| !s.is_empty())
        .or(payload.model.clone().filter(|s| !s.is_empty()))
        .or(payload.model_name.clone().filter(|s| !s.is_empty()))
        .or(payload.info.as_ref().and_then(extract_model_from_info))
}

fn extract_model_from_info(info: &CodexInfo) -> Option<String> {
    info.model
        .clone()
        .filter(|s| !s.is_empty())
        .or(info.model_name.clone().filter(|s| !s.is_empty()))
}

struct CodexHeadlessUsage {
    input: i64,
    output: i64,
    cached: i64,
    cache_write: i64,
    model: Option<String>,
    timestamp_ms: Option<i64>,
}

fn parse_codex_headless_line(
    line: &str,
    session_id: &str,
    current_model: &mut Option<String>,
    fallback_timestamp: i64,
    session_provider: Option<&str>,
    session_agent: &Option<String>,
    session_is_headless: bool,
) -> Option<(UnifiedMessage, bool)> {
    let mut bytes = line.as_bytes().to_vec();
    let value: Value = simd_json::from_slice(&mut bytes).ok()?;

    if let Some(model) = extract_model_from_value(&value) {
        *current_model = Some(model);
    }

    let usage = extract_headless_usage(&value)?;
    let model = usage
        .model
        .or_else(|| current_model.clone())
        .unwrap_or_else(|| "unknown".to_string());
    let timestamp = usage.timestamp_ms.unwrap_or(fallback_timestamp);

    if usage.input <= 0 && usage.output <= 0 && usage.cached <= 0 && usage.cache_write <= 0 {
        return None;
    }

    let provider = session_provider
        .or_else(|| inferred_provider_from_model(&model))
        .unwrap_or("openai");
    let agent = if session_is_headless {
        Some(CODEX_HEADLESS_AGENT.to_string())
    } else {
        session_agent.clone()
    };

    Some((
        UnifiedMessage::new_with_agent(
            "codex",
            model,
            provider,
            session_id.to_string(),
            timestamp,
            TokenBreakdown {
                input: usage.input.max(0),
                output: usage.output.max(0),
                cache_read: usage.cached.max(0),
                cache_write: usage.cache_write,
                reasoning: 0,
            },
            0.0,
            agent,
        ),
        usage.timestamp_ms.is_none(),
    ))
}

fn extract_headless_usage(value: &Value) -> Option<CodexHeadlessUsage> {
    let usage = value
        .get("usage")
        .or_else(|| value.get("data").and_then(|data| data.get("usage")))
        .or_else(|| value.get("result").and_then(|data| data.get("usage")))
        .or_else(|| value.get("response").and_then(|data| data.get("usage")))?;

    let input_tokens = extract_i64(usage.get("input_tokens"))
        .or_else(|| extract_i64(usage.get("prompt_tokens")))
        .or_else(|| extract_i64(usage.get("input")))
        .unwrap_or(0);
    let output_tokens = extract_i64(usage.get("output_tokens"))
        .or_else(|| extract_i64(usage.get("completion_tokens")))
        .or_else(|| extract_i64(usage.get("output")))
        .unwrap_or(0);
    let cached_tokens = extract_i64(usage.get("cached_input_tokens"))
        .or_else(|| extract_i64(usage.get("cache_read_input_tokens")))
        .or_else(|| extract_i64(usage.get("cached_tokens")))
        .unwrap_or(0);
    let uncached = input_tokens.saturating_sub(cached_tokens);
    let cache_write = extract_i64(usage.get("cache_write_input_tokens"))
        .unwrap_or(0)
        .clamp(0, uncached.max(0));

    let model = extract_model_from_value(value)
        .or_else(|| value.get("data").and_then(extract_model_from_value));
    let timestamp_ms = extract_timestamp_from_value(value);

    Some(CodexHeadlessUsage {
        input: uncached - cache_write,
        output: output_tokens,
        cached: cached_tokens,
        cache_write,
        model,
        timestamp_ms,
    })
}

fn extract_model_from_value(value: &Value) -> Option<String> {
    extract_string(value.get("model"))
        .or_else(|| extract_string(value.get("model_name")))
        .or_else(|| {
            value
                .get("data")
                .and_then(|data| extract_string(data.get("model")))
        })
        .or_else(|| {
            value
                .get("data")
                .and_then(|data| extract_string(data.get("model_name")))
        })
        .or_else(|| {
            value
                .get("response")
                .and_then(|data| extract_string(data.get("model")))
        })
}

fn extract_timestamp_from_value(value: &Value) -> Option<i64> {
    value
        .get("timestamp")
        .or_else(|| value.get("time"))
        .or_else(|| value.get("created_at"))
        .or_else(|| value.get("data").and_then(|data| data.get("timestamp")))
        .and_then(parse_timestamp_value)
}

/// Prefixes Codex prepends to context it injects as `user_message` events.
/// These are the bodies that must NOT be counted as human turns.
const CODEX_SYSTEM_INJECTED_PREFIXES: [&str; 3] = [
    "<environment_context>",
    "<system-reminder>",
    "<user_instructions>",
];

/// Returns true when a Codex `user_message` payload represents real human input
/// rather than system-injected context. Codex stores the body as a plain string
/// in `payload.message`; the harness injects context blocks that open with one of
/// the known tags in [`CODEX_SYSTEM_INJECTED_PREFIXES`] after trimming. Matching
/// those specific prefixes — rather than any leading `<` — avoids dropping
/// legitimate human prompts that happen to start with markup (asking about a
/// `<div>`, pasting an XML snippet, etc.). The `kind` field can't be used to
/// distinguish them: both human and injected bodies appear as `kind:"plain"` or
/// with no `kind` at all.
pub(crate) fn codex_message_is_human_turn(message: Option<&str>) -> bool {
    match message {
        Some(text) => {
            let trimmed = text.trim_start();
            !CODEX_SYSTEM_INJECTED_PREFIXES
                .iter()
                .any(|prefix| trimmed.starts_with(prefix))
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Cursor, Error, ErrorKind, Seek, SeekFrom, Write};
    use tempfile::NamedTempFile;

    const CODEX_DURATION_FIXTURE: &str =
        include_str!("../../tests/fixtures/codex_duration_timing.jsonl");

    #[test]
    fn codex_human_turn_matches_only_known_system_tags() {
        // Real human prompts that happen to start with markup must still count.
        assert!(codex_message_is_human_turn(Some(
            "how do I center a <div>?"
        )));
        assert!(codex_message_is_human_turn(Some("<div>hi</div>")));
        assert!(codex_message_is_human_turn(Some("  plain question")));
        // Known system-injected context blocks are not human turns.
        assert!(!codex_message_is_human_turn(Some(
            "<environment_context>cwd=/tmp</environment_context>"
        )));
        assert!(!codex_message_is_human_turn(Some(
            "  <system-reminder>be concise</system-reminder>"
        )));
        assert!(!codex_message_is_human_turn(Some(
            "<user_instructions>do X</user_instructions>"
        )));
        // A missing body is never a human turn.
        assert!(!codex_message_is_human_turn(None));
    }

    fn create_test_file(content: &str) -> NamedTempFile {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(content.as_bytes()).unwrap();
        file.flush().unwrap();
        file
    }

    const CODEX_COMPACTION_FIXTURE: &str = concat!(
        r#"{"type":"session_meta","payload":{"id":"session"}}"#,
        "\n",
        r#"{"type":"turn_context","payload":{"turn_id":"turn-1","model":"gpt-5.5"}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:01:05Z","type":"token_usage_record","payload":{"thread_id":"session","turn_id":"turn-1","response_id":"resp-1","usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":10}}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:01:06Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":10},"last_token_usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":10}}}}"#,
        "\n",
        r#"{"type":"turn_context","payload":{"turn_id":"turn-2","model":"gpt-5.5"}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:02:05Z","type":"token_usage_record","payload":{"thread_id":"session","turn_id":"turn-2","response_id":"resp-2","usage":{"input_tokens":500,"cached_input_tokens":200,"output_tokens":40}}}"#,
        "\n",
        r#"{"type":"compacted","payload":{"message":"","replacement_history":[]}}"#,
        "\n",
        r#"{"type":"world_state","payload":{}}"#,
        "\n",
        r#"{"type":"turn_context","payload":{"turn_id":"turn-2","model":"gpt-5.5"}}"#,
        "\n",
        r#"{"type":"event_msg","payload":{"type":"thread_settings_applied","thread_id":"session"}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:02:07Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":10},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0}}}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:02:08Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":10},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0}}}}"#,
        "\n",
        r#"{"type":"turn_context","payload":{"turn_id":"turn-3","model":"gpt-5.5"}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:03:05Z","type":"token_usage_record","payload":{"thread_id":"session","turn_id":"turn-3","response_id":"resp-3","usage":{"input_tokens":50,"cached_input_tokens":0,"output_tokens":5}}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:03:06Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":150,"cached_input_tokens":80,"output_tokens":15},"last_token_usage":{"input_tokens":50,"cached_input_tokens":0,"output_tokens":5}}}}"#,
        "\n"
    );

    #[test]
    fn compaction_usage_is_counted_once_when_totals_do_not_advance() {
        let file = create_test_file(CODEX_COMPACTION_FIXTURE);

        let messages = parse_codex_file(file.path());
        assert_eq!(messages.iter().map(|m| m.tokens.total()).sum::<i64>(), 705);
        assert_eq!(
            messages.iter().map(|m| m.tokens.cache_read).sum::<i64>(),
            280
        );
        assert_eq!(messages.len(), 3);
        assert_ne!(messages[0].dedup_key, messages[1].dedup_key);
    }

    #[test]
    fn orphan_recovers_compaction_once_after_appending_to_cached_replay() {
        let child = r#"{"type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-000000000001","forked_from_id":"session"}}"#;
        let fixture = CODEX_COMPACTION_FIXTURE.replace(
            r#""turn_id":"turn-2","response_id":"resp-2""#,
            r#""response_id":"resp-2""#,
        );
        let (prefix, suffix) = fixture.split_once("{\"type\":\"compacted\"").unwrap();
        let file = create_test_file(&format!("{child}\n{prefix}"));
        let initial = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        let state = bincode::deserialize(&bincode::serialize(&initial.state).unwrap()).unwrap();
        let mut writable = file.reopen().unwrap();
        writable.seek(SeekFrom::End(0)).unwrap();
        write!(writable, "{{\"type\":\"compacted\"{suffix}").unwrap();
        let appended = parse_codex_file_incremental(file.path(), initial.consumed_offset, state);
        let full = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        let recover = |state| {
            recover_orphan_usage(std::iter::once((file.path(), state)), std::iter::empty()).0
        };
        let messages = recover(&appended.state);
        assert_eq!(messages, recover(&full.state));
        assert_eq!(messages.len(), 3);
        assert_eq!(
            messages.iter().map(|(m, _)| m.tokens.total()).sum::<i64>(),
            705
        );
    }

    #[test]
    fn compaction_does_not_cross_a_different_context_or_thread() {
        let original = concat!(
            r#"{"type":"world_state","payload":{}}"#,
            "\n",
            r#"{"type":"turn_context","payload":{"turn_id":"turn-2","model":"gpt-5.5"}}"#
        );
        for replacement in [
            original.replace("turn-2", "turn-other"),
            original.replace("gpt-5.5", "other-model"),
        ] {
            let fixture = CODEX_COMPACTION_FIXTURE.replacen(original, &replacement, 1);
            let file = create_test_file(&fixture);
            let messages = parse_codex_file(file.path());
            assert_eq!(messages.iter().map(|m| m.tokens.total()).sum::<i64>(), 165);
        }

        let fixture = CODEX_COMPACTION_FIXTURE.replace(
            r#"{"type":"event_msg","payload":{"type":"thread_settings_applied","thread_id":"session"}}"#,
            r#"{"type":"event_msg","payload":{"type":"thread_settings_applied","thread_id":"other"}}"#,
        );
        let file = create_test_file(&fixture);
        let messages = parse_codex_file(file.path());
        assert_eq!(messages.iter().map(|m| m.tokens.total()).sum::<i64>(), 165);

        let fixture = CODEX_COMPACTION_FIXTURE.replace(
            r#""thread_id":"session","turn_id":"turn-2","response_id":"resp-2""#,
            r#""thread_id":"other","turn_id":"turn-2","response_id":"resp-2""#,
        );
        let file = create_test_file(&fixture);
        let messages = parse_codex_file(file.path());
        assert_eq!(messages.iter().map(|m| m.tokens.total()).sum::<i64>(), 165);
    }

    #[test]
    fn compaction_incremental_parse_matches_full_parse_at_every_line() {
        let empty_last = CODEX_COMPACTION_FIXTURE.replace(
            r#""last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0}"#,
            r#""last_token_usage":{}"#,
        );
        let path = Path::new("session.jsonl");
        for fixture in [CODEX_COMPACTION_FIXTURE, empty_last.as_str()] {
            let full = parse_codex_reader(
                Cursor::new(fixture),
                path,
                0,
                0,
                CodexParseState::default(),
                None,
            );
            let mut state = CodexParseState::default();
            let mut messages = Vec::new();
            for line in fixture.split_inclusive('\n') {
                let parsed = parse_codex_reader(Cursor::new(line), path, 0, 0, state, None);
                messages.extend(parsed.messages);
                state = bincode::deserialize(&bincode::serialize(&parsed.state).unwrap()).unwrap();
            }
            assert_eq!(messages, full.messages);
            assert_eq!(messages.iter().map(|m| m.tokens.total()).sum::<i64>(), 705);
        }
    }

    #[test]
    fn compaction_already_in_snapshot_is_not_counted_twice() {
        let fixture = CODEX_COMPACTION_FIXTURE
            .replace(
                r#"{"input_tokens":100,"cached_input_tokens":80,"output_tokens":10},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0}"#,
                r#"{"input_tokens":600,"cached_input_tokens":280,"output_tokens":50},"last_token_usage":{"input_tokens":500,"cached_input_tokens":200,"output_tokens":40}"#,
            )
            .replace(
                r#"{"input_tokens":150,"cached_input_tokens":80,"output_tokens":15}"#,
                r#"{"input_tokens":650,"cached_input_tokens":280,"output_tokens":55}"#,
            );
        let messages = parse_codex_file(create_test_file(&fixture).path());
        assert_eq!(messages.len(), 3);
        assert_eq!(messages.iter().map(|m| m.tokens.total()).sum::<i64>(), 705);
    }

    struct FailAfterFirstLine {
        inner: Cursor<Vec<u8>>,
        fail_next_read: bool,
    }

    impl FailAfterFirstLine {
        fn new(contents: &str) -> Self {
            Self {
                inner: Cursor::new(contents.as_bytes().to_vec()),
                fail_next_read: false,
            }
        }
    }

    impl std::io::Read for FailAfterFirstLine {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.inner.read(buf)
        }
    }

    impl BufRead for FailAfterFirstLine {
        fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
            if self.fail_next_read {
                return Err(Error::new(ErrorKind::InvalidData, "synthetic read failure"));
            }
            self.inner.fill_buf()
        }

        fn consume(&mut self, amt: usize) {
            self.inner.consume(amt);
            self.fail_next_read |= amt != 0;
        }
    }

    #[test]
    fn test_headless_usage_line() {
        let content = r#"{"type":"turn.completed","model":"gpt-4o-mini","usage":{"input_tokens":120,"cached_input_tokens":20,"output_tokens":30}}"#;
        let file = create_test_file(content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-4o-mini");
        assert_eq!(messages[0].tokens.input, 100);
        assert_eq!(messages[0].tokens.output, 30);
        assert_eq!(messages[0].tokens.cache_read, 20);
    }

    #[test]
    fn test_token_count_durations_are_non_overlapping() {
        let file = create_test_file(CODEX_DURATION_FIXTURE);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 3);
        assert_eq!(
            messages
                .iter()
                .map(|message| message.duration_ms)
                .collect::<Vec<_>>(),
            vec![Some(1_000), Some(4_000), Some(2_000)]
        );
    }

    #[test]
    fn test_token_count_durations_ignore_invalid_equal_and_backward_timestamps() {
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.4"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#,
            "\n",
            r#"{"timestamp":"not-a-timestamp","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":15,"cached_input_tokens":3,"output_tokens":5,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":5,"cached_input_tokens":1,"output_tokens":2,"reasoning_output_tokens":0}}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":20,"cached_input_tokens":4,"output_tokens":6,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":5,"cached_input_tokens":1,"output_tokens":1,"reasoning_output_tokens":0}}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:00.500Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":25,"cached_input_tokens":5,"output_tokens":8,"reasoning_output_tokens":2},"last_token_usage":{"input_tokens":5,"cached_input_tokens":1,"output_tokens":2,"reasoning_output_tokens":1}}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:04Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":35,"cached_input_tokens":7,"output_tokens":11,"reasoning_output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#,
            "\n"
        ));

        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());

        assert!(parsed.parse_succeeded);
        assert_eq!(parsed.messages.len(), 5);
        assert_eq!(
            parsed
                .messages
                .iter()
                .map(|message| message.duration_ms)
                .collect::<Vec<_>>(),
            vec![Some(1_000), None, None, None, Some(3_000)]
        );
        assert_eq!(
            parsed.state.last_accepted_token_timestamp_ms,
            parse_codex_entry_timestamp(Some("2026-01-01T00:00:04Z"))
        );
        assert_eq!(
            parsed.consumed_offset,
            file.as_file().metadata().unwrap().len()
        );
    }

    #[test]
    fn test_duration_fixture_incremental_parse_matches_full_parse() {
        let lines = CODEX_DURATION_FIXTURE.lines().collect::<Vec<_>>();
        let initial_content = format!("{}\n", lines[..5].join("\n"));
        let appended_content = format!("{}\n", lines[5..].join("\n"));
        let file = create_test_file(&initial_content);
        let initial_size = file.as_file().metadata().unwrap().len();

        let initial = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(initial.messages.len(), 1);
        assert_eq!(initial.messages[0].duration_ms, Some(1_000));
        assert_eq!(
            initial.state.last_accepted_token_timestamp_ms,
            parse_codex_entry_timestamp(Some("2040-01-01T00:00:01Z"))
        );

        let mut reopened = file.reopen().unwrap();
        reopened.seek(SeekFrom::End(0)).unwrap();
        reopened.write_all(appended_content.as_bytes()).unwrap();
        reopened.flush().unwrap();

        let incremental =
            parse_codex_file_incremental(file.path(), initial_size, initial.state.clone());
        let mut combined = initial.messages;
        combined.extend(incremental.messages);

        let full = parse_codex_file(file.path());
        assert_eq!(combined, full);
        assert_eq!(
            full.iter()
                .map(|message| message.duration_ms)
                .collect::<Vec<_>>(),
            vec![Some(1_000), Some(4_000), Some(2_000)]
        );
    }

    #[test]
    fn test_headless_usage_nested_data() {
        let content = r#"{"type":"result","data":{"model_name":"gpt-4o","usage":{"input_tokens":50,"cached_input_tokens":5,"output_tokens":12}}}"#;
        let file = create_test_file(content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-4o");
        assert_eq!(messages[0].tokens.input, 45);
        assert_eq!(messages[0].tokens.output, 12);
        assert_eq!(messages[0].tokens.cache_read, 5);
    }

    #[test]
    fn test_incremental_parse_matches_full_parse_for_appended_lines() {
        let file = create_test_file(concat!(
            r#"{"type":"session_meta","payload":{"source":"chat","model_provider":"openai","agent_nickname":"builder","cwd":"/Users/alice/codex-demo"}}"#,
            "\n",
            r#"{"type":"turn_context","payload":{"model":"gpt-5.4"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
            "\n"
        ));

        let initial_size = file.as_file().metadata().unwrap().len();
        let initial = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(initial.messages.len(), 1);
        assert_eq!(initial.consumed_offset, initial_size);
        assert_eq!(
            initial.messages[0].workspace_key.as_deref(),
            Some("/Users/alice/codex-demo")
        );
        assert_eq!(
            initial.messages[0].workspace_label.as_deref(),
            Some("codex-demo")
        );

        let appended = concat!(
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":15,"cached_input_tokens":3,"output_tokens":5},"last_token_usage":{"input_tokens":5,"cached_input_tokens":1,"output_tokens":2}}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":22,"cached_input_tokens":4,"output_tokens":7},"last_token_usage":{"input_tokens":7,"cached_input_tokens":1,"output_tokens":2}}}}"#,
            "\n"
        );

        let mut reopened = file.reopen().unwrap();
        reopened.seek(SeekFrom::End(0)).unwrap();
        reopened.write_all(appended.as_bytes()).unwrap();
        reopened.flush().unwrap();

        let incremental =
            parse_codex_file_incremental(file.path(), initial_size, initial.state.clone());
        let mut combined = initial.messages.clone();
        combined.extend(incremental.messages);
        assert_eq!(
            incremental.consumed_offset,
            file.as_file().metadata().unwrap().len()
        );

        let full = parse_codex_file(file.path());
        assert_eq!(combined, full);
        assert_eq!(
            combined
                .iter()
                .map(|msg| msg.workspace_key.as_deref())
                .collect::<Vec<_>>(),
            vec![
                Some("/Users/alice/codex-demo"),
                Some("/Users/alice/codex-demo"),
                Some("/Users/alice/codex-demo")
            ]
        );
    }

    #[test]
    fn test_token_count_before_turn_context_uses_later_model() {
        let file = create_test_file(concat!(
            r#"{"type":"session_meta","payload":{"source":"interactive","model_provider":"openai","agent_nickname":"builder","cwd":"/Users/alice/codex-demo"}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":15,"cached_input_tokens":3,"output_tokens":5,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":5,"cached_input_tokens":1,"output_tokens":2,"reasoning_output_tokens":0}}}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:04Z","type":"turn_context","payload":{"model":"gpt-5.5"}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:05Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":22,"cached_input_tokens":4,"output_tokens":7,"reasoning_output_tokens":2},"last_token_usage":{"input_tokens":7,"cached_input_tokens":1,"output_tokens":2,"reasoning_output_tokens":1}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 3);
        assert_eq!(
            messages
                .iter()
                .map(|message| message.model_id.as_str())
                .collect::<Vec<_>>(),
            vec!["gpt-5.5", "gpt-5.5", "gpt-5.5"]
        );
        assert_eq!(
            messages
                .iter()
                .map(|message| message.workspace_key.as_deref())
                .collect::<Vec<_>>(),
            vec![
                Some("/Users/alice/codex-demo"),
                Some("/Users/alice/codex-demo"),
                Some("/Users/alice/codex-demo")
            ]
        );
        assert_eq!(messages[0].tokens.input, 8);
        assert_eq!(messages[0].tokens.output, 2);
        assert_eq!(messages[0].tokens.cache_read, 2);
        assert_eq!(messages[0].tokens.reasoning, 1);
        assert_eq!(messages[1].tokens.input, 4);
        assert_eq!(messages[1].tokens.output, 2);
        assert_eq!(messages[1].tokens.cache_read, 1);
        assert_eq!(messages[1].tokens.reasoning, 0);
        assert_eq!(messages[2].tokens.input, 6);
        assert_eq!(messages[1].tokens.output, 2);
        assert_eq!(messages[2].tokens.cache_read, 1);
        assert_eq!(messages[2].tokens.reasoning, 1);

        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(!parsed.unresolved_model_events);
    }

    #[test]
    fn test_token_count_without_model_stays_unknown_but_is_not_cacheable() {
        let file = create_test_file(concat!(
            r#"{"type":"session_meta","payload":{"source":"interactive","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#,
            "\n"
        ));

        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());

        assert!(parsed.parse_succeeded);
        assert!(parsed.unresolved_model_events);
        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(parsed.messages[0].model_id, "unknown");
    }

    #[test]
    fn test_model_only_headless_line_flushes_pending_token_counts() {
        let file = create_test_file(concat!(
            r#"{"type":"session_meta","payload":{"source":"interactive","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#,
            "\n",
            r#"{"model":"gpt-5.5","type":"metadata"}"#,
            "\n"
        ));

        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());

        assert!(parsed.parse_succeeded);
        assert!(!parsed.unresolved_model_events);
        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(parsed.messages[0].model_id, "gpt-5.5");
    }

    #[test]
    fn test_parse_reader_marks_failure_on_line_read_error() {
        let reader = FailAfterFirstLine::new(concat!(
            r#"{"type":"turn_context","payload":{"model":"gpt-5.4"}}"#,
            "\n",
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
            "\n"
        ));

        let parsed = parse_codex_reader(
            reader,
            Path::new("session.jsonl"),
            0,
            0,
            CodexParseState::default(),
            None,
        );

        assert!(!parsed.parse_succeeded);
        assert!(parsed.messages.is_empty());
    }

    #[test]
    fn test_parse_file_returns_empty_on_invalid_utf8_line_error() {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(
            concat!(
                r#"{"type":"turn_context","payload":{"model":"gpt-5.4"}}"#,
                "\n"
            )
            .as_bytes(),
        )
        .unwrap();
        file.write_all(&[0xff, b'\n']).unwrap();
        file.flush().unwrap();

        let messages = parse_codex_file(file.path());
        assert!(messages.is_empty());

        let incremental = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(!incremental.parse_succeeded);
    }

    #[test]
    fn test_parse_file_preserves_valid_messages_after_late_invalid_utf8_line_error() {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(
            concat!(
                r#"{"type":"turn_context","payload":{"model":"gpt-5.4"}}"#,
                "\n",
                r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
                "\n"
            )
            .as_bytes(),
        )
        .unwrap();
        file.write_all(&[0xff, b'\n']).unwrap();
        file.flush().unwrap();

        let messages = parse_codex_file(file.path());
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-5.4");
        assert_eq!(messages[0].tokens.input, 8);
        assert_eq!(messages[0].tokens.output, 3);
        assert_eq!(messages[0].tokens.cache_read, 2);

        let incremental = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(!incremental.parse_succeeded);
        assert_eq!(incremental.messages.len(), 1);
    }

    #[test]
    fn test_session_meta_exec_marks_headless() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"originator":"codex_exec","source":"exec"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#;
        let content = format!("{}\n{}", line1, line2);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].agent.as_deref(), Some(CODEX_HEADLESS_AGENT));
    }

    #[test]
    fn test_session_meta_openclaw_originator_retags_the_rollout_as_openclaw() {
        // OpenClaw drives Codex app-server with `clientInfo.name: "openclaw"`,
        // which Codex records as the rollout's originator. The turns are
        // OpenClaw's usage, so they leave the parser tagged `openclaw` and
        // keyed by the Codex thread id instead of the file stem.
        let line1 = r#"{"timestamp":"2026-08-30T10:00:00Z","type":"session_meta","payload":{"id":"thread-1","originator":"openclaw","cli_version":"0.120.0","source":"cli","model_provider":"openai","cwd":"/Users/alice/.openclaw/workspace"}}"#;
        let line2 = r#"{"timestamp":"2026-08-30T10:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2-codex"}}"#;
        let line3 = r#"{"timestamp":"2026-08-30T10:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30}}}}"#;
        let content = format!("{}\n{}\n{}\n", line1, line2, line3);
        let file = create_test_file(&content);

        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(parsed.parse_succeeded);
        assert!(parsed.state.session_owned_by_openclaw);
        assert_eq!(parsed.consumed_offset, content.len() as u64);
        assert_eq!(parsed.messages.len(), 1);
        let message = &parsed.messages[0];
        assert_eq!(message.client, "openclaw");
        assert_eq!(message.session_id, "thread-1");
        assert_eq!(message.model_id, "gpt-5.2-codex");
        assert_eq!(message.provider_id, "openai");
        assert_eq!(message.tokens.input, 80);
        assert_eq!(message.tokens.cache_read, 20);
        assert_eq!(message.tokens.output, 30);

        // Case only differs by product spelling; still OpenClaw.
        let capitalized =
            content.replace(r#""originator":"openclaw""#, r#""originator":"OpenClaw""#);
        let file = create_test_file(&capitalized);
        let messages = parse_codex_file(file.path());
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].client, "openclaw");
    }

    #[test]
    fn test_openclaw_ownership_survives_incremental_resume() {
        let head = concat!(
            r#"{"timestamp":"2026-08-30T10:00:00Z","type":"session_meta","payload":{"id":"thread-1","originator":"openclaw","source":"cli","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2-codex"}}"#,
            "\n"
        );
        let file = create_test_file(head);
        let first = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(first.messages.is_empty());
        assert!(first.state.session_owned_by_openclaw);
        assert_eq!(first.consumed_offset, head.len() as u64);

        // A later turn appends token counts; the resumed parse never re-reads
        // the session_meta line, so ownership has to come from the state.
        let tail = concat!(
            r#"{"timestamp":"2026-08-30T10:05:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30}}}}"#,
            "\n"
        );
        std::fs::OpenOptions::new()
            .append(true)
            .open(file.path())
            .unwrap()
            .write_all(tail.as_bytes())
            .unwrap();

        let resumed = parse_codex_file_incremental(file.path(), first.consumed_offset, first.state);
        assert_eq!(resumed.messages.len(), 1);
        assert_eq!(resumed.messages[0].client, "openclaw");
        assert_eq!(resumed.messages[0].session_id, "thread-1");
        assert_eq!(resumed.consumed_offset, (head.len() + tail.len()) as u64);
    }

    #[test]
    fn test_other_originators_stay_codex() {
        for originator in ["codex_cli_rs", "codex-tui", "Codex Desktop", "codex_exec"] {
            let line1 = format!(
                r#"{{"timestamp":"2026-08-30T10:00:00Z","type":"session_meta","payload":{{"id":"thread-1","originator":"{originator}","source":"cli","model_provider":"openai"}}}}"#
            );
            let line2 = r#"{"timestamp":"2026-08-30T10:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
            let line3 = r#"{"timestamp":"2026-08-30T10:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#;
            let file = create_test_file(&format!("{}\n{}\n{}", line1, line2, line3));
            let messages = parse_codex_file(file.path());
            assert_eq!(
                messages.len(),
                1,
                "originator {originator:?} must keep parsing"
            );
            assert_eq!(messages[0].client, "codex");
            assert_ne!(messages[0].session_id, "thread-1");
        }
    }

    #[test]
    fn test_replayed_parent_originator_does_not_claim_a_forked_child() {
        // A child the user forked in Codex from an OpenClaw-driven thread
        // replays the parent's session_meta (originator openclaw) before its
        // own turns. Ownership comes from the child's own metadata only.
        let child_by_user = concat!(
            r#"{"timestamp":"2026-08-30T10:01:00Z","type":"session_meta","payload":{"id":"child","forked_from_id":"parent","originator":"Codex Desktop","source":"vscode","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:00:00Z","type":"session_meta","payload":{"id":"parent","originator":"openclaw","source":"cli","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30}}}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:01:02Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:01:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":150,"cached_input_tokens":30,"output_tokens":45},"last_token_usage":{"input_tokens":50,"cached_input_tokens":10,"output_tokens":15}}}}"#,
            "\n"
        );
        let file = create_test_file(child_by_user);
        let messages = parse_codex_file(file.path());
        assert!(!messages.is_empty());
        assert!(messages.iter().all(|m| m.client == "codex"), "{messages:?}");

        // The mirror image: OpenClaw forked the thread itself.
        let child_by_openclaw = child_by_user.replace(
            r#""id":"child","forked_from_id":"parent","originator":"Codex Desktop""#,
            r#""id":"child","forked_from_id":"parent","originator":"openclaw""#,
        );
        let file = create_test_file(&child_by_openclaw);
        let messages = parse_codex_file(file.path());
        assert!(!messages.is_empty());
        assert!(
            messages.iter().all(|m| m.client == "openclaw"),
            "{messages:?}"
        );
        assert!(
            messages.iter().all(|m| m.session_id == "child"),
            "{messages:?}"
        );
    }

    #[test]
    fn test_turn_coverage_records_the_turns_usage_was_emitted_under() {
        // OpenClaw's transcript mirrors a Codex turn by (thread, turn id), so
        // a rollout has to say which turns it holds usage for. Either of
        // `task_started` and `turn_context` announces a turn; the coverage
        // survives an incremental resume; a rollout written before Codex
        // stamped turn ids can only be matched thread-wide and says so.
        let turn_a = concat!(
            r#"{"timestamp":"2026-08-30T10:00:00Z","type":"session_meta","payload":{"id":"thread-1","originator":"openclaw","source":"cli","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:00:01Z","type":"event_msg","payload":{"type":"task_started","turn_id":"turn-a","started_at":1756548001}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:00:01Z","type":"turn_context","payload":{"turn_id":"turn-a","model":"gpt-5.2-codex"}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30}}}}"#,
            "\n",
        );
        let later_turns = concat!(
            // Announced by `turn_context` alone.
            r#"{"timestamp":"2026-08-30T10:01:01Z","type":"turn_context","payload":{"turn_id":"turn-b","model":"gpt-5.2-codex"}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:01:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":250,"cached_input_tokens":40,"output_tokens":75},"last_token_usage":{"input_tokens":150,"cached_input_tokens":20,"output_tokens":45}}}}"#,
            "\n",
            // Announced by `task_started` alone.
            r#"{"timestamp":"2026-08-30T10:02:01Z","type":"event_msg","payload":{"type":"task_started","turn_id":"turn-c","started_at":1756548121}}"#,
            "\n",
            r#"{"timestamp":"2026-08-30T10:02:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":400,"cached_input_tokens":60,"output_tokens":100},"last_token_usage":{"input_tokens":150,"cached_input_tokens":20,"output_tokens":25}}}}"#,
            "\n",
        );
        let expected_turns = |turns: &[&str]| CodexTurnCoverage {
            responses: Default::default(),
            turn_ids: turns.iter().map(|turn| turn.to_string()).collect(),
            without_turn_id: false,
        };

        let file = create_test_file(&format!("{turn_a}{later_turns}"));
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(parsed.messages.len(), 3);
        assert_eq!(
            parsed.state.turn_coverage,
            expected_turns(&["turn-a", "turn-b", "turn-c"])
        );

        // Read in two chunks, the way the cache resumes an appended rollout.
        let file = create_test_file(turn_a);
        let first = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(first.state.turn_coverage, expected_turns(&["turn-a"]));
        std::fs::OpenOptions::new()
            .append(true)
            .open(file.path())
            .unwrap()
            .write_all(later_turns.as_bytes())
            .unwrap();
        let resumed = parse_codex_file_incremental(file.path(), first.consumed_offset, first.state);
        assert_eq!(resumed.messages.len(), 2);
        assert_eq!(
            resumed.state.turn_coverage,
            expected_turns(&["turn-a", "turn-b", "turn-c"])
        );

        // No turn ids anywhere: usage was emitted, but under no turn.
        let unstamped = turn_a
            .replace(r#""turn_id":"turn-a","#, "")
            .replace(r#"{"turn_id":"turn-a","model""#, r#"{"model""#);
        assert!(!unstamped.contains("turn_id"), "{unstamped}");
        let file = create_test_file(&unstamped);
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(
            parsed.state.turn_coverage,
            CodexTurnCoverage {
                responses: Default::default(),
                turn_ids: Default::default(),
                without_turn_id: true,
            }
        );

        // A turn that arrives without an id after turns that had one (a
        // resume under an older Codex) must not be attributed to the last
        // identified turn: it is usage without a turn id.
        let unstamped_later = format!(
            "{turn_a}{}",
            concat!(
                r#"{"timestamp":"2026-08-30T10:03:01Z","type":"turn_context","payload":{"model":"gpt-5.2-codex"}}"#,
                "\n",
                r#"{"timestamp":"2026-08-30T10:03:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":500,"cached_input_tokens":70,"output_tokens":120},"last_token_usage":{"input_tokens":100,"cached_input_tokens":10,"output_tokens":20}}}}"#,
                "\n",
            )
        );
        let file = create_test_file(&unstamped_later);
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(parsed.messages.len(), 2);
        assert_eq!(
            parsed.state.turn_coverage,
            CodexTurnCoverage {
                responses: Default::default(),
                turn_ids: ["turn-a".to_string()].into_iter().collect(),
                without_turn_id: true,
            }
        );

        // A `turn_context` without an id right after its own `task_started`
        // keeps the announced id.
        let announced_only = format!(
            "{turn_a}{}",
            concat!(
                r#"{"timestamp":"2026-08-30T10:03:01Z","type":"event_msg","payload":{"type":"task_started","turn_id":"turn-d","started_at":1756548181}}"#,
                "\n",
                r#"{"timestamp":"2026-08-30T10:03:01Z","type":"turn_context","payload":{"model":"gpt-5.2-codex"}}"#,
                "\n",
                r#"{"timestamp":"2026-08-30T10:03:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":500,"cached_input_tokens":70,"output_tokens":120},"last_token_usage":{"input_tokens":100,"cached_input_tokens":10,"output_tokens":20}}}}"#,
                "\n",
            )
        );
        let file = create_test_file(&announced_only);
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(parsed.messages.len(), 2);
        assert_eq!(
            parsed.state.turn_coverage,
            expected_turns(&["turn-a", "turn-d"])
        );

        // Once the announced turn has produced usage, a later `turn_context`
        // without an id is another turn, not a late confirmation of that
        // one: its usage is recorded without a turn id.
        let announced_then_unstamped = format!(
            "{turn_a}{}",
            concat!(
                r#"{"timestamp":"2026-08-30T10:03:01Z","type":"event_msg","payload":{"type":"task_started","turn_id":"turn-d","started_at":1756548181}}"#,
                "\n",
                r#"{"timestamp":"2026-08-30T10:03:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":500,"cached_input_tokens":70,"output_tokens":120},"last_token_usage":{"input_tokens":100,"cached_input_tokens":10,"output_tokens":20}}}}"#,
                "\n",
                r#"{"timestamp":"2026-08-30T10:04:01Z","type":"turn_context","payload":{"model":"gpt-5.2-codex"}}"#,
                "\n",
                r#"{"timestamp":"2026-08-30T10:04:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":700,"cached_input_tokens":90,"output_tokens":150},"last_token_usage":{"input_tokens":200,"cached_input_tokens":20,"output_tokens":30}}}}"#,
                "\n",
            )
        );
        let file = create_test_file(&announced_then_unstamped);
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert_eq!(parsed.messages.len(), 3);
        assert_eq!(
            parsed.state.turn_coverage,
            CodexTurnCoverage {
                responses: Default::default(),
                turn_ids: ["turn-a", "turn-d"]
                    .map(str::to_string)
                    .into_iter()
                    .collect(),
                without_turn_id: true,
            }
        );

        // A rollout with no usage covers nothing.
        let file = create_test_file(
            r#"{"timestamp":"2026-08-30T10:00:00Z","type":"session_meta","payload":{"id":"thread-1","originator":"openclaw"}}
{"timestamp":"2026-08-30T10:00:01Z","type":"turn_context","payload":{"turn_id":"turn-a","model":"gpt-5.2-codex"}}
"#,
        );
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(parsed.messages.is_empty());
        assert_eq!(parsed.state.turn_coverage, CodexTurnCoverage::default());
    }

    #[cfg(windows)]
    #[test]
    fn anonymous_rollout_scope_uses_windows_path_identity() {
        let scope = |p: &str| rollout_path_scope(Path::new(p));
        assert_eq!(
            scope(r"C:\home/.codex/sessions\a.jsonl"),
            scope(r"C:\home\.codex\sessions\a.jsonl")
        );
        assert_ne!(scope(r"C:\a\session.jsonl"), scope(r"C:\b\session.jsonl"));
        assert_ne!(scope(r"\\?\C:\a/b.jsonl"), scope(r"\\?\C:\a\b.jsonl"));
    }

    #[test]
    fn test_thread_id_from_rollout_path() {
        assert_eq!(
            thread_id_from_rollout_path(Path::new(
                "/x/codex-home/sessions/2026/08/30/rollout-2026-08-30T10-00-00-0192f3a4-5b6c-7d8e-9f01-23456789abcd.jsonl"
            ))
            .as_deref(),
            Some("0192f3a4-5b6c-7d8e-9f01-23456789abcd")
        );
        assert_eq!(
            thread_id_from_rollout_path(Path::new("/x/session.jsonl")),
            None
        );
        assert_eq!(
            thread_id_from_rollout_path(Path::new(
                "/x/rollout-2026-08-30T10-00-00-not-a-uuid.jsonl"
            )),
            None
        );
    }

    #[test]
    fn test_token_count_uses_total_deltas_when_totals_repeat() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tokens.input, 80);
        assert_eq!(messages[0].tokens.output, 25);
        assert_eq!(messages[0].tokens.cache_read, 20);
        assert_eq!(messages[0].tokens.reasoning, 5);
    }

    #[test]
    fn test_token_count_falls_back_to_last_usage_when_totals_reset() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].tokens.input, 80);
        assert_eq!(messages[0].tokens.output, 25);
        assert_eq!(messages[0].tokens.cache_read, 20);
        assert_eq!(messages[0].tokens.reasoning, 5);
        assert_eq!(messages[1].tokens.input, 8);
        assert_eq!(messages[1].tokens.output, 2);
        assert_eq!(messages[1].tokens.cache_read, 2);
        assert_eq!(messages[1].tokens.reasoning, 1);
    }

    #[test]
    fn orphan_keeps_distinct_counter_epochs_without_recounting_partial_siblings() {
        let prefix = concat!(
            r#"{"type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-000000000001","forked_from_id":"parent"}}"#,
            "\n",
            r#"{"type":"session_meta","payload":{"id":"parent"}}"#,
            "\n",
            r#"{"type":"turn_context","payload":{"model":"gpt-5.2","turn_id":"019e5b00-0001-7000-8000-000000000001"}}"#,
            "\n",
        );
        let before_reset = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30},"last_token_usage":{"input_tokens":60,"cached_input_tokens":10,"output_tokens":18}}}}"#;
        let after_reset = concat!(
            r#"{"type":"token_usage_record","payload":{"thread_id":"parent","response_id":"after-reset","usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
            "\n",
        );
        let file = create_test_file(&format!("{prefix}{before_reset}\n{after_reset}"));
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        let (rows, _) = recover_orphan_usage(
            std::iter::once((file.path(), &parsed.state)),
            std::iter::empty(),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows.iter().map(|(m, _)| m.tokens.total()).sum::<i64>(), 91);

        let next_reset = concat!(
            r#"{"type":"token_usage_record","payload":{"thread_id":"parent","response_id":"another-reset","usage":{"input_tokens":1}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1},"last_token_usage":{"input_tokens":1}}}}"#,
            "\n",
        );
        let partial = create_test_file(&format!("{prefix}{after_reset}{next_reset}"));
        let partial_state =
            parse_codex_file_incremental(partial.path(), 0, CodexParseState::default()).state;
        let (rows, _) = recover_orphan_usage(
            [
                (file.path(), &parsed.state),
                (partial.path(), &partial_state),
            ]
            .into_iter(),
            std::iter::empty(),
        );
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.iter().map(|(m, _)| m.tokens.total()).sum::<i64>(), 92);
    }

    #[test]
    fn test_token_count_advances_baseline_after_missing_total_fallback() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let line4 = r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":110,"cached_input_tokens":22,"output_tokens":33,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let empty_total = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        for line3 in [line3, empty_total] {
            let content = format!("{}\n{}\n{}\n{}", line1, line2, line3, line4);
            let file = create_test_file(&content);

            let messages = parse_codex_file(file.path());

            assert_eq!(messages.len(), 2);
            assert_eq!(messages[0].tokens.input, 80);
            assert_eq!(messages[0].tokens.output, 25);
            assert_eq!(messages[0].tokens.cache_read, 20);
            assert_eq!(messages[0].tokens.reasoning, 5);
            assert_eq!(messages[1].tokens.input, 8);
            assert_eq!(messages[1].tokens.output, 2);
            assert_eq!(messages[1].tokens.cache_read, 2);
            assert_eq!(messages[1].tokens.reasoning, 1);
        }
    }

    #[test]
    fn test_token_count_skips_regressed_totals_without_last_usage() {
        // When totals regress and last_usage is absent, the row should be
        // skipped entirely to avoid double-counting the full cumulative total.
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        // Totals regress (lower values) and no last_token_usage — should skip
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":50,"cached_input_tokens":10,"output_tokens":15,"reasoning_output_tokens":2}}}}"#;
        // Normal continuation after reset
        let line4 = r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":80,"cached_input_tokens":15,"output_tokens":25,"reasoning_output_tokens":4}}}}"#;
        let content = format!("{}\n{}\n{}\n{}", line1, line2, line3, line4);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        // Should produce 2 messages: first from line2 (full total),
        // then delta from line4 relative to line3 (baseline reset).
        assert_eq!(messages.len(), 2);
        // First message: full total
        assert_eq!(messages[0].tokens.input, 80);
        assert_eq!(messages[0].tokens.output, 25);
        assert_eq!(messages[0].tokens.cache_read, 20);
        assert_eq!(messages[0].tokens.reasoning, 5);
        // Second message: delta from 50→80
        assert_eq!(messages[1].tokens.input, 25);
        assert_eq!(messages[1].tokens.output, 8);
        assert_eq!(messages[1].tokens.cache_read, 5);
        assert_eq!(messages[1].tokens.reasoning, 2);
    }

    #[test]
    fn test_into_tokens_splits_reasoning_out_of_output() {
        // A real `token_count` snapshot from ~/.codex/sessions. Codex reports
        // `total_tokens == input_tokens + output_tokens`, with
        // `reasoning_output_tokens` counted inside `output_tokens` rather than
        // beside it.
        let totals = CodexTotals {
            input: 16_845_360,
            output: 63_820,
            cached: 16_358_912,
            reasoning: 24_882,
            cache_write: 0,
        };
        let reported_total = totals.input + totals.output; // 16_909_180

        let tokens = totals.into_tokens();

        // Conservation: the additive buckets must land back on Codex's own
        // total. This only holds when reasoning was split out of output; if the
        // split regresses, the sum overshoots by exactly the reasoning count.
        assert_eq!(tokens.total(), reported_total);
        assert_eq!(tokens.reasoning, 24_882);
        assert_eq!(tokens.output, 63_820 - 24_882);
        assert_eq!(tokens.cache_read, 16_358_912);
        assert_eq!(tokens.input, 16_845_360 - 16_358_912);
    }

    #[test]
    fn test_into_tokens_clamps_reasoning_to_output() {
        // A malformed row claiming more reasoning than output must not drive
        // the output bucket negative, and must not inflate the total.
        let totals = CodexTotals {
            input: 100,
            output: 10,
            cached: 0,
            reasoning: 999,
            cache_write: 0,
        };

        let tokens = totals.into_tokens();

        assert_eq!(tokens.output, 0);
        assert_eq!(tokens.reasoning, 10);
        assert_eq!(tokens.total(), 110);
    }

    #[test]
    fn test_into_tokens_clamps_cached_to_input() {
        // When cached > input (malformed data), cached should be clamped to input
        // so that input + cache_read never exceeds the raw input value.
        let totals = CodexTotals {
            input: 50,
            output: 30,
            cached: 100, // More than input — malformed
            reasoning: 5,
            cache_write: 0,
        };
        let tokens = totals.into_tokens();
        assert_eq!(tokens.cache_read, 50); // Clamped to input
        assert_eq!(tokens.input, 0); // input - clamped_cached = 0
                                     // Reasoning is a subset of output, so the output bucket carries only
                                     // the non-reasoning remainder.
        assert_eq!(tokens.output, 25);
        assert_eq!(tokens.reasoning, 5);
        assert_eq!(tokens.total(), 80); // 0 + 25 + 50 + 0 + 5
    }

    #[test]
    fn test_token_count_ignores_negative_fallback_usage_in_baseline() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":-10,"cached_input_tokens":-2,"output_tokens":-3,"reasoning_output_tokens":-1}}}}"#;
        let line4 = r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":110,"cached_input_tokens":22,"output_tokens":33,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}\n{}", line1, line2, line3, line4);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].tokens.input, 80);
        assert_eq!(messages[0].tokens.output, 25);
        assert_eq!(messages[0].tokens.cache_read, 20);
        assert_eq!(messages[0].tokens.reasoning, 5);
        assert_eq!(messages[1].tokens.input, 8);
        assert_eq!(messages[1].tokens.output, 2);
        assert_eq!(messages[1].tokens.cache_read, 2);
        assert_eq!(messages[1].tokens.reasoning, 1);
    }

    #[test]
    fn test_token_count_avoids_double_counting_stale_cumulative_regressions() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":110,"cached_input_tokens":22,"output_tokens":33,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let line4 = r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":109,"cached_input_tokens":21,"output_tokens":32,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":9,"cached_input_tokens":1,"output_tokens":2,"reasoning_output_tokens":0}}}}"#;
        let line5 = r#"{"timestamp":"2026-01-01T00:00:04Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":119,"cached_input_tokens":23,"output_tokens":35,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":0}}}}"#;
        let content = format!("{}\n{}\n{}\n{}\n{}", line1, line2, line3, line4, line5);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0].tokens.input, 80);
        assert_eq!(messages[0].tokens.output, 25);
        assert_eq!(messages[0].tokens.cache_read, 20);
        assert_eq!(messages[0].tokens.reasoning, 5);

        assert_eq!(messages[1].tokens.input, 8);
        assert_eq!(messages[1].tokens.output, 2);
        assert_eq!(messages[1].tokens.cache_read, 2);
        assert_eq!(messages[1].tokens.reasoning, 1);

        // Stale snapshot (line4) is now skipped entirely; messages[2]
        // comes from line5's last_token_usage instead.
        assert_eq!(messages[2].tokens.input, 8);
        assert_eq!(messages[2].tokens.output, 3);
        assert_eq!(messages[2].tokens.cache_read, 2);
        assert_eq!(messages[2].tokens.reasoning, 0);
    }

    #[test]
    fn test_token_count_handles_multiple_stale_regressions_before_recovery() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5},"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"reasoning_output_tokens":5}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":110,"cached_input_tokens":22,"output_tokens":33,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let line4 = r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":109,"cached_input_tokens":21,"output_tokens":32,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":9,"cached_input_tokens":1,"output_tokens":2,"reasoning_output_tokens":0}}}}"#;
        let line5 = r#"{"timestamp":"2026-01-01T00:00:04Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":118,"cached_input_tokens":22,"output_tokens":34,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":9,"cached_input_tokens":1,"output_tokens":2,"reasoning_output_tokens":0}}}}"#;
        let line6 = r#"{"timestamp":"2026-01-01T00:00:05Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":128,"cached_input_tokens":24,"output_tokens":37,"reasoning_output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":0}}}}"#;
        let content = format!(
            "{}\n{}\n{}\n{}\n{}\n{}",
            line1, line2, line3, line4, line5, line6
        );
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        // Stale line4 is skipped; messages come from lines 2, 3, 5, 6.
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0].tokens.input, 80);
        assert_eq!(messages[1].tokens.input, 8);
        assert_eq!(messages[2].tokens.input, 8);
        assert_eq!(messages[2].tokens.output, 2);
        assert_eq!(messages[2].tokens.cache_read, 1);
        assert_eq!(messages[2].tokens.reasoning, 0);
        assert_eq!(messages[3].tokens.input, 8);
        assert_eq!(messages[3].tokens.output, 3);
        assert_eq!(messages[3].tokens.cache_read, 2);
        assert_eq!(messages[3].tokens.reasoning, 0);
    }

    #[test]
    fn test_token_count_treats_large_regressions_as_real_resets() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10000,"cached_input_tokens":1000,"output_tokens":400,"reasoning_output_tokens":50},"last_token_usage":{"input_tokens":10000,"cached_input_tokens":1000,"output_tokens":400,"reasoning_output_tokens":50}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":7600,"cached_input_tokens":800,"output_tokens":280,"reasoning_output_tokens":35},"last_token_usage":{"input_tokens":25,"cached_input_tokens":5,"output_tokens":4,"reasoning_output_tokens":1}}}}"#;
        let line4 = r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":7625,"cached_input_tokens":805,"output_tokens":284,"reasoning_output_tokens":36},"last_token_usage":{"input_tokens":25,"cached_input_tokens":5,"output_tokens":4,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}\n{}", line1, line2, line3, line4);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0].tokens.input, 9000);
        assert_eq!(messages[0].tokens.output, 350);
        assert_eq!(messages[0].tokens.cache_read, 1000);
        assert_eq!(messages[0].tokens.reasoning, 50);

        assert_eq!(messages[1].tokens.input, 20);
        assert_eq!(messages[1].tokens.output, 3);
        assert_eq!(messages[1].tokens.cache_read, 5);
        assert_eq!(messages[1].tokens.reasoning, 1);

        assert_eq!(messages[2].tokens.input, 20);
        assert_eq!(messages[2].tokens.output, 3);
        assert_eq!(messages[2].tokens.cache_read, 5);
        assert_eq!(messages[2].tokens.reasoning, 1);
    }

    #[test]
    fn test_first_event_uses_last_not_total_for_resumed_sessions() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":5000,"cached_input_tokens":500,"output_tokens":800,"reasoning_output_tokens":100},"last_token_usage":{"input_tokens":12,"cached_input_tokens":2,"output_tokens":5,"reasoning_output_tokens":1}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":5012,"cached_input_tokens":502,"output_tokens":805,"reasoning_output_tokens":101},"last_token_usage":{"input_tokens":12,"cached_input_tokens":2,"output_tokens":5,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].tokens.input, 10);
        assert_eq!(messages[0].tokens.output, 4);
        assert_eq!(messages[0].tokens.cache_read, 2);
        assert_eq!(messages[0].tokens.reasoning, 1);
        assert_eq!(messages[1].tokens.input, 10);
        assert_eq!(messages[1].tokens.output, 4);
        assert_eq!(messages[1].tokens.cache_read, 2);
        assert_eq!(messages[1].tokens.reasoning, 1);
    }

    #[test]
    fn test_empty_last_does_not_charge_resumed_totals() {
        let file = create_test_file(concat!(
            r#"{"type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":5000,"output_tokens":800},"last_token_usage":{}}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":5012,"output_tokens":805},"last_token_usage":{"input_tokens":12,"output_tokens":5}}}}"#,
            "\n",
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tokens.input, 12);
        assert_eq!(messages[0].tokens.output, 5);
    }

    #[test]
    fn test_zero_token_snapshot_does_not_inflate_later_deltas() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":500,"cached_input_tokens":50,"output_tokens":80,"reasoning_output_tokens":10},"last_token_usage":{"input_tokens":500,"cached_input_tokens":50,"output_tokens":80,"reasoning_output_tokens":10}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0}}}}"#;
        let line4 = r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":510,"cached_input_tokens":52,"output_tokens":83,"reasoning_output_tokens":11},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}\n{}", line1, line2, line3, line4);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].tokens.input, 450);
        assert_eq!(messages[0].tokens.output, 70);
        assert_eq!(messages[0].tokens.cache_read, 50);
        assert_eq!(messages[0].tokens.reasoning, 10);
        assert_eq!(messages[1].tokens.input, 8);
        assert_eq!(messages[1].tokens.output, 2);
        assert_eq!(messages[1].tokens.cache_read, 2);
        assert_eq!(messages[1].tokens.reasoning, 1);
    }

    #[test]
    fn test_model_info_slug_from_turn_context() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model_info":{"slug":"o3-pro"}}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}", line1, line2);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "o3-pro");
        assert_eq!(messages[0].duration_ms, Some(1000));
    }

    #[test]
    fn test_session_meta_provider_and_agent() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"source":"interactive","model_provider":"azure","agent_nickname":"my-agent"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].provider_id, "azure");
        assert_eq!(messages[0].agent.as_deref(), Some(CODEX_DEFAULT_AGENT));
    }

    #[test]
    fn test_session_meta_object_source_keeps_provider_agent_and_workspace() {
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"id":"fork-session","forked_from_id":"parent-session","source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent-session","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/Users/alice/codex-fork"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].provider_id, "openai");
        assert_eq!(messages[0].agent.as_deref(), Some(CODEX_SUBAGENT_AGENT));
        assert_eq!(
            messages[0].workspace_key.as_deref(),
            Some("/Users/alice/codex-fork")
        );
        assert!(messages[0].dedup_key.is_some());
    }

    fn single_turn_agent(session_meta_lines: &str) -> Option<String> {
        let file = create_test_file(&format!(
            "{session_meta_lines}\n{}\n{}\n",
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        messages[0].agent.clone()
    }

    #[test]
    fn test_guardian_review_thread_gets_guardian_agent() {
        let agent = single_turn_agent(
            r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"id":"guardian-thread","parent_thread_id":"parent-thread","source":{"subagent":{"other":"guardian"}},"thread_source":"guardian_review","model_provider":"openai","cwd":"/repo"}}"#,
        );

        assert_eq!(agent.as_deref(), Some(CODEX_GUARDIAN_AGENT));
    }

    #[test]
    fn test_guardian_thread_tagged_subagent_gets_guardian_agent() {
        // Older Codex builds tagged the same guardian thread
        // `thread_source: "subagent"`; it must not land in the subagent row.
        let agent = single_turn_agent(
            r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"id":"guardian-thread","parent_thread_id":"parent-thread","source":{"subagent":{"other":"guardian"}},"thread_source":"subagent","model_provider":"openai","cwd":"/repo"}}"#,
        );

        assert_eq!(agent.as_deref(), Some(CODEX_GUARDIAN_AGENT));
    }

    #[test]
    fn test_non_spawn_subagent_source_gets_subagent_agent() {
        let agent = single_turn_agent(
            r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"id":"review-thread","source":{"subagent":"review"},"model_provider":"openai","cwd":"/repo"}}"#,
        );

        assert_eq!(agent.as_deref(), Some(CODEX_SUBAGENT_AGENT));
    }

    #[test]
    fn test_later_session_meta_keeps_guardian_agent() {
        let agent = single_turn_agent(concat!(
            r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"id":"guardian-thread","source":{"subagent":{"other":"guardian"}},"thread_source":"guardian_review","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-01T00:00:00.500Z","type":"session_meta","payload":{"id":"parent-thread","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
        ));

        assert_eq!(agent.as_deref(), Some(CODEX_GUARDIAN_AGENT));
    }

    #[test]
    fn test_forked_child_ignores_inherited_records_before_turn_context() {
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:51:57.991Z","type":"session_meta","payload":{"id":"child-session","forked_from_id":"parent-session","source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent-session","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.992Z","type":"session_meta","payload":{"id":"parent-session","source":"interactive","model_provider":"azure","agent_nickname":"parent","cwd":"/repo-parent"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.993Z","type":"event_msg","payload":{"type":"user_message","message":"parent prompt copied into child log"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.994Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":116000,"cached_input_tokens":114000,"output_tokens":1000,"total_tokens":117000},"last_token_usage":{"input_tokens":73000,"cached_input_tokens":72000,"output_tokens":500,"total_tokens":73500}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.947Z","type":"turn_context","payload":{"model":"gpt-5.5","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.948Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":116000,"cached_input_tokens":114000,"output_tokens":1000,"total_tokens":117000},"last_token_usage":{"input_tokens":73000,"cached_input_tokens":72000,"output_tokens":500,"total_tokens":73500}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:59.253Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":117500,"cached_input_tokens":115000,"output_tokens":1200,"reasoning_output_tokens":50,"total_tokens":118700},"last_token_usage":{"input_tokens":1500,"cached_input_tokens":1000,"output_tokens":200,"reasoning_output_tokens":50,"total_tokens":1700}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-5.5");
        assert_eq!(messages[0].provider_id, "openai");
        assert_eq!(messages[0].agent.as_deref(), Some(CODEX_SUBAGENT_AGENT));
        assert_eq!(messages[0].workspace_key.as_deref(), Some("/repo-child"));
        assert_eq!(messages[0].tokens.input, 500);
        assert_eq!(messages[0].tokens.cache_read, 1000);
        assert_eq!(messages[0].tokens.output, 150);
        assert_eq!(messages[0].tokens.reasoning, 50);
    }

    #[test]
    fn test_forked_child_ignores_replayed_parent_rows_after_turn_context() {
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:51:57.991Z","type":"session_meta","payload":{"id":"child-session","forked_from_id":"parent-session","source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent-session","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.994Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.947Z","type":"turn_context","payload":{"model":"gpt-5.5","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.948Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":50,"output_tokens":5,"total_tokens":55},"last_token_usage":{"input_tokens":50,"output_tokens":5,"total_tokens":55}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.949Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":250,"output_tokens":25,"total_tokens":275}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:59.253Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":310,"output_tokens":32,"total_tokens":342},"last_token_usage":{"input_tokens":10,"output_tokens":2,"total_tokens":12}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-5.5");
        assert_eq!(messages[0].tokens.input, 10);
        assert_eq!(messages[0].tokens.output, 2);
    }

    #[test]
    fn test_forked_child_submit_cap_regression_skips_large_inherited_cache_replays() {
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:51:57.991Z","type":"session_meta","payload":{"id":"child-session","forked_from_id":"parent-session","source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent-session","depth":1,"agent_role":"architect"}}},"model_provider":"openai","agent_nickname":"architect","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.994Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1200000000,"cached_input_tokens":1180000000,"output_tokens":1000000,"reasoning_output_tokens":100000,"total_tokens":1201100000},"last_token_usage":{"input_tokens":750000000,"cached_input_tokens":740000000,"output_tokens":500000,"reasoning_output_tokens":50000,"total_tokens":750550000}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.947Z","type":"turn_context","payload":{"model":"gpt-5.5","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.948Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1180000000,"cached_input_tokens":1160000000,"output_tokens":900000,"reasoning_output_tokens":90000,"total_tokens":1180990000},"last_token_usage":{"input_tokens":20000000,"cached_input_tokens":20000000,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":20000000}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.949Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1200000000,"cached_input_tokens":1180000000,"output_tokens":1000000,"reasoning_output_tokens":100000,"total_tokens":1201100000},"last_token_usage":{"input_tokens":20000000,"cached_input_tokens":20000000,"output_tokens":100000,"reasoning_output_tokens":10000,"total_tokens":20110000}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:59.253Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1200001500,"cached_input_tokens":1180001000,"output_tokens":1000200,"reasoning_output_tokens":100050,"total_tokens":1201101750},"last_token_usage":{"input_tokens":1500,"cached_input_tokens":1000,"output_tokens":200,"reasoning_output_tokens":50,"total_tokens":1750}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-5.5");
        assert_eq!(messages[0].tokens.input, 500);
        assert_eq!(messages[0].tokens.cache_read, 1000);
        assert_eq!(messages[0].tokens.output, 150);
        assert_eq!(messages[0].tokens.reasoning, 50);
    }

    #[test]
    fn test_forked_child_detects_thread_spawn_source_without_top_level_fork_id() {
        let prefix = concat!(
            r#"{"timestamp":"2026-05-05T21:51:57.991Z","type":"session_meta","payload":{"id":"child-session","source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent-session","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.994Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.947Z","type":"turn_context","payload":{"model":"gpt-5.5","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.948Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":50,"output_tokens":5,"total_tokens":55},"last_token_usage":{"input_tokens":50,"output_tokens":5,"total_tokens":55}}}}"#,
            "\n",
        );
        let own = r#"{"timestamp":"2026-05-05T21:51:59.253Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":310,"output_tokens":32,"total_tokens":342},"last_token_usage":{"input_tokens":10,"output_tokens":2,"total_tokens":12}}}}"#;
        let file = create_test_file(&format!("{prefix}{own}\n"));
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        let (history, _) = recover_orphan_usage(
            std::iter::once((file.path(), &parsed.state)),
            std::iter::empty(),
        );
        let messages = parsed.messages;

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-5.5");
        assert_eq!(messages[0].tokens.input, 10);
        assert_eq!(messages[0].tokens.output, 2);
        assert_eq!(
            history.iter().map(|(row, _)| row.tokens.input).sum::<i64>() + messages[0].tokens.input,
            310,
        );

        let file = create_test_file(prefix);
        let initial = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        let state = bincode::deserialize(&bincode::serialize(&initial.state).unwrap()).unwrap();
        let mut writable = file.reopen().unwrap();
        writable.seek(SeekFrom::End(0)).unwrap();
        let replay = r#"{"timestamp":"2026-05-05T21:51:58.949Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":250,"output_tokens":25,"total_tokens":275}}}}"#;
        writeln!(writable, "{replay}\n{own}").unwrap();

        let appended = parse_codex_file_incremental(file.path(), initial.consumed_offset, state);
        let full = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        let (after_append, _) = recover_orphan_usage(
            std::iter::once((file.path(), &appended.state)),
            std::iter::empty(),
        );
        let (after_reparse, _) = recover_orphan_usage(
            std::iter::once((file.path(), &full.state)),
            std::iter::empty(),
        );
        assert_eq!(after_append, after_reparse);
        assert_eq!(after_append.len(), 2);
        assert_eq!(
            after_append
                .iter()
                .map(|(m, _)| m.tokens.input)
                .sum::<i64>(),
            300
        );
        assert_eq!(appended.messages, full.messages);
        let (row, _) = after_append
            .iter()
            .find(|(row, _)| row.tokens.input == 250)
            .unwrap();
        assert_eq!(row.model_id, "gpt-5.5");
        assert_eq!(
            row.timestamp,
            parse_codex_entry_timestamp(Some("2026-05-05T21:51:58.949Z")).unwrap(),
        );
    }

    #[test]
    fn orphan_fills_missing_prefix_even_when_summary_and_call_share_the_same_total() {
        let file = create_test_file(concat!(
            r#"{"type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-000000000001","forked_from_id":"parent"}}"#,
            "\n",
            r#"{"type":"session_meta","payload":{"id":"parent"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300},"last_token_usage":{"input_tokens":300}}}}"#,
            "\n",
            r#"{"type":"turn_context","payload":{"model":"group/test"}}"#,
            "\n",
            r#"{"type":"token_usage_record","payload":{"thread_id":"parent","response_id":"only-call","usage":{"input_tokens":250}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:59Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300},"last_token_usage":{"input_tokens":250}}}}"#,
            "\n",
        ));
        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        let (rows, routes) = recover_orphan_usage(
            std::iter::once((file.path(), &parsed.state)),
            std::iter::empty(),
        );
        assert_eq!(rows.len(), 2);
        let mut messages: Vec<_> = rows.into_iter().map(|(m, _)| m).collect();
        assert_eq!(messages.iter().map(|m| m.tokens.input).sum::<i64>(), 300);
        let home = tempfile::tempdir().unwrap();
        let ledger_dir = home.path().join(".config/magpie");
        std::fs::create_dir_all(&ledger_dir).unwrap();
        std::fs::write(
            ledger_dir.join("usage.jsonl"),
            r#"{"agent":"codex","response_id":"only-call","req":"group/test","provider":"openai","served":"gpt-5","status":200}"#,
        )
        .unwrap();
        routes.resolve(&mut messages, home.path().to_str().unwrap(), false, None);
        assert!(messages
            .iter()
            .any(|m| m.model_id == "gpt-5" && m.tokens.input == 250));
        assert!(messages
            .iter()
            .any(|m| m.route.is_none() && m.tokens.input == 50));
    }

    #[test]
    fn test_orphan_route_join_keeps_conflicting_replay_claims() {
        let prefix = concat!(
            r#"{"type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-000000000001","forked_from_id":"019e5b00-0000-7000-8000-000000000001"}}"#,
            "\n",
            r#"{"type":"turn_context","payload":{"turn_id":"019e5b00-0001-7000-8000-000000000001","model":"group/test"}}"#,
            "\n",
        );
        let record = r#"{"type":"token_usage_record","payload":{"thread_id":"019e5b00-0000-7000-8000-000000000001","turn_id":"019e5b00-0001-7000-8000-000000000001","response_id":"accepted","usage":{"input_tokens":30,"output_tokens":3}}}"#;
        let count = r#"{"timestamp":"2026-05-05T21:51:58Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":30,"output_tokens":3},"total_token_usage":{"input_tokens":30,"output_tokens":3}}}}"#;
        let parse_copy = |record: &str| {
            let file = create_test_file(&format!("{prefix}{record}\n{count}\n"));
            let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
            (file, parsed.state)
        };
        let (original, state) = parse_copy(record);
        let home = tempfile::tempdir().unwrap();
        let ledger_dir = home.path().join(".config/magpie");
        std::fs::create_dir_all(&ledger_dir).unwrap();
        std::fs::write(
            ledger_dir.join("usage.jsonl"),
            r#"{"agent":"codex","response_id":"accepted","req":"group/test","provider":"openai","served":"gpt-5","status":200}"#,
        )
        .unwrap();

        for (copy_record, served) in [
            (record.to_string(), "gpt-5"),
            (record.replace("accepted", "competing"), "group/test"),
            (
                record.replace("019e5b00-0001-7000-8000-000000000001", "wrong-turn"),
                "group/test",
            ),
        ] {
            let (copy, copy_state) = parse_copy(&copy_record);
            let (rows, routes) = recover_orphan_usage(
                [(original.path(), &state), (copy.path(), &copy_state)].into_iter(),
                std::iter::empty(),
            );
            assert_eq!(rows.len(), 1);
            let (row, turn) = rows.into_iter().next().unwrap();
            assert_eq!(
                turn.as_deref(),
                Some("019e5b00-0001-7000-8000-000000000001"),
            );
            let mut messages = [row];
            routes.resolve(&mut messages, home.path().to_str().unwrap(), false, None);
            assert_eq!(messages[0].model_id, served);
        }
    }

    #[test]
    fn test_user_forked_child_counts_own_turn_after_parent_replay() {
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-01-02T03:10:00.000Z","type":"session_meta","payload":{"id":"22222222-2222-7222-8222-222222222222","forked_from_id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.001Z","type":"session_meta","payload":{"id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.100Z","type":"turn_context","payload":{"turn_id":"11111111-3333-7333-8333-333333333333","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":100,"total_tokens":1100},"last_token_usage":{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":100,"total_tokens":1100}}}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:30.100Z","type":"turn_context","payload":{"turn_id":"22222222-4444-7444-8444-444444444444","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:30.200Z","type":"session_meta","payload":{"id":"22222222-2222-7222-8222-222222222222","forked_from_id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:31.100Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1250,"cached_input_tokens":450,"output_tokens":120,"total_tokens":1370},"last_token_usage":{"input_tokens":250,"cached_input_tokens":50,"output_tokens":20,"total_tokens":270}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tokens.input, 200);
        assert_eq!(messages[0].tokens.cache_read, 50);
        assert_eq!(messages[0].tokens.output, 20);
    }

    #[test]
    fn test_user_forked_child_same_millisecond_own_turn_counts_without_task_started() {
        // Human (`thread_source:"user"`) fork where the child session_meta and
        // the child's own first turn_context are minted in the SAME millisecond,
        // so both UUID v7 ids share the 48-bit prefix (`22222222-2222`). A user
        // fork never emits a `task_started`, so a same-millisecond gate that
        // requires `task_started` would keep skipping forever and drop the
        // child's own turn (0 messages). The replayed parent turn carries the
        // *parent's* millisecond prefix (`11111111`), so it sorts strictly
        // earlier and is still skipped; only the child's own turn — the one that
        // shares the child's fork millisecond — must end the skip and be counted
        // (200/20 delta from the inherited 1000/100 baseline).
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-01-02T03:10:00.000Z","type":"session_meta","payload":{"id":"22222222-2222-7222-8222-222222222222","forked_from_id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.001Z","type":"session_meta","payload":{"id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.100Z","type":"turn_context","payload":{"turn_id":"11111111-3333-7333-8333-333333333333","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":100,"total_tokens":1100},"last_token_usage":{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":100,"total_tokens":1100}}}}"#,
            "\n",
            // child's own turn: turn_id shares the child session's millisecond
            // prefix (`22222222-2222`) — same-millisecond tie with the fork.
            r#"{"timestamp":"2026-01-02T03:10:30.100Z","type":"turn_context","payload":{"turn_id":"22222222-2222-7444-8444-444444444444","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:30.200Z","type":"session_meta","payload":{"id":"22222222-2222-7222-8222-222222222222","forked_from_id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:31.100Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1250,"cached_input_tokens":450,"output_tokens":120,"total_tokens":1370},"last_token_usage":{"input_tokens":250,"cached_input_tokens":50,"output_tokens":20,"total_tokens":270}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tokens.input, 200);
        assert_eq!(messages[0].tokens.cache_read, 50);
        assert_eq!(messages[0].tokens.output, 20);
    }

    #[test]
    fn test_user_fork_replayed_parent_shares_child_ms_ends_skip_early() {
        // Documents (locks) the accepted residual called out at the Equal branch:
        // a human (`thread_source:"user"`) fork resolves a same-millisecond tie on
        // the millisecond prefix alone, because user forks never emit a
        // `task_started` to harden the gate. Here the *replayed parent* turn is
        // (pathologically) minted within the exact same 1ms as the child's fork
        // session_meta, so it shares the *child's* prefix (`22222222-2222`) rather
        // than the parent's. Because the gate cannot distinguish it from the
        // child's own turn, it ends the skip one turn early and counts that
        // replayed parent row (500/50 delta off the 1000/100 baseline) as the
        // child's first turn. This is a sub-millisecond, human-paced coincidence;
        // the test pins the CURRENT behavior so any future change is intentional.
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-01-02T03:10:00.000Z","type":"session_meta","payload":{"id":"22222222-2222-7222-8222-222222222222","forked_from_id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.001Z","type":"session_meta","payload":{"id":"11111111-1111-7111-8111-111111111111","source":"vscode","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.100Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":100,"total_tokens":1100},"last_token_usage":{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":100,"total_tokens":1100}}}}"#,
            "\n",
            // replayed parent turn whose turn_id coincidentally shares the child's
            // fork millisecond prefix (`22222222-2222`) — equal-prefix tie. With a
            // user fork (no task_started) this ends the skip here, one turn early.
            r#"{"timestamp":"2026-01-02T03:10:00.200Z","type":"turn_context","payload":{"turn_id":"22222222-2222-7333-8333-333333333333","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:00.300Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1500,"cached_input_tokens":450,"output_tokens":150,"total_tokens":1650},"last_token_usage":{"input_tokens":500,"cached_input_tokens":50,"output_tokens":50,"total_tokens":550}}}}"#,
            "\n",
            // the child's actual own turn (also shares the child's prefix).
            r#"{"timestamp":"2026-01-02T03:10:30.100Z","type":"turn_context","payload":{"turn_id":"22222222-2222-7444-8444-444444444444","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T03:10:31.100Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1750,"cached_input_tokens":500,"output_tokens":170,"total_tokens":1920},"last_token_usage":{"input_tokens":250,"cached_input_tokens":50,"output_tokens":20,"total_tokens":270}}}}"#,
            "\n"
        ));

        let messages = parse_codex_file(file.path());

        // CURRENT behavior: the skip ends one turn early at the equal-prefix
        // replayed parent turn, so BOTH that row and the child's own turn are
        // counted (two messages) rather than only the child's own turn. The
        // first message is the replayed parent delta (total 1500-1000=500, of
        // which 50 is cache_read, leaving 450 non-cached input + 50 output); the
        // second is the child's own delta (250-50=200 input + 20 output). A
        // future change that hardened this tie would instead yield a single
        // message with the child's 200/20.
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].tokens.input, 450);
        assert_eq!(messages[0].tokens.cache_read, 50);
        assert_eq!(messages[0].tokens.output, 50);
        assert_eq!(messages[1].tokens.input, 200);
        assert_eq!(messages[1].tokens.cache_read, 50);
        assert_eq!(messages[1].tokens.output, 20);
    }

    #[test]
    fn test_forked_child_skips_nested_parent_replay_until_own_turn() {
        let parent = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:51:57.991Z","type":"session_meta","payload":{"id":"019e5b00-0000-7000-8000-000000000001","source":"vscode","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.000Z","type":"turn_context","payload":{"turn_id":"019e5b00-0001-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.100Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n"
        ));
        let child = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-000000000001","forked_from_id":"019e5b00-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"019e5b00-0000-7000-8000-000000000001","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5b00-0000-7000-8000-000000000001","source":"vscode","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.100Z","type":"turn_context","payload":{"turn_id":"019e5b00-0001-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"019e5c03-6425-7000-8000-000000000001"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.100Z","type":"turn_context","payload":{"turn_id":"019e5c03-6425-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":320,"output_tokens":32,"total_tokens":352},"last_token_usage":{"input_tokens":20,"output_tokens":2,"total_tokens":22}}}}"#,
            "\n"
        ));

        let parent_messages = parse_codex_file(parent.path());
        let child_messages = parse_codex_file(child.path());

        assert_eq!(parent_messages.len(), 1);
        assert_eq!(child_messages.len(), 1);
        assert_ne!(parent_messages[0].dedup_key, child_messages[0].dedup_key);
        assert_eq!(child_messages[0].tokens.input, 20);
        assert_eq!(child_messages[0].tokens.output, 2);
    }

    #[test]
    fn test_forked_child_same_millisecond_turn_starts_own_session() {
        // Regression: the child's own first turn starts in the SAME millisecond
        // as its fork session_meta, so both UUID v7 ids share the 48-bit ms
        // prefix (`019e5c03-1e99`) and differ only in the random tail
        // (`…0001` vs `…00ff`). Comparing the full id makes the gate fall through
        // to the coin-flip tail (here `0001 < 00ff`), so the replay-skip never
        // ends and the child's own turn is dropped. Comparing only the ms prefix
        // keeps the child's own turn.
        let child = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-0000000000ff","forked_from_id":"019e5b00-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"019e5b00-0000-7000-8000-000000000001","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5b00-0000-7000-8000-000000000001","source":"vscode","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.100Z","type":"turn_context","payload":{"turn_id":"019e5b00-0001-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"019e5c03-1e99-7000-8000-000000000001"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.100Z","type":"turn_context","payload":{"turn_id":"019e5c03-1e99-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":320,"output_tokens":32,"total_tokens":352},"last_token_usage":{"input_tokens":20,"output_tokens":2,"total_tokens":22}}}}"#,
            "\n"
        ));

        let child_messages = parse_codex_file(child.path());

        assert_eq!(child_messages.len(), 1);
        assert_eq!(child_messages[0].tokens.input, 20);
        assert_eq!(child_messages[0].tokens.output, 2);
    }

    #[test]
    fn test_forked_child_same_millisecond_replayed_parent_turn_keeps_skipping() {
        // A replayed parent `turn_context` can coincidentally share the child's
        // fork millisecond (here both `019e5c03-1e99`) while NOT being preceded
        // by a `task_started`. A millisecond-prefix-only gate would treat that
        // equal-prefix turn as child-local, end the skip early, and count the
        // inherited replayed row (500/50) as the child's own usage. The child's
        // own turn is the later one announced by `task_started`; only it should
        // end the skip, so only its 20/2 delta is counted.
        let child = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-0000000000ff","forked_from_id":"019e5b00-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"019e5b00-0000-7000-8000-000000000001","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5b00-0000-7000-8000-000000000001","source":"vscode","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            // replayed parent turn that shares the child's fork millisecond, with
            // NO task_started — must NOT end the skip.
            r#"{"timestamp":"2026-05-05T21:52:10.100Z","type":"turn_context","payload":{"turn_id":"019e5c03-1e99-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":500,"output_tokens":50,"total_tokens":550},"last_token_usage":{"input_tokens":500,"output_tokens":50,"total_tokens":550}}}}"#,
            "\n",
            // the child's real own turn, announced by task_started.
            r#"{"timestamp":"2026-05-05T21:52:20.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"019e5c03-1e99-7000-8000-000000000002"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.100Z","type":"turn_context","payload":{"turn_id":"019e5c03-1e99-7000-8000-000000000002","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":520,"output_tokens":52,"total_tokens":572},"last_token_usage":{"input_tokens":20,"output_tokens":2,"total_tokens":22}}}}"#,
            "\n"
        ));

        let child_messages = parse_codex_file(child.path());

        assert_eq!(child_messages.len(), 1);
        assert_eq!(child_messages[0].tokens.input, 20);
        assert_eq!(child_messages[0].tokens.output, 2);
    }

    #[test]
    fn test_nested_child_skips_replayed_legacy_uuid_v4_turn() {
        // Nested Codex child logs can replay an ancestor turn whose legacy UUID
        // v4 id cannot be ordered against the child's UUID v7 session id. Its
        // task_started timestamp still predates the child, so it must not open
        // the gate or count the inherited token snapshot.
        let child = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:52:10.197Z","type":"session_meta","payload":{"id":"019e5c03-1f5d-7000-8000-000000000001","forked_from_id":"019e5c03-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"019e5c03-0000-7000-8000-000000000001","depth":2}}},"thread_source":"subagent","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.197Z","type":"session_meta","payload":{"id":"019e5c03-0000-7000-8000-000000000001","forked_from_id":"019e5b00-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"019e5b00-0000-7000-8000-000000000001","depth":1}}},"thread_source":"subagent","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.197Z","type":"session_meta","payload":{"id":"019e5b00-0000-7000-8000-000000000001","source":"cli","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.197Z","type":"event_msg","payload":{"type":"task_started","turn_id":"81d2f55b-894b-4d67-b75b-436ead477f65","started_at":1778017800}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.197Z","type":"turn_context","payload":{"turn_id":"81d2f55b-894b-4d67-b75b-436ead477f65","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.198Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.610Z","type":"event_msg","payload":{"type":"task_started","turn_id":"019e5c03-2100-7000-8000-000000000001","started_at":1779660169}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.611Z","type":"turn_context","payload":{"turn_id":"019e5c03-2100-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.612Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":320,"output_tokens":32,"total_tokens":352},"last_token_usage":{"input_tokens":20,"output_tokens":2,"total_tokens":22}}}}"#,
            "\n"
        ));

        let parsed = parse_codex_file_incremental(child.path(), 0, CodexParseState::default());

        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(parsed.messages[0].tokens.input, 20);
        assert_eq!(parsed.messages[0].tokens.output, 2);

        let (recovered, _) = recover_orphan_usage(
            std::iter::once((child.path(), &parsed.state)),
            std::iter::empty(),
        );
        assert_eq!(recovered.len(), 1);
        assert_eq!(
            recovered[0].0.session_id,
            "019e5b00-0000-7000-8000-000000000001"
        );
        assert_eq!(
            recovered[0].1.as_deref(),
            Some("81d2f55b-894b-4d67-b75b-436ead477f65"),
        );

        let grandparent = create_test_file(
            r#"{"type":"session_meta","payload":{"id":"019e5b00-0000-7000-8000-000000000001"}}"#,
        );
        let restored =
            parse_codex_file_incremental(grandparent.path(), 0, CodexParseState::default());
        let (recovered, _) = recover_orphan_usage(
            [
                (child.path(), &parsed.state),
                (grandparent.path(), &restored.state),
            ]
            .into_iter(),
            std::iter::empty(),
        );
        assert!(recovered.is_empty());
    }

    #[test]
    fn test_forked_child_legacy_turn_pins_seconds_unit_contract() {
        // Pins the `started_at` unit contract used by
        // `forked_child_task_starts_own_session`: it compares against the
        // child's fork second (`started_at >= child_started_at_ms / 1000`),
        // so a legacy replayed turn timestamped exactly one second before
        // the child's fork second must stay rejected, while one landing on
        // that same second must be admitted. The child's UUID v7 id here
        // (`018bcfe5-6800-...`) encodes ms=1700000000000, i.e.
        // floor(ms/1000) == 1700000000, a round multiple of 1000 so there is
        // no ambiguity from the ms->s truncation.
        let child = create_test_file(concat!(
            r#"{"timestamp":"2023-11-14T22:13:20.000Z","type":"session_meta","payload":{"id":"018bcfe5-6800-7000-8000-000000000001","forked_from_id":"018bcfe5-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"018bcfe5-0000-7000-8000-000000000001","depth":2}}},"thread_source":"subagent","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2023-11-14T22:13:20.000Z","type":"session_meta","payload":{"id":"018bcfe5-0000-7000-8000-000000000001","forked_from_id":"018bcfe4-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"018bcfe4-0000-7000-8000-000000000001","depth":1}}},"thread_source":"subagent","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2023-11-14T22:13:20.000Z","type":"session_meta","payload":{"id":"018bcfe4-0000-7000-8000-000000000001","source":"cli","thread_source":"user","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            // legacy turn one second BEFORE the child's fork second
            // (1700000000) -- must NOT open the gate or count its token
            // snapshot.
            r#"{"timestamp":"2023-11-14T22:13:19.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"71d2f55b-894b-4d67-b75b-436ead477f65","started_at":1699999999}}"#,
            "\n",
            r#"{"timestamp":"2023-11-14T22:13:19.000Z","type":"turn_context","payload":{"turn_id":"71d2f55b-894b-4d67-b75b-436ead477f65","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2023-11-14T22:13:19.100Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n",
            // legacy turn exactly AT the child's fork second -- must be
            // admitted.
            r#"{"timestamp":"2023-11-14T22:13:20.100Z","type":"event_msg","payload":{"type":"task_started","turn_id":"82d2f55b-894b-4d67-b75b-436ead477f66","started_at":1700000000}}"#,
            "\n",
            r#"{"timestamp":"2023-11-14T22:13:20.200Z","type":"turn_context","payload":{"turn_id":"82d2f55b-894b-4d67-b75b-436ead477f66","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2023-11-14T22:13:20.300Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":320,"output_tokens":32,"total_tokens":352},"last_token_usage":{"input_tokens":20,"output_tokens":2,"total_tokens":22}}}}"#,
            "\n"
        ));

        let child_messages = parse_codex_file(child.path());

        assert_eq!(child_messages.len(), 1);
        assert_eq!(child_messages[0].tokens.input, 20);
        assert_eq!(child_messages[0].tokens.output, 2);
    }

    #[test]
    fn test_forked_child_task_started_non_numeric_started_at_does_not_fail_parsing() {
        // A `task_started` event with a non-integer `started_at` (e.g. a
        // string, from a malformed or unexpected log) must not fail
        // deserialization of the whole JSONL line -- it should decode with
        // `started_at: None`, which keeps the replay gate closed (same as a
        // missing timestamp) and still allows the rest of the file,
        // including a valid subsequent `task_started`, to parse normally.
        let child = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5c03-1e99-7000-8000-000000000001","forked_from_id":"019e5b00-0000-7000-8000-000000000001","source":{"subagent":{"thread_spawn":{"parent_thread_id":"019e5b00-0000-7000-8000-000000000001","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.000Z","type":"session_meta","payload":{"id":"019e5b00-0000-7000-8000-000000000001","source":"vscode","model_provider":"openai","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.100Z","type":"turn_context","payload":{"turn_id":"019e5b00-0001-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:10.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330},"last_token_usage":{"input_tokens":300,"output_tokens":30,"total_tokens":330}}}}"#,
            "\n",
            // legacy task_started with a malformed (non-numeric) started_at
            // -- must decode with started_at: None (not fail the whole
            // entry), so the gate stays closed rather than opening on a
            // wrong-typed value.
            r#"{"timestamp":"2026-05-05T21:52:15.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"71d2f55b-894b-4d67-b75b-436ead477f65","started_at":"not-a-number"}}"#,
            "\n",
            // the child's real own turn, announced by a well-formed
            // task_started -- proves the malformed line above didn't corrupt
            // parser state or halt parsing of the rest of the file.
            r#"{"timestamp":"2026-05-05T21:52:20.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"019e5c03-6425-7000-8000-000000000001"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.100Z","type":"turn_context","payload":{"turn_id":"019e5c03-6425-7000-8000-000000000001","model":"gpt-5.5","cwd":"/repo"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:52:20.200Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":320,"output_tokens":32,"total_tokens":352},"last_token_usage":{"input_tokens":20,"output_tokens":2,"total_tokens":22}}}}"#,
            "\n"
        ));

        let parsed = parse_codex_file_incremental(child.path(), 0, CodexParseState::default());

        // The malformed line did not abort file-level parsing.
        assert!(parsed.parse_succeeded);
        // The malformed task_started did not open the gate; only the
        // well-formed one that follows (admitted via the UUID v7 ordering
        // path) did.
        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(parsed.messages[0].tokens.input, 20);
        assert_eq!(parsed.messages[0].tokens.output, 2);
    }

    #[test]
    fn test_forked_child_incremental_state_skips_inherited_prefix() {
        let file = create_test_file(concat!(
            r#"{"timestamp":"2026-05-05T21:51:57.991Z","type":"session_meta","payload":{"id":"child-session","forked_from_id":"parent-session","source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent-session","depth":1}}},"model_provider":"openai","agent_nickname":"worker","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.992Z","type":"session_meta","payload":{"id":"parent-session","source":"interactive","model_provider":"azure","agent_nickname":"parent","cwd":"/repo-parent"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:57.994Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":116000,"cached_input_tokens":114000,"output_tokens":1000,"total_tokens":117000},"last_token_usage":{"input_tokens":73000,"cached_input_tokens":72000,"output_tokens":500,"total_tokens":73500}}}}"#,
            "\n"
        ));
        let prefix_size = file.as_file().metadata().unwrap().len();
        let prefix = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());

        assert!(prefix.parse_succeeded);
        assert!(!prefix.unresolved_model_events);
        assert!(prefix.messages.is_empty());

        let appended = concat!(
            r#"{"timestamp":"2026-05-05T21:51:58.947Z","type":"turn_context","payload":{"model":"gpt-5.5","cwd":"/repo-child"}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:58.948Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":116000,"cached_input_tokens":114000,"output_tokens":1000,"total_tokens":117000},"last_token_usage":{"input_tokens":73000,"cached_input_tokens":72000,"output_tokens":500,"total_tokens":73500}}}}"#,
            "\n",
            r#"{"timestamp":"2026-05-05T21:51:59.253Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":117500,"cached_input_tokens":115000,"output_tokens":1200,"reasoning_output_tokens":50,"total_tokens":118700},"last_token_usage":{"input_tokens":1500,"cached_input_tokens":1000,"output_tokens":200,"reasoning_output_tokens":50,"total_tokens":1700}}}}"#,
            "\n"
        );
        let mut reopened = file.reopen().unwrap();
        reopened.seek(SeekFrom::End(0)).unwrap();
        reopened.write_all(appended.as_bytes()).unwrap();
        reopened.flush().unwrap();

        let incremental =
            parse_codex_file_incremental(file.path(), prefix_size, prefix.state.clone());
        let full = parse_codex_file(file.path());

        assert_eq!(incremental.messages, full);
        assert_eq!(incremental.messages.len(), 1);
        assert_eq!(incremental.messages[0].tokens.input, 500);
        assert_eq!(incremental.messages[0].tokens.cache_read, 1000);
        assert_eq!(incremental.messages[0].tokens.output, 150);
        assert_eq!(incremental.messages[0].tokens.reasoning, 50);
    }

    #[test]
    fn test_session_meta_cwd_sets_workspace_metadata() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"source":"interactive","cwd":"/Users/alice/demo-repo"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0].workspace_key.as_deref(),
            Some("/Users/alice/demo-repo")
        );
        assert_eq!(messages[0].workspace_label.as_deref(), Some("demo-repo"));
    }

    #[test]
    fn test_inaccessible_cwd_still_parses_token_usage() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"source":"interactive","cwd":"/path/that/does/not/exist/demo-repo"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tokens.input, 8);
        assert_eq!(messages[0].tokens.output, 2);
        assert_eq!(messages[0].tokens.cache_read, 2);
        assert_eq!(
            messages[0].workspace_key.as_deref(),
            Some("/path/that/does/not/exist/demo-repo")
        );
        assert_eq!(messages[0].workspace_label.as_deref(), Some("demo-repo"));
    }

    #[test]
    fn test_session_meta_empty_cwd_clears_workspace_metadata() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"source":"interactive","cwd":"   "}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].workspace_key, None);
        assert_eq!(messages[0].workspace_label, None);
        assert_eq!(messages[0].tokens.input, 8);
    }

    #[test]
    fn test_session_meta_malformed_cwd_clears_workspace_metadata() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"source":"interactive","cwd":"file:///Users/alice/demo-repo"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].workspace_key, None);
        assert_eq!(messages[0].workspace_label, None);
        assert_eq!(messages[0].tokens.input, 8);
    }

    #[test]
    fn test_session_meta_path_like_noncanonical_cwd_normalizes_consistently() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"source":"interactive","cwd":"//server//share///demo-repo/"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3,"reasoning_output_tokens":1}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0].workspace_key.as_deref(),
            Some("//server/share/demo-repo")
        );
        assert_eq!(messages[0].workspace_label.as_deref(), Some("demo-repo"));
        assert_eq!(messages[0].tokens.input, 8);
    }

    #[test]
    fn test_cached_tokens_takes_max_of_both_fields() {
        let usage = CodexTokenUsage {
            input_tokens: Some(100),
            output_tokens: Some(30),
            cached_input_tokens: Some(10),
            cache_read_input_tokens: Some(20),
            cache_write_input_tokens: None,
            cache_creation_input_tokens: None,
            reasoning_output_tokens: Some(5),
            total_tokens: None,
        };
        let totals = CodexTotals::from_usage(&usage);
        assert_eq!(totals.cached, 20);
    }

    #[test]
    fn test_codex_rollout_and_headless_input_include_cache_writes() {
        let rollout = create_test_file("");
        let record = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":40,"cache_write_input_tokens":10,"output_tokens":12,"total_tokens":112}}}}"#;
        std::fs::write(rollout.path(), [&b"\xff\n"[..], record.as_bytes()].concat()).unwrap();
        let headless = create_test_file(
            r#"{"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":40,"cache_write_input_tokens":10,"output_tokens":12}}"#,
        );

        for file in [rollout, headless] {
            let messages = parse_codex_file(file.path());
            assert_eq!(messages.len(), 1);
            let tokens = &messages[0].tokens;
            assert_eq!(tokens.input, 50);
            assert_eq!(tokens.cache_read, 40);
            assert_eq!(tokens.cache_write, 10);
            assert_eq!(tokens.output, 12);
            assert_eq!(tokens.total(), 112);
        }

        let write_only = create_test_file(
            r#"{"type":"turn.completed","usage":{"input_tokens":10,"cache_write_input_tokens":10}}"#,
        );
        let messages = parse_codex_file(write_only.path());
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tokens.input, 0);
        assert_eq!(messages[0].tokens.cache_write, 10);
    }

    #[test]
    fn test_compaction_total_drop_uses_last_as_increment() {
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":150000,"cached_input_tokens":10000,"output_tokens":20000,"reasoning_output_tokens":5000},"last_token_usage":{"input_tokens":150000,"cached_input_tokens":10000,"output_tokens":20000,"reasoning_output_tokens":5000}}}}"#;
        let line3 = r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":200000,"cached_input_tokens":15000,"output_tokens":25000,"reasoning_output_tokens":6000},"last_token_usage":{"input_tokens":50,"cached_input_tokens":5,"output_tokens":10,"reasoning_output_tokens":2}}}}"#;
        let content = format!("{}\n{}\n{}", line1, line2, line3);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].tokens.input, 45);
        assert_eq!(messages[1].tokens.output, 8);
        assert_eq!(messages[1].tokens.cache_read, 5);
        assert_eq!(messages[1].tokens.reasoning, 2);
    }

    // What `codex exec --json` really prints (codex-cli 0.154.0): no
    // timestamps anywhere, and the thread id on its own first line.
    const EXEC_CAPTURE: &str = concat!(
        r#"{"type":"thread.started","thread_id":"01a0b007-2e53-70a0-8b1f-04212dd8dd11"}"#,
        "\n",
        r#"{"type":"turn.started"}"#,
        "\n",
        r#"{"type":"turn.completed","usage":{"input_tokens":20826,"cached_input_tokens":12928,"cache_write_input_tokens":0,"output_tokens":5,"reasoning_output_tokens":0}}"#,
        "\n",
    );

    #[test]
    fn test_exec_capture_is_keyed_and_dated_by_its_thread() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("codex-a.jsonl");
        std::fs::write(&path, EXEC_CAPTURE).unwrap();

        let parsed = parse_codex_file_incremental(&path, 0, CodexParseState::default());
        assert_eq!(parsed.messages.len(), 1);
        let message = &parsed.messages[0];
        assert_eq!(message.session_id, "01a0b007-2e53-70a0-8b1f-04212dd8dd11");
        assert_eq!(
            message.dedup_key.as_deref(),
            Some("codex:headless-capture:01a0b007-2e53-70a0-8b1f-04212dd8dd11:1")
        );
        // 2026-09-17T15:40:55.763Z, the thread's UUIDv7 creation time --
        // not the capture file's mtime, and not re-stamped later.
        assert_eq!(message.timestamp, 1_789_659_655_763);
        assert!(parsed.fallback_timestamp_indices.is_empty());
        assert_eq!(message.tokens.total(), 20_831);
    }

    #[test]
    fn test_exec_capture_copies_share_identity_whatever_their_mtime() {
        let dir = tempfile::TempDir::new().unwrap();
        let first = dir.path().join("codex-a.jsonl");
        let copy = dir.path().join("codex-b.jsonl");
        std::fs::write(&first, EXEC_CAPTURE).unwrap();
        std::fs::write(&copy, EXEC_CAPTURE).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&copy)
            .unwrap()
            .set_modified(old)
            .unwrap();

        let a = parse_codex_file(&first);
        let b = parse_codex_file(&copy);
        assert_eq!(a[0].dedup_key, b[0].dedup_key);
        assert_eq!(a[0].timestamp, b[0].timestamp);
        assert_eq!(a[0].date, b[0].date);
    }

    #[test]
    fn test_uuid_v7_timestamp_only_reads_v7_ids() {
        assert_eq!(
            uuid_v7_timestamp_ms("01a0b007-2e53-70a0-8b1f-04212dd8dd11"),
            Some(1_789_659_655_763)
        );
        assert_eq!(
            uuid_v7_timestamp_ms("01a0b007-2e53-40a0-8b1f-04212dd8dd11"),
            None
        );
        assert_eq!(uuid_v7_timestamp_ms("not-a-uuid"), None);
    }

    #[test]
    fn test_capture_without_thread_keeps_file_scoped_identity() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("legacy.jsonl");
        std::fs::write(
            &path,
            r#"{"type":"turn.completed","model":"gpt-4o-mini","usage":{"input_tokens":120,"cached_input_tokens":20,"output_tokens":30}}"#,
        )
        .unwrap();
        let parsed = parse_codex_file_incremental(&path, 0, CodexParseState::default());
        assert_eq!(parsed.messages[0].session_id, "legacy");
        assert_eq!(parsed.fallback_timestamp_indices, vec![0]);
    }

    #[test]
    fn test_headless_fallback_uses_session_provider_and_agent() {
        // session_meta sets provider to "azure" and the default agent bucket,
        // then a line falls through to headless parsing (no structured entry_type)
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"model_provider":"azure","agent_nickname":"my-bot"}}"#;
        let line2 = r#"{"type":"turn.completed","model":"gpt-4o","usage":{"input_tokens":100,"output_tokens":50}}"#;
        let content = format!("{}\n{}", line1, line2);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].provider_id, "azure");
        assert_eq!(messages[0].agent.as_deref(), Some(CODEX_DEFAULT_AGENT));
    }

    #[test]
    fn test_headless_fallback_defaults_to_openai_without_session_meta() {
        // No session_meta — headless fallback should default to "openai"
        let content = r#"{"type":"turn.completed","model":"gpt-4o-mini","usage":{"input_tokens":120,"cached_input_tokens":20,"output_tokens":30}}"#;
        let file = create_test_file(content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].provider_id, "openai");
        assert!(messages[0].agent.is_none());
    }

    #[test]
    fn test_extract_model_skips_empty_slug_falls_through_to_model() {
        // model_info.slug is empty string, but payload.model has a valid value.
        // extract_model should skip the empty slug and return payload.model.
        let line1 = r#"{"timestamp":"2026-01-01T00:00:00Z","type":"turn_context","payload":{"model_info":{"slug":""},"model":"gpt-4o"}}"#;
        let line2 = r#"{"timestamp":"2026-01-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":5}}}}"#;
        let content = format!("{}\n{}", line1, line2);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].model_id, "gpt-4o");
    }

    #[test]
    fn test_pending_model_messages_do_not_bind_across_unrelated_turns() {
        let file = create_test_file(concat!(
            r#"{"type":"session_meta","payload":{"source":"interactive","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:02Z","type":"assistant_message"}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:04Z","type":"turn_context","payload":{"model":"gpt-5.5"}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:05Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":15,"cached_input_tokens":3,"output_tokens":5},"last_token_usage":{"input_tokens":5,"cached_input_tokens":1,"output_tokens":2}}}}"#,
            "\n"
        ));

        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());

        assert!(parsed.parse_succeeded);
        assert!(parsed.unresolved_model_events);
        assert_eq!(parsed.messages.len(), 2);
        assert_eq!(parsed.messages[0].model_id, "unknown");
        assert_eq!(parsed.messages[1].model_id, "gpt-5.5");
    }

    #[test]
    fn test_token_count_ignores_empty_info_model_until_later_valid_model() {
        let file = create_test_file(concat!(
            r#"{"type":"session_meta","payload":{"source":"interactive","model_provider":"openai"}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"model":"","model_name":"","total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
            "\n",
            r#"{"timestamp":"2026-04-27T10:00:04Z","type":"turn_context","payload":{"model":"gpt-5.5"}}"#,
            "\n"
        ));

        let parsed = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());

        assert!(parsed.parse_succeeded);
        assert!(!parsed.unresolved_model_events);
        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(parsed.messages[0].model_id, "gpt-5.5");
    }

    #[test]
    fn test_user_message_marks_next_token_count_as_turn_start() {
        let content = [
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"user_message","message":"continue please"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
            r#"{"timestamp":"2026-01-01T00:00:04Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":20,"cached_input_tokens":4,"output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
        ]
        .join("\n");
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 2);
        assert!(
            messages[0].is_turn_start,
            "first reply after a human user_message is a turn start"
        );
        assert!(
            !messages[1].is_turn_start,
            "a later reply with no new user_message is not a turn start"
        );
    }

    #[test]
    fn test_xml_user_message_does_not_mark_turn_start() {
        let content = [
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"user_message","message":"\n<environment_context>\n  <cwd>/tmp</cwd>\n</environment_context>"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
        ]
        .join("\n");
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert!(
            !messages[0].is_turn_start,
            "a system-injected <...> message is not a human turn"
        );
    }

    #[test]
    fn test_exec_user_message_still_marks_turn_start() {
        // A `codex exec` one-shot is headless but still carries a real human
        // prompt, so it counts as exactly one turn (verified against a real
        // `codex exec` session: 1 user_message -> turn_count 1).
        let content = [
            r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"source":"exec"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"user_message","message":"hello"}}"#,
            // A real `codex exec` interleaves an agent_message between the user
            // prompt and the token_count; the deferred turn flag must survive it.
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"agent_message","message":"hi"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#,
        ]
        .join("\n");
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert!(
            messages[0].is_turn_start,
            "an exec one-shot with a human prompt counts as one turn"
        );
        assert_eq!(messages[0].agent.as_deref(), Some(CODEX_HEADLESS_AGENT));
    }

    #[test]
    fn codex_startup_checkpoint_survives_incremental_parse() {
        let content = concat!(
            r#"{"type":"session_meta","payload":{"id":"own-thread"}}"#,
            "\n",
            r#"{"type":"turn_context","payload":{"model":"gpt-5.5"}}"#,
            "\n"
        );
        let file = create_test_file(content);
        let initial = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(initial.messages.is_empty());

        let appended = concat!(
            r#"{"type":"event_msg","payload":{"type":"thread_settings_applied","thread_id":"own-thread","thread_settings":{"model":"gpt-5.5","service_tier":"priority"}}}"#,
            "\n",
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":11,"output_tokens":5}}}}"#,
            "\n"
        );
        let mut reopened = file.reopen().unwrap();
        reopened.seek(SeekFrom::End(0)).unwrap();
        reopened.write_all(appended.as_bytes()).unwrap();
        let state = bincode::deserialize(&bincode::serialize(&initial.state).unwrap()).unwrap();

        let incremental = parse_codex_file_incremental(file.path(), initial.consumed_offset, state);

        assert_eq!(incremental.messages.len(), 1);
        assert_eq!(
            incremental.messages[0].inference_speed,
            InferenceSpeed::codex(Some("priority"))
        );
    }

    #[test]
    fn test_incremental_parse_preserves_pending_turn_start() {
        let content = [
            r#"{"timestamp":"2026-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#,
            r#"{"timestamp":"2026-01-01T00:00:02Z","type":"event_msg","payload":{"type":"user_message","message":"hello"}}"#,
            "",
        ]
        .join("\n");
        let file = create_test_file(&content);
        let initial_size = file.as_file().metadata().unwrap().len();

        let initial = parse_codex_file_incremental(file.path(), 0, CodexParseState::default());
        assert!(
            initial.messages.is_empty(),
            "no token_count yet, so no message"
        );
        assert!(
            initial.state.pending_turn_start,
            "a pending turn survives a chunk that ends before the token_count"
        );

        let appended = format!(
            "{}\n",
            r#"{"timestamp":"2026-01-01T00:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#
        );
        let mut reopened = file.reopen().unwrap();
        reopened.seek(SeekFrom::End(0)).unwrap();
        reopened.write_all(appended.as_bytes()).unwrap();
        reopened.flush().unwrap();

        let incremental =
            parse_codex_file_incremental(file.path(), initial_size, initial.state.clone());

        assert_eq!(incremental.messages.len(), 1);
        assert!(
            incremental.messages[0].is_turn_start,
            "the deferred turn applies to the message parsed in the next chunk"
        );
        assert!(
            !incremental.state.pending_turn_start,
            "the pending flag is consumed once applied"
        );
    }

    #[test]
    fn test_token_count_timestamp_is_start_anchored() {
        let line1 = r#"{"timestamp":"1970-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"1970-01-01T00:00:01.005Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#;
        let content = format!("{}\n{}", line1, line2);
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0].timestamp, 1_000,
            "timestamp must be the turn_context start (1000ms epoch)"
        );
        assert_eq!(
            messages[0].duration_ms,
            Some(5),
            "duration_ms must span from turn start to token_count event (5ms)"
        );
    }

    #[test]
    fn test_user_message_without_turn_context_anchors_at_user_message() {
        // Regression: a resumed/compacted session can emit a human
        // `user_message` followed directly by a `token_count` with no
        // intervening `turn_context` (which normally resets the start-anchor
        // cursor every turn). Before this fix, the token_count would anchor
        // at the previous turn's last accepted token timestamp instead of
        // this user message, bridging backward across the idle gap between
        // turns.
        let line1 = r#"{"timestamp":"1970-01-01T00:00:01Z","type":"turn_context","payload":{"model":"gpt-5.2"}}"#;
        let line2 = r#"{"timestamp":"1970-01-01T00:00:01.100Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#;
        // A long idle gap follows: the session resumes with a human
        // user_message but no fresh turn_context before the next token_count.
        let line3 = r#"{"timestamp":"1970-01-01T01:00:00Z","type":"event_msg","payload":{"type":"user_message","message":"still there?"}}"#;
        let line4 = r#"{"timestamp":"1970-01-01T01:00:00.500Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":20,"cached_input_tokens":4,"output_tokens":6},"last_token_usage":{"input_tokens":10,"cached_input_tokens":2,"output_tokens":3}}}}"#;
        let content = [line1, line2, line3, line4].join("\n");
        let file = create_test_file(&content);

        let messages = parse_codex_file(file.path());

        assert_eq!(messages.len(), 2);
        assert_eq!(
            messages[1].timestamp,
            parse_codex_entry_timestamp(Some("1970-01-01T01:00:00Z")).unwrap(),
            "the second token_count must anchor at the user_message, not the \
             previous turn's last accepted token timestamp"
        );
        assert_eq!(
            messages[1].duration_ms,
            Some(500),
            "duration_ms must span from the user_message to its token_count \
             (500ms), not bridge backward across the idle gap"
        );
        assert!(
            messages[1].is_turn_start,
            "the deferred turn-start marker must still apply"
        );
    }

    const COMPRESSED_FIXTURE: &str = concat!(
        r#"{"timestamp":"2026-10-01T00:00:00Z","type":"turn_context","payload":{"model":"gpt-5"}}"#,
        "\n",
        r#"{"timestamp":"2026-10-01T00:00:01Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":140,"cached_input_tokens":30,"output_tokens":20,"reasoning_output_tokens":10,"total_tokens":160},"last_token_usage":{"input_tokens":140,"cached_input_tokens":30,"output_tokens":20,"reasoning_output_tokens":10,"total_tokens":160}}}}"#,
        "\n"
    );

    #[test]
    fn test_thread_id_from_rollout_path_handles_plain_and_compressed() {
        let plain =
            Path::new("/x/rollout-2026-08-30T10-00-00-550e8400-e29b-41d4-a716-446655440000.jsonl");
        let compressed = Path::new(
            "/x/rollout-2026-08-30T10-00-00-550e8400-e29b-41d4-a716-446655440000.jsonl.zst",
        );
        let expected = Some("550e8400-e29b-41d4-a716-446655440000".to_string());
        assert_eq!(thread_id_from_rollout_path(plain), expected);
        assert_eq!(thread_id_from_rollout_path(compressed), expected);
    }

    #[test]
    fn test_compressed_rollout_matches_plain_rollout() {
        // missuo/tokens#109: a `.jsonl.zst` rollout yields exactly what its
        // plain form does, including the name-derived session id and dedup
        // keys, so a session present in both forms collapses downstream.
        let dir = tempfile::TempDir::new().unwrap();
        let plain_path = dir.path().join("fixture.jsonl");
        std::fs::write(&plain_path, COMPRESSED_FIXTURE).unwrap();
        let expected = parse_codex_file(&plain_path);
        assert_eq!(expected.len(), 1);
        assert_eq!(expected[0].session_id, "fixture");
        assert_eq!(expected[0].tokens.input, 110);
        assert_eq!(expected[0].tokens.cache_read, 30);
        assert_eq!(expected[0].tokens.output, 10);
        assert_eq!(expected[0].tokens.reasoning, 10);
        assert!(expected[0].dedup_key.is_some());

        let zst_path = dir.path().join("fixture.jsonl.zst");
        std::fs::write(
            &zst_path,
            zstd::encode_all(COMPRESSED_FIXTURE.as_bytes(), 3).unwrap(),
        )
        .unwrap();
        // Same mtime so the fallback timestamp cannot differ either.
        let mtime = std::fs::metadata(&plain_path).unwrap().modified().unwrap();
        std::fs::File::options()
            .write(true)
            .open(&zst_path)
            .unwrap()
            .set_modified(mtime)
            .unwrap();

        assert_eq!(parse_codex_file(&zst_path), expected);
        let full = parse_codex_file_incremental(&zst_path, 0, CodexParseState::default());
        assert!(full.parse_succeeded);
        assert_eq!(full.messages, expected);
        assert_eq!(full.consumed_offset, COMPRESSED_FIXTURE.len() as u64);

        // An archive cannot be resumed at a byte offset.
        let resumed = parse_codex_file_incremental(&zst_path, 10, CodexParseState::default());
        assert!(!resumed.parse_succeeded);
        assert!(resumed.messages.is_empty());
    }

    #[test]
    fn test_corrupt_or_truncated_compressed_rollout_emits_no_usage() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("rollout.jsonl.zst");
        let mut bytes = zstd::encode_all(COMPRESSED_FIXTURE.as_bytes(), 3).unwrap();
        bytes.truncate(bytes.len() - 4);
        std::fs::write(&path, &bytes).unwrap();
        let truncated = parse_codex_file_incremental(&path, 0, CodexParseState::default());
        assert!(!truncated.parse_succeeded);
        assert!(truncated.messages.is_empty());

        std::fs::write(&path, b"not a zstd stream").unwrap();
        let garbage = parse_codex_file_incremental(&path, 0, CodexParseState::default());
        assert!(!garbage.parse_succeeded);
        assert!(garbage.messages.is_empty());
    }
}

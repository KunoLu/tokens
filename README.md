<div align="center">
  <img src="web/public/brand/tokens-mark-rounded.png" width="76" alt="" />
  <h1>Tokens</h1>
  <p><strong>The leaderboard for AI coding usage — self-hosted.</strong></p>
  <p>
    <a href="./README_zh.md">中文文档</a><br />
    <a href="./CHANGELOG.md">Changelog</a> ·
    <a href="./docs/deploy/self-host-production.en.md">Deploy</a> ·
    <a href="./docs/deploy/tokens-cli-usage.en.md">CLI</a><br />
    <a href="./CHANGELOG.zh.md">更新日志</a> ·
    <a href="./docs/deploy/self-host-production.md">部署</a> ·
    <a href="./docs/deploy/tokens-cli-usage.md">手册</a>
  </p>
</div>

---

You burn tokens all day. Tokens turns that into a public standing — how much
you ran through today, how it splits across clients and models, and where you
rank against your team and everyone else doing the same thing.

This is a self-hosted fork: you run the web app and the Postgres yourself, on
your own server, under your own domain. There is no hosted instance to sign up
for — deployment is a first-class, documented path, not an afterthought.

## What it is

A leaderboard and teamboard for AI coding usage. The CLI scans the AI clients
already on your machine, totals usage locally, and submits only the totals. The
web app ranks developers globally and within Teams/Groups, with per-person
profiles, contribution graphs, and embeddable cards.

## This fork vs upstream

Fork chain: [junhoyeo/tokscale](https://github.com/junhoyeo/tokscale) →
[missuo/tokens](https://github.com/missuo/tokens) → this repository. The CLI
command set follows upstream, and parser fixes are cherry-picked onto this
fork's `1.x` line. The site has diverged:

| | Upstream (missuo/tokens) | This fork |
|---|---|---|
| Auth | GitHub OAuth | Email + password (PBKDF2); no GitHub sign-in |
| Organization | Single global leaderboard | Team / Group levels; Teamboard with team-single + group-multi filters |
| UI copy | English, 简体中文, and 日本語 | English, 简体中文, and 日本語 |
| Brand | Upstream blue | Brand purple `#7C3AED` |
| Deployment | Cloudflare Workers + Neon Postgres via Hyperdrive | Self-hosted Node (`next start`) + your own Postgres, with production Docker assets |
| Anti-cheat | Cross-device dedup, monotonicity checks, public Hall of Shame | Same guards; the public shame page is removed, bans still apply |
| Privacy | Public profiles and leaderboards | Optional private mode: hidden from public rankings; visitors see a missing user. `tokens login --private` prints a one-time read token |

**Upstream sync policy** lives in
[docs/upstream_policy.md](./docs/upstream_policy.md): data capabilities and
correctness fixes come in; UI implementations do not.

## Privacy

The CLI reads the session files your AI clients already write to disk, totals
them locally, and uploads **only the totals** — token counts, model names,
client names, timestamps. Prompts, completions, file contents and paths never
leave your machine. `tokens submit --dry-run` prints exactly what would be
uploaded. The whole pipeline is readable in `cli/tokens-core/src/sessions/`
(per-client parsers) and `cli/tokens-cli/src/commands/` (the submit path).

Because you self-host, the data sits in your own Postgres as well.

## Install the CLI and point it at your site

**macOS**

```sh
brew install owo-network/brew/tokens
```

**Linux**

```sh
curl -fsSL https://<your-domain>/install.sh | sh
```

**Windows**

```sh
npm i -g tokens-cli
```

Do not use `bunx tokens-cli@latest` to log in or submit. It skips the site pin
and talks to the upstream default. Use the pre-install script below, or set
`TOKENS_API_URL` on every command.

Then, on any platform:

```sh
tokens logout                                     # clears any credentials from another site
TOKENS_API_URL=https://<your-domain> tokens login  # browser opens <your-domain>/device
TOKENS_API_URL=https://<your-domain> tokens submit
TOKENS_API_URL=https://<your-domain> tokens login --private   # optional: hide this account
```

`TOKENS_API_URL` must be set on every command (or exported once per shell) —
the CLI defaults to the upstream site and credentials do not record which site
they belong to. The repo root also carries `pre-install-tokens.sh` /
`pre-install-tokens.ps1`, one-step onboarding scripts that install the CLI,
clear old credentials, and pin it to your site — runnable straight from the
repo's public GitHub (pinned to a reviewed tag or commit, never a moving branch):

```sh
curl -fsSL https://raw.githubusercontent.com/KunoLu/tokens/v1.1.4/pre-install-tokens.sh | bash -s -- https://<your-domain>
```

After onboarding, `enable-tokens-service.sh` (Linux) and
`register-tokens-submit-task.ps1` (Windows) set up resident auto-submission —
your deployed site serves them; the docs page shows the exact commands.

For the CLI’s built-in autosubmit, run `tokens status` for a summary or
`tokens autosubmit status` for details. An enabled job is marked `overdue` when
its last successful run was more than two configured intervals ago. On Windows,
the built-in scheduled task uses `tokensw.exe` without opening a console window.
The CLI raises a below-normal autosubmit process to normal priority at run time.
This is separate from the self-hosted PowerShell task script above.

### Upgrade the CLI

**macOS**

```sh
brew upgrade owo-network/brew/tokens
```

Do not start or restart a resident background service after upgrading — it
bypasses `TOKENS_API_URL` in your shell alias and submits usage upstream.

**Linux**

```sh
curl -fsSL https://<your-domain>/install.sh | TOKENS_NO_SERVICE=1 sh
```

Your existing systemd drop-in pointing to your site is preserved. If you
previously enabled the resident service with `enable-tokens-service.sh`, run
`systemctl --user restart tokens` after upgrading.

**Windows**

```powershell
npm i -g tokens-cli@latest
```

Your existing PowerShell `$PROFILE` function continues to apply automatically —
no need to rerun `pre-install-tokens.ps1`.

**Refresh historical counts:** After upgrading, run `tokens submit` to
automatically supersede corrected Antigravity, OpenCode, and Codex history. If a previous submission counted a Cindy copy of a Codex rollout twice, see
the scoped replacement instructions below. The same command can correct
WorkBuddy duplicate sessions or OpenCode full-day zeroing. If Grok counts drop
after deduplication, check that the original device’s logs cover the affected
dates before using `tokens submit -c grok --replace` with `--since` and `--until`.

See [docs/deploy/tokens-cli-usage.en.md](./docs/deploy/tokens-cli-usage.en.md).

## Self-host the site

Production is a Node server plus a Postgres database, both yours:

- **Deploy checklist** — [docs/deploy/self-host-production.en.md](./docs/deploy/self-host-production.en.md)
  (blockers, env vars, acceptance)
- **Production Docker assets** — [docs/deploy/docker/prod/](./docs/deploy/docker/prod/)
  (multi-stage Dockerfile, compose, runbook; `docker compose up -d --build`
  deploys and redeploys)
- **Local dev stack** — [docs/deploy/docker/dev/](./docs/deploy/docker/dev/)
  (OrbStack/Docker Compose reference copy)

## Supported clients

The site catalog accepts 69 client types. This fork's CLI scans 66 of them,
including Zhanlu (湛卢), Ada, Raven, Raycast Agents, and Alma. The site also accepts `artex`,
`factory-cloud`, and `new-api` submissions without scanning them locally.

The docs page lists Orca, Paseo, and Cindy as discovery platforms. Their sessions
count toward the underlying clients. The CLI also discovers sessions from
[Lody](https://github.com/LodyAI/Lody) isolated profiles and its Magpie gateway
under `~/.lody`, `~/.lody-oss`, and `LODY_DATA_DIR`, attributing them to the
underlying clients. Parser and pricing fixes are taken from upstream; this fork
does not republish them as `27.x`.

<details>
<summary>Where each one stores its data</summary>

| Client | Data location |
|---|---|
| [Claude Code](https://docs.anthropic.com/en/docs/claude-code) | `~/.claude/projects/`, `~/.claude/transcripts/` |
| [Codex CLI](https://github.com/openai/codex) | `~/.codex/sessions/` |
| [OpenCode](https://github.com/sst/opencode) | `~/.local/share/opencode/opencode.db` (1.2+) or `~/.local/share/opencode/storage/message/` |
| [Cursor](https://cursor.com/) | API export cached at `~/.config/tokens/cursor-cache/usage*.csv` |
| [Copilot CLI](https://docs.github.com/en/copilot) | `~/.copilot/otel/*.jsonl` |
| [Gemini CLI](https://github.com/google-gemini/gemini-cli) | `~/.gemini/tmp/*/chats/*.json` |
| [Kimi CLI](https://github.com/MoonshotAI/kimi-cli) | `~/.kimi/sessions/` |
| [Qoder / Qoder CN](https://qoder.com/) | `~/.qoder/projects/` and `~/.qoder-cn/projects/` (override with `QODER_CONFIG_DIR` / `QODERCN_CONFIG_DIR`), `~/.qoder{,-cn}/logs/sessions/**/segments/`, plus the IDE's `SharedClientCache/cache/db/local.db`. Both editions report as one `qoder` client |
| [Qwen CLI](https://github.com/QwenLM/qwen-cli) | `~/.qwen/projects/` |
| Reasonix | `~/.reasonix/stats/*.jsonl` (override via `REASONIX_STATE_HOME` or `REASONIX_HOME`) |
| [Amp](https://ampcode.com/) | `tokens amp sync` → `~/.config/tokens/amp-cache/threads/`; older Amp releases write to `~/.local/share/amp/threads/` |
| [Droid](https://factory.ai/) | `~/.factory/sessions/` |
| [Cline](https://github.com/cline/cline) | VS Code globalStorage tasks, or `~/.cline/data/sessions/` for the Cline CLI / desktop |
| [Roo Code](https://github.com/RooCodeInc/Roo-Code) | VS Code globalStorage tasks |
| [Kilo](https://github.com/Kilo-Org/kilocode) | VS Code globalStorage tasks |
| [Kilo CLI](https://github.com/nicepkg/kilo) | `~/.local/share/kilo/kilo.db` |
| [Crush](https://crush.ai/) | `$XDG_DATA_HOME/crush/projects.json` |
| [Goose](https://github.com/aaif-goose/goose) | `~/.local/share/goose/sessions/sessions.db` |
| [Mux](https://github.com/coder/mux) | `~/.mux/sessions/` |
| [Pi](https://github.com/badlogic/pi-mono) | `~/.pi/agent/sessions/`, `~/.omp/agent/sessions/` |
| [kwwk](https://github.com/yellowplushq/kwwk) | `~/.kwwk/sessions/`. Programs embedding kwwk that keep a `.kwwk-sessions/` directory per task: add the parent of those task directories to `scanner.extraScanPaths.kwwk` (or `TOKENS_EXTRA_DIRS=kwwk:<dir>`); only session directories are read, not the code next to them |
| [Zed Agent](https://zed.dev/docs/ai/agent-panel) | `~/.local/share/zed/threads/threads.db` |
| Kiro | `~/.kiro/sessions/cli/`, `~/.local/share/kiro-cli/data.sqlite3` |
| [Warp](https://www.warp.dev/) / Oz | `tokens warp sync` → `~/.config/tokens/warp-cache/usage.json` |
| [Trae](https://www.trae.ai/) | `tokens trae sync` → `~/.config/tokens/trae-cache/sessions/` (international account usage API). The Trae / Trae CN desktop apps keep chat in an encrypted `ModularData/ai-agent/database.db` and write no readable token counts |
| [TRAE CLI](https://docs.trae.cn/cli_get-started-with-trae-cli) | `~/.trae/cli/sessions/` and `~/.trae/cli/archived_sessions/` (v2.0, override with `TRAE_HOME` / `TRAECLI_HOME`); legacy v1 (CoCo) `coco/sessions/<uuid>/traces.jsonl` under the user cache directory |
| [Devin Cloud](https://devin.ai/) | `tokens devin-cloud sync` → `~/.config/tokens/devin-cloud-cache/usage*.json` (opt-in; off by default in `submit`) |
| [Antigravity](https://antigravity.google/) | `~/.gemini/antigravity/conversations/*.db`, `~/.gemini/antigravity-insiders/conversations/*.db` (current builds); older builds via `tokens antigravity sync` → `~/.config/tokens/antigravity-cache/sessions/` |
| [OpenClaw](https://openclaw.ai/) | `~/.openclaw/agents/` |
| [Codebuff](https://codebuff.com/) | `~/.config/manicode/` |
| [Hermes](https://github.com/NousResearch/hermes-agent) | `$HERMES_HOME/state.db` |
| [Synthetic](https://synthetic.new/) | Re-attributed via `hf:` model prefix or `synthetic` provider |
| [Fx](https://github.com/vercel-labs/fx) | `~/.fx/sessions/<sessionId>/usage-v2.json` (per-session aggregates) |
| Mizar | `~/.mizar/sessions/` (override with `MIZAR_SESSIONS_DIR` or `MIZAR_HOME`) |
| Freehand | `~/.freehand/sessions/` and `~/.freehand/trace/` (override with `FREEHAND_HOME`) |
| Mistral Vibe | `~/.vibe/logs/session/unified/` (override with `VIBE_HOME`) |
| Zhanlu (湛卢) | `$XDG_DATA_HOME/zhanlu/zhanlu.db` and `zhanlu-<channel>.db` (defaults to `~/.local/share/zhanlu/`); add databases outside that directory with `scanner.zhanluDbPaths`. Usage is separate from OpenCode. |
| Ada | `$ADA_DB`, or `$XDG_DATA_HOME/ada/ada.db` (default `~/.local/share/ada/ada.db`); saved model calls sharing a message ID count once across forks and clones. |

</details>

`--client claude` means Claude Code. Chats in the Claude web, desktop and mobile
apps, Projects included, are not counted: the apps keep no local per-message
token counts, and tokens does not read your claude.ai account. Claude Code on
the web is covered separately, see [Cloud agent sessions](./docs/cloud-sessions.md).

Clients that expose usage only through an account API need a sync step first —
`tokens cursor sync`, `tokens antigravity sync`, `tokens trae sync`,
`tokens warp sync` — after which they submit like everything else.
Antigravity needs that sync only on older builds: current Antigravity and
Antigravity - Insiders conversation databases are read directly
(`tokens antigravity status` shows which ones were found). Antigravity CLI
submissions use provenance revision 3 so a resubmit can correct duplicate
responses shared by forked conversations.

Pricing comes from [LiteLLM](https://github.com/BerriAI/litellm),
[OpenRouter](https://openrouter.ai) and
[models.dev](https://github.com/anomalyco/models.dev), with the best matching
rate used per model. `tokens submit` warns when missing pricing leaves
token usage at `$0.00`; it still submits the usage.

### Amp thread sync

Current Amp stores threads on ampcode.com, including threads run in Amp's
cloud. With the local `amp` CLI installed and signed in, run `tokens amp sync`
to opt in or `tokens amp status` to see the detected executable, cache path,
cached thread count, and last sync time. Status does not run `amp` or contact
Amp. Both commands support `--json`.

Sync uses `amp threads list --json --include-archived --limit 500 --offset <offset>`
to page through listed threads. It also runs
`amp threads search author:me --json --limit 100` to find recently active
threads that the list can miss and get more up-to-date activity timestamps.
It runs `amp threads export <thread-id>` for new or changed threads and for
missing cache files. `tokens amp sync --force` re-exports all discovered
threads. Only after discovery and every export succeed does it clear retry
entries for threads no longer visible. `droppedPending` reports how many.
Their cached usage stays on disk; a later rediscovery triggers a fresh export.
Ordinary sync keeps unresolved entries and never requests an undiscovered ID.
The sync state reads earlier v1/v2 watermarks and writes v3 on the next state
update. V3 remembers a cleared ID without polling it, so even a stale zero
message count on rediscovery cannot hide it. Keep this state with the cache.

Tokens does not read Amp credentials. The local `amp` CLI uses its own sign-in.
The cache stores only usage metadata in
`<tokens config dir>/amp-cache/threads/T-<id>.json`, not prompts, replies,
tool output, or thread titles. The config directory is normally
`~/.config/tokens` on macOS and Linux and can be overridden with
`TOKENS_CONFIG_DIR`; `tokens amp status` shows the resolved cache path.

With this fork's CLI and a fresh configuration, `tokens submit` and `tokens serve`
refresh Amp only after an explicit sync completes and records opt-in in
`<tokens config dir>/amp-cache/state.json`. The upstream binary installed by
`/install.sh` can leave state after a partial sync. This fork honors existing
legacy state, so an imported cache may already have automatic refresh enabled.
If the first sync is interrupted or only partly succeeds, run `tokens amp sync`
again yourself. Having a cached thread alone does not enable automatic refresh.
`amp status --json` reports `pending` (known updates not yet exported) separately
from `autoRefreshEnabled`. A successful export alone does not enable refresh.
If a refresh fails, ordinary submissions continue using the existing cache.
Use ordinary `tokens submit` after Amp cloud sync. This fork accepts `--replace`
only for legacy local Amp history. It refuses a configuration that has started
cloud sync or contains an `amp-cache` directory, even after a successful
`--force`. The upstream binary may not refuse it. Do not use Amp `--replace`
after cloud sync with either binary: incomplete history can delete previously
reported days. The scanner also reads
legacy files from `~/.local/share/amp/threads/` (or
`$XDG_DATA_HOME/amp/threads/`). If both sources contain usable measurements
for the same thread ID, only the synced copy counts.

Thread exports cover only the main agent. To reconcile missing subagent and
system-model usage, sync checks the daily account model summaries from
`amp usage --details` for today and yesterday in the CLI's reporting time zone.
Use `tokens amp sync --days 30` to backfill 30 days (`--days` accepts 1–365,
including today). The `amp-cache/daily/` files retain only day boundaries,
fetch time, and per-model token counts, not prompts or thread titles. Valid
summaries fill gaps without double-counting the thread usage or adding session
activity. If a daily summary is unavailable or cannot be reconciled, usable
thread data still counts. Older threads absent from `threads list` can still be
missed: `threads search` returns only the 100 most recently active threads.
Between syncs, an agent-only update can also fall outside that window while
the listed update time stays unchanged. Use `--force` to refresh listed
threads in this case; it cannot recover undiscovered threads.

### Cindy sessions and Codex routes

Run Tokens on the machine that hosts Cindy to discover local Claude Code, Codex CLI,
and Pi sessions, including Pi subagents in
`pi-agent-home/runtime/pi-subagent-runs/<session-id>/<run-id>/sessions` under Cindy’s app data.
When a Cindy agent runs Tokens, its `CLAUDE_CONFIG_DIR` or `CODEX_HOME` pointing to
a Cindy-managed directory does not replace the scan of `~/.claude` or `~/.codex`,
respectively. If you run Codex through Magpie, Tokens can use the local
`~/.config/magpie/usage.jsonl` ledger to attribute routed requests to the served
model and pricing tier. Response IDs stay on your machine.

### Import historical usage

Use `tokens import claude-stats-cache --dry-run` to preview eligible archived
usage before uploading. The archive appears separately on the all-time profile
and is excluded from rankings and the public usage API. See the
[CLI guide](./docs/deploy/tokens-cli-usage.en.md#import-historical-usage) for upload
commands and cutoff rules.

## Repository layout

```text
cli/                 Rust workspace — tokens CLI (upstream command set, 1.x version line)
web/                 Next.js app — leaderboard, teamboard, auth, profiles, embeds
packages/            npm distribution packages (CLI + platform binaries)
docs/deploy/         Self-host deployment (checklist, Docker assets, CLI guide)
docs/archive/        Finished planning checklists, not an active tracker
CHANGELOG.md         This fork's tagged releases
web/features/        BDD behavior specs (Chinese scenarios, English keywords)
tests/e2e/           Playwright end-to-end tests
```

Project workflow rules follow the SBTD `v2.0.0-rc.4` project template plus the managed Graft block. Before changing a package or layer, read its guidelines under [docs/spec](docs/spec/); use the [lessons entry](docs/spec/lessons.md) and [lesson index](docs/lessons/index.md). Shared task history lives in `ai/tasks/`; task reports, local state and handoffs stay ignored. The retired Trellis tree is not an active workflow entry.

## License

MIT — see [LICENSE](./LICENSE).

Built on [Tokscale](https://github.com/junhoyeo/tokscale) by
[Junho Yeo](https://github.com/junhoyeo), via
[missuo/tokens](https://github.com/missuo/tokens). Credit for the original
design and implementation goes to the upstream authors and contributors.

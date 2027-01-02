# Changelog

[中文](./CHANGELOG.zh.md)

This file records tags published by this repository. The version line is `1.x`.
Tags such as `v27.x` belong to upstream `missuo/tokens` and are not releases of this fork.

## [1.1.4] - 2027-01-02

### Added

- Scan Zhanlu (湛卢) SQLite databases as a separate local client and recognize Zhanlu in the site catalog and submissions.
- Scan Ada’s saved model calls, deduplicate by message ID across forks and clones, and accept Ada submissions. After cleanup, a complete local Ada database can reconcile a date range that still contains at least one Ada contribution.
- Reconcile Amp thread exports with daily account model summaries via `tokens amp sync --days` (1–365). The fork retains explicit consent for automatic refresh on fresh configurations, caches no prompts or titles, and excludes cloud and daily data from `--replace`.
- Add `Year` and `Last year` UTC filters to Leaderboard and Teamboard, with matching API periods and year-specific cache keys.
- Warn on submit when missing model rates leave token usage at `$0.00`, without suppressing submission or changing pricing.

### Fixed

- Count Antigravity checkpoint calls and distinct retries, deduplicate shared Antigravity CLI responses across forks, and accept submission provenance revision 3 for Antigravity CLI corrections.
- Recover orphaned Codex fork usage once while preserving Magpie model and pricing attribution.
- Improve Cursor’s billing availability fallback and legacy pagination; do not publish incomplete billing windows. Keep the fork’s Cookie safety checks.

### Changed

- Update bilingual READMEs and CLI guides. The Web catalog grows from 67 to 69 clients; the fork CLI scans 66, up from 64.
- No new SQL migrations; local `CACHE_FORMAT_VERSION` remains 9. Antigravity and Antigravity CLI use checkpoint-aware cache namespaces; only Antigravity CLI submission provenance advances to 3. Codex parser revision moves from 24 to 25 and TraeCli from 28 to 29.
- This repository’s manifest versions (Cargo workspace and `packages/cli*`) and pinned script refs advance to `1.1.4` and `v1.1.4`, respectively. This repository publishes tags only, with no GitHub Releases. `/install.sh` still installs the latest upstream `missuo/tokens` release binary (v27.5.7 when preparing this tag).

## [1.1.3] - 2026-12-27

### Added

- Scan Cindy’s Pi subagent sessions and attribute usage to Pi alongside the parent sessions (upstream v27.5.6).
- Show built-in autosubmit diagnostics in `tokens status`, including a Windows Task Scheduler hint. Both `tokens status` and `tokens autosubmit status` flag an enabled job as `overdue` when its last successful run was more than two configured intervals ago.

### Fixed

- Keep scanning `~/.claude` and `~/.codex` when a Cindy agent’s environment points to its managed accounts. Treat a blank `CODEX_HOME` as unset when scanning archived Codex sessions.
- Limit `tokens status` process detection to five seconds. On Windows, built-in autosubmit runs without opening a console window via `tokensw.exe` and raises below-normal process priority to normal at run time.

### Changed

- Link to [Lody’s repository](https://github.com/LodyAI/Lody), document Cindy discovery and autosubmit in both CLI guides and READMEs, and clarify the Windows setup on `/docs` without changing the self-hosted scripts.
- No new SQL migrations. The local `CACHE_FORMAT_VERSION` remains 9.
- This repository’s manifest versions (Cargo workspace and `packages/cli*`) and pinned script refs advance to `1.1.3` and `v1.1.3`, respectively. This repository publishes tags only, with no GitHub Releases. `/install.sh` still installs the latest upstream `missuo/tokens` release binary (v27.5.6 when preparing this tag).

## [1.1.2] - 2026-12-26

### Added

- Read Grok Build agent-host session snapshots (`usage.json`, `meta.json`, and `grok-session-model`) and reconcile usage across sources without counting it twice (#46; upstream v27.5.4–v27.5.5).
- Scan the local MiniMax Code (`mcode`) runtime database at `~/.minimax/v2/sqlite/runtime-state.sqlite` read-only, skip `backups/`, and deduplicate overlapping `headless/mcode/*.jsonl` records (#46).
- Discover Lody’s isolated profiles and Magpie gateway session directories under `~/.lody`, `~/.lody-oss`, and `LODY_DATA_DIR` (#46).
- Add local Raven, Raycast Agents, and Alma collectors, expanding this fork’s CLI scan from 61 to 64 client types. The Web catalog grows from 63 to 67 with `raven`, `raycast-agents`, `alma`, and `new-api`, and serves `client-artex.png`, `client-raven.png`, and `client-raycast-agents.png` locally (#46).

### Fixed

- Prevent duplicate and undercounted Grok Build usage across `updates.jsonl`, `logs/unified.jsonl`, and agent-host snapshots, including truncated logs. Conflicting subagent model evidence falls back to `grok-unknown` rather than guessing (#46).
- Exclude Raycast Agents’ embedded `provider-sessions` from native Codex and Claude scans to avoid counting the same usage twice (#46).
- Exclude Web-only `new-api` from `/docs`’ CLI count so the page correctly reports 67 Web client types and 64 scanned by this fork’s CLI (#46).

### Changed

- No new database schema migration. The local `CACHE_FORMAT_VERSION` remains 9; only Grok’s local `parser_version(ClientId::Grok)` advances from 7 to 9 for an automatic rescan. The Web submission provenance revision remains 1.
- If deduplication lowers historical Grok counts, check that the original device’s logs cover every affected day. If needed, use `tokens submit -c grok --replace` with `--since` and `--until` to replace only that period.
- This repository’s manifest versions (Cargo workspace and `packages/cli*`) and pinned script refs advance to `1.1.2` and `v1.1.2`, respectively. This repository publishes tags only, with no GitHub Releases. `/install.sh` still installs the latest upstream `missuo/tokens` release binary (v27.5.5 when preparing this tag).

## [1.1.1] - 2026-12-17

### Added

- Discover Cindy-managed local Claude Code, Codex CLI and Pi sessions and Orca-isolated Antigravity CLI databases. Add local Mizar, Freehand and Mistral Vibe parsers. The Web catalog accepts 63 clients and the fork CLI scans 61. (#42)
- Attribute Codex Magpie routes to the served model and pricing tier using the local ledger. The Web profile shows the requested route. Response IDs stay on the device. (#43)
- Import historical usage as a separate profile archive and read public scanned usage via `/api/v1/users/<username>` and its `stats`, `daily` and `models` sections. The read API allows cross-origin requests without a key, limits each IP to 60 requests per minute and returns 404 for private or banned profiles. (#44)

### Changed

- Prepare fork manifests at `1.1.1` and installation-script references at `v1.1.1`. Keep cache format 9 and refresh existing Codex (22 → 24) and TRAE CLI (26 → 28) parser results for route attribution. No new SQL migration.

### Fixed

- Deduplicate copied Codex cumulative usage across rewritten providers and reuse cached Antigravity desktop database scans. (#42)
- Reject conflicting archive uploads with overlapping coverage. The all-time profile omits archival usage already covered by scans. Archives are excluded from rankings and the public usage API. (#44)

### Removed

- Retire the Vercel Hobby deployment guides, both README sections and related links. Production Vercel Cron continues to use GET, and the self-hosted Cron instructions continue to use POST.

## [1.1.0] - 2026-12-12

### Added

- Purple-themed (`#7C3AED`) 2026 Year in Review (Tokens Wrapped) across `/wrapped`, `/wrapped/2026`, `/u/[username]/wrapped/2026`, and `/api/users/[username]/wrapped/[year]` (#40; upstream v27.4.2–v27.4.3). Includes the 7-chapter story modal, 53-week calendar heatmap, milestone timeline, weekly rhythm and top peak days, anonymized device/MCP breakdowns, dual-theme (`Midnight Violet` dark / `Editorial Paper` light) `/api/og?mode=wrapped` share cards with the `SITE_HOST` watermark, email `/login` auth routing, and full `en` / `zh-CN` / `ja` i18n. Privacy toggles, submitted-data clears, and account deletion synchronously hard-invalidate `wrapped:<username>`, `wrapped-rankings`, and `wrapped-rankings:2026` with `{ expire: 0 }`.
- Legacy TRAE CLI (v1 / CoCo) `traces.jsonl` streaming leaf-span parsing while preserving local `token_count` priority and `.jsonl.zst` corrupt-frame rejection (#39; upstream v27.4.2).
- Devin Cloud CLI support (`tokens devin-cloud login|logout|status|sync`) with local `session_id` deduplication against `devin-cli` / `devin-desktop`, explicit opt-in (`submit_default: false`), and `0600` credentials under `devin-cloud-cache/credentials.json` (#39; upstream v27.4.2).
- Web client catalog and validation expanded from 57 to 60 clients by registering `artex`, `factory-cloud`, and `devin-cloud` so submissions from upstream `v27.4.4` binaries are accepted without rejection (#38; upstream v27.4.2). This fork's CLI scans 58 clients locally (skipping ARTEX `psql` and deferring Factory Cloud CLI).
- Self-hosted bilingual CLI upgrade guides across `/docs` (`en` / `zh-CN` / `ja`), `docs/deploy/tokens-cli-usage*.md`, and `README*.md`: macOS `brew upgrade owo-network/brew/tokens` (without starting a resident background service), Linux `curl -fsSL https://<site>/install.sh | TOKENS_NO_SERVICE=1 sh` (preserving existing systemd drop-in config plus optional `systemctl --user restart tokens`), Windows `npm i -g tokens-cli@latest` (preserving the PowerShell `$PROFILE` function), and post-upgrade history refresh guidance.

### Fixed

- Antigravity protobuf usage decoding no longer counts field `#1` (model enum) as input tokens, extracts cache writes (`#4`), falls back to `#3 - #9` when `#10` is missing, and extends the local `is_rejected_generation` guard to fields `[2, 3, 4, 5, 9, 10]`; CLI and Web accept parser revision `2` for `antigravity` and `antigravity-cli` (#38; upstream v27.4.2).
- WorkBuddy deduplicates copied provider calls across session files via provider message ID, event ID, and timestamp; submit parser revision stays `1` to protect accounts whose older local logs have already been purged (#38; upstream v27.4.2).
- OpenCode `claude-agent` sessions now yield to complete local Claude Code transcripts (`native.sessionID` plus ±10-minute exact token fallback) instead of double-counting under both clients; CLI and Web accept parser revision `2` for `opencode` (#38; upstream v27.4.2).
- Codex preserves startup `thread_settings_applied` `selected_speed` on the first turn while protecting `compacted` replays; Web `codex` parser revision remains `4` (#38; upstream v27.4.4).
- Windows npm launcher applies `toNamespacedPath` for built-in binary paths `>= 260` characters on `win32`, and `tokens import` now reads UTF-8, UTF-8 BOM, and UTF-16 LE/BE BOM PowerShell exports (#39; upstream v27.4.3).
- Cursor expired-session prompts now instruct users to run `'tokens cursor login'` across `en`, `ja`, and `zh-CN` CLI locales (#39; upstream v27.4.4).
- API username-case `308` canonical redirects now build targets from `NEXT_PUBLIC_URL` (falling back safely to `request.url`) across `/api/users/[username]`, `/api/embed/[username]/svg`, and `/api/users/[username]/wrapped/[year]` (#39, #40; upstream v27.4.3).

### Changed

- **No database schema migration is required.** `CACHE_FORMAT_VERSION` remains **9**; only clients whose `parser_version` changed automatically rebuild their local parsed-message cache (`Codex` `21 -> 22`, `TraeCli` `24 -> 26`, `Antigravity` / `AntigravityCli` `1 -> 2`, `WorkBuddy` `1 -> 2`, and new `DevinCloud` `1`).
- **Expected historical count adjustments:** deduplicating Antigravity, OpenCode `claude-agent`, and WorkBuddy usage can legitimately lower previously inflated totals. After upgrading, run `tokens submit` to automatically supersede corrected Antigravity, OpenCode, and Codex history; users affected by WorkBuddy duplicate-session inflation or OpenCode full-day zeroing should run `tokens submit --replace`.
- Pruned six dead legacy Rust modules and unused Cargo dependencies while retaining local test coverage and `assert_cmd`, and replaced `mlugg/setup-zig@v2` in `.github/workflows/publish-cli.yml` with cached official Zig `0.13.0` tarball downloads verified by SHA-256 (#37; upstream v27.4.2–v27.4.3).
- Aligned with upstream `missuo/tokens v27.4.4`. This fork's Cargo workspace and `packages/cli*` manifests use `1.1.0`, and the five `PINNED_SCRIPTS_REF` locations (`web/src/lib/scriptsRef.ts`, `README.md`, `README_zh.md`, `docs/deploy/tokens-cli-usage.md`, `docs/deploy/tokens-cli-usage.en.md`) advance from `v1.0.7` to `v1.1.0` (raw script links resolve once the `v1.1.0` tag is pushed). `/install.sh` still installs the latest upstream `missuo/tokens` release binary (`v27.4.4` at preparation), not the fork's CLI build.

## [1.0.7] - 2026-11-28

### Added

- The scanner and site support Qoder (including Qoder CN under the same `qoder` ID), `kwwk`, and TRAE CLI (`trae-cli`, distinct from `trae`). The scanner now recognizes 57 clients (#30–32).
- Antigravity can read desktop conversation databases and discover ACP sessions under T3 Code. Copilot can read SDK `session-state` usage (#32).
- `tokens amp sync` imports usage through the locally signed-in Amp CLI; `tokens amp status` inspects the cache without contacting Amp. Only a completed explicit sync enables refresh for `submit` and `serve`. The cache excludes prompts, replies, titles and tool output. Ordinary submissions can use cached usage after a refresh failure; `--replace` is not available for cloud-synced Amp history (#33).

### Fixed

- Hermes now attributes session usage across assistant messages, and Amp uses message timestamps rather than assigning the whole thread to its creation day. Amp also strips upstream organization prefixes from model IDs. The site accepts parser revision 2 for Hermes and Amp so corrections can supersede older counts (#30, #32).
- The CLI accepts bridged Cursor JWT subjects for desktop sign-in. Autosubmit measures its interval from the start of a run and tolerates scheduler jitter instead of skipping alternating runs (#32).
- Overlapping or replayed local sources no longer inflate usage in the affected parsers, including Qoder observations and forked Codex rollouts (#32). Switching the site's language now reloads the whole page (#31).

### Changed

- Pi-format sessions retain reported inference speed. Profile speed breakdowns show only known tiers; omitting the unknown row does not remove tokens from usage totals (#31, #32). The CLI and docs also distinguish Claude Code logs from the Claude web, desktop and mobile apps, which are not scanned.
- `CACHE_FORMAT_VERSION` stays at **9**. Only clients whose `parser_version` changed automatically refresh their local parsed-message cache; no global cache reset or new database migration is required. The CLI and CI use Rust `1.100.0` (#32, #33).
- This fork's Cargo and npm manifests use `1.0.7`; its documentation pins helper scripts to `v1.0.7`. Those script links resolve once the tag is pushed. `/install.sh` still installs the latest upstream `missuo/tokens` release binary (`v27.4.1` at preparation), not the fork's CLI build.

## [1.0.6] - 2026-11-15

### Changed

- The header mark is the brand purple tile again (#27): a white T on #7C3AED, the same purple as the favicon. The upstream v27.2.1 sync had brought the upstream blue tile back.
- Buttons, links, focus rings, and the primary chart series moved from blue to the brand purple (#27): the theme variables now resolve to #7C3AED in the light theme and #A78BFA in the dark theme, and the hover surface tint is violet in both.
- The top page-loading progress bar is purple instead of blue (#27).
- Open Graph share cards use the brand purple (#27): the accent color and the one-year activity heat scale form a purple ramp, the avatar fallback background is light violet, and the background glow is purple.
- Embeddable profile cards: the brand color and the token gradient end are purple in both light and dark themes, and the light theme's glow is purple; the isometric 3D embed's accent is purple as well (#27).
- The profile badge colors its tokens metric purple instead of blue (#27).
- The app icons are purple (#27): the iPhone home-screen icon (180) and its 1024 source image are full-bleed opaque purple squares with the same layout as the previous blue icons, and the Android/PWA icons (192 and 512) are re-exported from the site's purple favicon — a white T on a purple tile, transparent outside the rounded corners.
- This repository's manifest versions (Cargo workspace and `packages/cli*`) and pinned script refs advanced to `1.0.6` and `v1.0.6`, respectively, for this repository's `v1.0.6` tag. This repository publishes tags only, with no GitHub Releases; these version and ref changes do not change the upstream binary version installed by `/install.sh`.

## [1.0.5] - 2026-11-14

### Added

- Multilingual interface from upstream v27.2.1 (#20): the web UI and the CLI now ship English, 中文, and 日本語 catalogs with a language switcher and locale-prefixed URLs. The legacy `tt_locale=zh` cookie maps to `zh-CN`, and old unprefixed Chinese URLs redirect instead of returning 404. The CLI accepts `--lang` and `TOKENS_LANG`.
- The leaderboard gains a "Yesterday" period, and the profile page's "today" card is pinned to today with a switch to yesterday — a card toggle, not a period option (#22; upstream v27.2.1).
- Redesigned Open Graph cards (#23; upstream v27.2.1): site, page, and profile cards render in all three locales, and the profile card shows tokens, spend, rank, active days, top clients, and a one-year activity strip.
- Cursor desktop sign-in and unified Cursor billing (#23; upstream v27.2.1).
- Account time zone setting (#21, #24): the settings page offers a time zone, and leaving it blank falls back to browser auto-detection. The profile page's "today" and the chart end date follow the viewer's time zone — the viewer's setting when present, otherwise the browser-detected one. Fill in an IANA name (such as `Asia/Shanghai`) or `UTC`; offsets like `+08:00` and abbreviations like `EST` are rejected.
- Cursor CLI account sign-in discovery (#23; upstream v27.2.1): without the desktop IDE, the CLI can use a Cursor Agent CLI login — the CLI's Keychain item on macOS or its `auth.json` on macOS, Linux, and Windows — selected explicitly with `tokens cursor login --source cli`; API-key-only CLI sessions cannot read dashboard usage.

### Fixed

- Cursor synchronization is incremental (#22; upstream v27.2.1): the CLI fetches only the recent delta from a watermark that accounts for the correction window and clock skew, merges by event identity without losing history, leaves the cache untouched on an empty delta, and still performs a full sync on a cold cache.
- The leaderboard ships the full board in one payload and locates the viewer client-side (#22; upstream v27.2.1). It no longer streams, so a failure surfaces as a 500 instead of a broken stream.
- GitHub rate limiting no longer wipes profile social links: snapshots are written only when both GitHub requests complete (#23; upstream v27.2.1).
- Parser fixes from upstream v27.2.1 (#23): Devin sessions deduplicate by request ID and Codex `.jsonl.zst` logs are scanned; Pi and DSH undercounting, Codex compaction accounting, Cursor cross-event snapshot duplication, and negative DSH values are corrected.
- Windows autosubmit fixes from upstream v27.2.1 (#23), including the windowless `tokensw` launcher packaged with the CLI.
- Turning a profile private now purges the leaderboard caches immediately (#23): the shared data cache and the en, zh-CN, and ja leaderboard pages are invalidated at once, with no staleness window.
- A database hiccup on a profile page no longer turns into a cached 404: 5xx responses propagate instead of being cached (#23; upstream v27.2.1).
- Empty-state icons on the settings page are centered (#22; upstream v27.2.1).

### Changed

- **This release carries one database migration, `0028_add_user_timezone` (a nullable `timezone` column on `users`); run it before the new code serves traffic.** Vercel Production builds run `db:migrate` automatically before compiling (`web/vercel.json`, only when `VERCEL_ENV` is `production`; the `main` branch does not auto-deploy). Self-hosted installs must run `DATABASE_URL=… bun run db:migrate` by hand before building and starting the new web code (`docs/deploy/self-host-production.md`); Docker upgrades run `docker compose exec web bun run --cwd web db:migrate` inside the web container (`docs/deploy/docker/prod/README.md`). On an unmigrated database, session parsing keeps working (the time zone degrades to auto-detection), but password sign-in, device polling, team-related queries, and the settings time zone endpoints (503) fail — migrate first.
- MCP server names are no longer scanned or submitted by default (#22, #23; upstream v27.2.1). Opt in with `tokens mcp-names`, the `shareMcpServerNames` setting in `settings.json`, or `submit --include-mcp`; `submit --dry-run --json` prints the exact payload. The server stores names only when the payload carries `mcpServersOptIn: true`, drops names sent by older CLIs, and clears the stored list on the next local submission; the privacy and docs pages describe this default.
- Revoking a read token on the settings page now goes through a confirmation dialog (#22): the dialog spells out that the token stops working at once — badges and embeds reading the private profile with it show "not found" until a new token is issued.
- This repository's manifest versions (Cargo workspace and `packages/cli*`) and pinned script refs advanced to `1.0.5` and `v1.0.5`, respectively, for this repository's `v1.0.5` tag. This repository publishes tags only, with no GitHub Releases; these version and ref changes do not change the upstream binary version installed by `/install.sh`.

## [1.0.4] - 2026-10-25

### Added

- Model-level inference speed usage from Claude's reported speed and Codex's selected speed, carried through the CLI cache, submissions, and profile data without changing token totals or pricing (#14; upstream v27.1.5).
- Profile token-composition shares and inference speed tiers in today's usage, day details, and period model tables; missing speed remains unknown (#15).
- Discovery of Paseo-managed Claude Code and Codex CLI sessions through native provider data directories, with existing parsers and file deduplication (#15).
- This repository's CLI source adds `tokens cloud submit` and `tokens cloud status` for Claude Code on the web sessions, with hashed session devices and provider-grouped profile/settings rows (#16). The binary installed by `/install.sh` comes from upstream releases, which also include `tokens cloud` starting with v27.1.4. Codex cloud is not supported. Server rules validate `cloud_` keys and provider/client correspondence, reject backfill and replacement, force device names to null, disallow renaming, and prevent adoption of legacy history or replacement of the account's MCP list.

### Fixed

- Antigravity CLI synchronization fixes from upstream v27.1.4: sync before submit/autosubmit/serve when a language server is active, a shared 60-second implicit-sync RPC budget, and partial-refresh reporting that retains cached sessions (#13). Explicit sync exits successfully on partial session refresh failures but still fails on discovery or lock errors; a Windows test-helper clippy fix is included.
- Profile uses the official OMP icon (#15).
- Device-name masking descriptions now explain that names of four characters or fewer expose only the first character; longer names retain the first and last two characters.
- Cloud setup documentation now uses the site-served `/install.sh`, which by default installs the latest GitHub Release binary from upstream `missuo/tokens` (currently v27.1.5; `tokens --version` reports 27.1.5). Token setup now points to `tokens.camp`, submissions require `TOKENS_API_URL=https://tokens.camp`, and the documentation lists the actual GitHub download domains.

### Changed

- Vercel Git auto-deploy for `main` is disabled via `git.deploymentEnabled` in `web/vercel.json` (#11). Production deploys are triggered manually.
- Local cache format advanced from 8 to 9 (#14). **Downgrading to an older CLI rebuilds the local cache from session logs.** History that exists only in the newer cache cannot be recovered from deleted source logs; back up both cache and source logs before downgrading.
- This repository's manifest versions (Cargo workspace and `packages/cli*`) and pinned script refs advanced to `1.0.4` and `v1.0.4`, respectively, for this repository's `v1.0.4` tag. This repository publishes tags only, with no GitHub Releases; these version and ref changes do not change the upstream binary version installed by `/install.sh`.

## [1.0.3] - 2026-10-17

Corresponds to commit `a752960`, the version running in Production on tokens.camp.

### Added

- First production release on tokens.camp (https://tokens.camp).
- Vercel Hobby deploy path (#9). Upstash rate limiting is used only when both the REST URL and token are set; self-host and Docker keep the in-process 10/60s limiter. Vercel Cron accepts GET on the daily maintenance route. New Vercel Hobby deploy runbook.

### Fixed

- Upstash auth limiter keys are namespaced by `VERCEL_ENV` (fallback `local`), so Preview and Production no longer share one bucket (#10).

### Changed

- README headers split by language. `Changelog`, `Deploy`, and `CLI` open the English documents. `更新日志`, `部署`, and `手册` open the Chinese documents. The English deploy checklist and CLI guide are `docs/deploy/self-host-production.en.md` and `docs/deploy/tokens-cli-usage.en.md`. (#8)
- Docs use the Vercel project name `tokens` in custom domain sections, and the Vercel free address is corrected to `tokens-blush.vercel.app`.

## [1.0.2] - 2026-10-13

### Added

- Private mode. `tokens login --private` hides an account from public rankings and prints a one-time read token. Settings can turn it off; a submit token cannot.
- Docs page section for private mode, plus a note that CLI login needs a signed-in site account and the `/device` code.
- Changelog for this fork's tags.

### Changed

- Cherry-picked upstream parser fixes onto the `1.0.x` line: Pi usage follows the served model, Claude 1-hour cache writes use the 1-hour price, and model ID prefixes can be stripped from `settings.json`.
- Usage charts no longer ship megabyte-sized SVG paths.
- READMEs no longer say the CLI is unchanged, no longer recommend `bunx` for login or submit, and count 54 catalog clients.
- Finished Teamboard checklist moved to `docs/archive/`. The HTML demo was removed.
- Script download URLs and package versions advanced to `v1.0.2`.

## [1.0.1] - 2026-09-21

### Added

- Team, Group, and Teamboard landed on the published line with this tag.
- Craft Agent scanning and `WORKBUDDY_CONFIG_DIR`.

### Fixed

- CLI core brought in line with upstream `27.1.1` by cherry-pick, without adopting the `27.x` version numbers.
- Codex no longer double-counts exec captures; the submit parser revision is 3.
- Grok session spans stay on one log. Command Code counts cached prompt tokens once. Antigravity's capped reader stays off Windows. Usage helpers stay macOS-only.
- Script download URLs advanced to `v1.0.1`.

## [1.0.0] - 2026-09-18

### Added

- First tag of this self-hosted fork: email and password sign-in, Team data already in the tree, English/中文 UI, and purple brand mark.
- Production Docker assets, local Compose reference, and the deploy checklist.
- Pre-install scripts and resident submit scripts that pin `TOKENS_API_URL` to the operator's site.
- Docs install tabs that point at this site and do not use `brew services` or `bunx` for login and submit.

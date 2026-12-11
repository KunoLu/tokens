---
schema_version: 1
id: 20261211-v110-pr1-cli-prune-ci
workflow_mode: default
mode_source: default
mode_note: 按用户确认的 v1.1.0 PRD 执行 PR 1，单 PR；不合并、不部署。
status: "done"
branch: sync/v1.1.0-pr1-cli-prune-ci
sync_scope:
  - ".github/workflows"
  - "ai/tasks"
  - "cli"
created_at: "2026-12-11T17:54:48+08:00"
updated_at: "2026-12-11T22:56:36+08:00"
completed_at: "2026-12-11T22:56:36+08:00"
---
# PR 1：CLI 底座裁剪与 CI 维护（v1.1.0）

基线 `d0846a28cc93b14340a03e4c0ed6cd40fbe67c33`（`main@d0846a28`）。本任务仅实施 `KunoLu/tokens v1.1.0` 的 PR 1：

- 改良版上游 `#161`（`ffca95cea6020a6366c1aec5cac11073a52cd81f`）：删除 6 个遗留死模块（`wiki.rs`、`content_extractor.rs`、`parser.rs`、`tui_signal.rs`、`model_alias.rs`、`opencode_model_name.rs`）及冗余 Rust 代码/Cargo 依赖，保留本仓所有本地定制（`amp_sync`、`model_id_prefixes_to_strip`、内联至 `scanner.rs` 的 `parse_jsonc`、`Settings.model_aliases: Option<serde_json::Value>` 兼容，以及 `v1.0.7` 新增的 `amp`/`qoder`/`trae_cli`/`antigravity` 等增强），版本号保持 `1.0.7`，同步更新 `cli/Cargo.lock`。
- 上游 `#165`（`79f5013616b445f5580b01509257b8d9fd5d82e3`）：`.github/workflows/publish-cli.yml` 移除 `mlugg/setup-zig@v2`，改为官方 Zig `0.13.0` Linux x86_64 tarball 下载 + SHA-256 校验 + 缓存直装，沿用本仓 `actions/cache@v5` 与 `dtolnay/rust-toolchain@stable`。
- 严格不触碰 PR 2–PR 5 代码，不升级版本号，不修改 `web/`；状态已推进至 `checking`，提交并推送分支后即将创建 PR、运行 `/ponytail-review` 与等待 CI。

未完整调用 `grill-with-docs` 的原因：用户已确认 `v1.1.0` PRD，PR 1 范围、红线 A/B 与验收标准均明确。

## 验收要点

- **红线 A**：`cli/tokens-cli/Cargo.toml` 的 `[dev-dependencies]` 保留 `assert_cmd = "2.0"`，`cli/tokens-cli/tests/amp_sync.rs` 正常编译与通过（基线 18 用例不减）。
- **红线 B**：移除 `parse_local_clients` 时，将 `cli/tokens-core/tests/qoder.rs` 全部 6 处与 `cli/tokens-core/tests/trae_cli.rs` 全部 2 处调用与断言 1:1 迁移至 `parse_local_unified_messages_with_pricing*`（基线 `qoder` 31 用例、`trae_cli` 18 用例均不减）。
- 本地全量验证通过：`cargo clippy --manifest-path cli/Cargo.toml --all-targets -- -D warnings` 零警告、`cargo test --manifest-path cli/Cargo.toml` 全绿、`cargo build --release --manifest-path cli/Cargo.toml -p tokens-cli && cli/target/release/tokens --version` 确认仍为 `1.0.7`。

## 本地验证结果

- `cargo clippy --manifest-path cli/Cargo.toml --all-targets -- -D warnings`：通过，零警告、零错误。
- `cargo test --manifest-path cli/Cargo.toml`：全绿，共 **2,607 passed / 0 failed / 5 ignored**（其中 `tokens-cli` 单元测试 287 passed + 1 ignored、`amp_sync` **18/18**、`tokens-core` 单元测试 2,189 passed + 2 ignored（含迁回统一入口的 5 组共 10 个 `test_local_unified_*` 端到端测试）、`anthropic_catalog` 2 ignored、`qoder` **31/31**、`trae_cli` **18/18**，其余集成测试均全绿；5 个 ignored 不计入通过）。
- `cargo build --release --manifest-path cli/Cargo.toml -p tokens-cli && cli/target/release/tokens --version`：构建通过，输出 `tokens 1.0.7`（版本号保持不变）。
- `RUSTDOCFLAGS="-D rustdoc::broken-intra-doc-links" cargo doc --manifest-path cli/Cargo.toml --no-deps`：通过，零失效 intra-doc 链接（同步修复 `lib.rs`、`scanner.rs` 与 `tokens-cli/src/main.rs:1114` 断链注释）。
- 边界复核：未触碰 PR 2–PR 5 代码与 `web/`，未恢复死函数 `parse_local_clients`；当前已重新推进至 `checking`，提交并推送后进入 PR #37 第 2 轮审查与 CI 检查。

## Mode C 核对范围与变更文件证据

- **核对方式**：Mode C（`workflow_mode: default`，声明目录范围 + 相对 `main@d0846a28` 的全部变更文件清单及真实 SHA-256，明确列出 6 个删除文件；`ai/tasks/20261211-v110-pr1-cli-prune-ci/task.md` 自身无法自包含自身哈希，不参与自引用哈希）。
- **声明目录范围（`sync_scope`）**：`.github/workflows`、`ai/tasks`、`cli`（严格不触碰 `web/` 与 PR 2–PR 5 范围）。
- **相对 `main` 现存新增/修改文件（23 个，其中 22 个附真实 SHA-256，`task.md` 自身排除）**：

| 状态 | 路径 | 字节数 | SHA-256 |
|---|---|---:|---|
| M | `.github/workflows/publish-cli.yml` | 13552 | `675db60930ed45b591cb26dffc2d45e99b0dbba61669b0579a66d67301f74279` |
| A | `ai/tasks/20261211-v110-pr1-cli-prune-ci/task.md` | — | self-excluded（任务记录文件自身不自引用） |
| M | `ai/tasks/index.md` | 3103 | `5991e15cafd40282471d2cb6c70ff76532ea4e8042b05f5a5a61a76512199335` |
| M | `cli/Cargo.lock` | 73700 | `bf423e07c7b141fcd4224f858af71e62dd7ca9a6bc084a6b3355198998c158a0` |
| M | `cli/Cargo.toml` | 2456 | `d8c63776c03e144b66db5265f38b4d85706fce3370472b947ba0b54a5b449ba6` |
| M | `cli/tokens-cli/Cargo.toml` | 2098 | `fbafa74fb98b17fde8ce1ed625d974c8b417ba680d38549ea9d5de017d7179a0` |
| M | `cli/tokens-cli/src/main.rs` | 158283 | `d7077bbaa5f04ac010336f9848e51e9f18baad4e4fd9ec91cb0b902f21e5366a` |
| M | `cli/tokens-cli/src/settings.rs` | 14188 | `222cb8946770010130faea7b59e753ce169a50055dddfc96a15b2da6f60a09b4` |
| M | `cli/tokens-core/Cargo.toml` | 1504 | `f82d72b67e7c28f09c24a57ebb3f11b650991cea38b1bc1bb380720841ede7e1` |
| M | `cli/tokens-core/src/aggregator.rs` | 38119 | `f3a151f136d47721365a19d3640037afeb083ccde6e3a5bfb19ba17109c8b1e5` |
| M | `cli/tokens-core/src/clients.rs` | 91112 | `3c79397af29c81238b9ff423ae3400dea711a3c1a7922137f8b4d0c23db8be96` |
| M | `cli/tokens-core/src/lib.rs` | 597336 | `72812b48bdc905f311096cc0d2f7237501748fd5906e9b01c1efc7b254348b09` |
| M | `cli/tokens-core/src/message_cache.rs` | 332056 | `0aca7f6bc1084275be6f22f6e535a1b5f1099664f44acffcfd7872a7238c1f5e` |
| M | `cli/tokens-core/src/pricing/aliases.rs` | 30343 | `8b44f60f1e3fa9df7c0f834dfa058e6b5b04024c47e5dfb5e65eb7cdb7d61d37` |
| M | `cli/tokens-core/src/scanner.rs` | 393407 | `9e6cc4ffc991c98e4e892acbc25b0f930cb91bf43161cb5a7551c8ba5d6b68a8` |
| M | `cli/tokens-core/src/sessions/codex.rs` | 229504 | `82f3140aed9b262cf3e06cb83798b2c446c3aa0878f058fd7a2cc80816daa6f4` |
| M | `cli/tokens-core/src/sessions/dsh.rs` | 64903 | `1b29ec2cb0dcce499ea5126372c5545926c293de38ff077e4021d7ebfee06c78` |
| M | `cli/tokens-core/src/sessions/mod.rs` | 26687 | `e95685d6a2cdf2049f6df7d8322915a5190aa70d3ccc2f414ac5ae7a4a6b98f0` |
| M | `cli/tokens-core/tests/inference_speed.rs` | 8279 | `5ba5313f5c5fde85904c9fc8e19cb3df46254159f023e34023c9cae6992b3ff6` |
| M | `cli/tokens-core/tests/junie.rs` | 5910 | `7bfe8df29e595d6d74220b1a0785342db359e475b3fa14bbb449699901c7ce8b` |
| M | `cli/tokens-core/tests/model_normalization.rs` | 3679 | `822743c7ecda127d59a7c88839aafeb7901372e1ae4ebab83cf6d7cf21c19a9a` |
| M | `cli/tokens-core/tests/qoder.rs` | 81930 | `8682c101041101e9d7fd1dc06f12a9310852a0551d386f14c1353d8831b1a2cd` |
| M | `cli/tokens-core/tests/trae_cli.rs` | 37750 | `c617537b7039dd23a578300708c86a29f2167bf294a828e1072e1c293e5a22cd` |

- **相对 `main` 删除文件（6 个）**：
  - `D cli/tokens-core/src/content_extractor.rs`
  - `D cli/tokens-core/src/model_alias.rs`
  - `D cli/tokens-core/src/opencode_model_name.rs`
  - `D cli/tokens-core/src/parser.rs`
  - `D cli/tokens-core/src/tui_signal.rs`
  - `D cli/tokens-core/src/wiki.rs`

## 状态事件

| at | from | to | reason | evidence |
|---|---|---|---|---|
| 2026-12-11T17:54:48+08:00 | planned | in-progress | agy：开始 PR 1（改良版 #161 CLI 死代码与依赖裁剪 + #165 publish-cli.yml Zig 0.13.0 缓存直装） | 基线 main@d0846a28；按已确认 v1.1.0 PRD 实施 |
| 2026-12-11T18:03:14+08:00 | in-progress | in-progress | agy：完成 PR 1 代码、CI 实现与本地全量验证 | clippy 0 警告；cargo test 2597 passed / 0 failed / 5 ignored（amp_sync 18/18、qoder 31/31、trae_cli 18/18）；release 输出 tokens 1.0.7；29 文件变更（含 task.md），未 commit/push |
| 2026-12-11T18:04:34+08:00 | in-progress | checking | agy：本地验证全绿，提交并推送分支进入 PR 审查与 CI 检查 | clippy 0 警告；cargo test 2,597 passed / 0 failed / 5 ignored（amp_sync 18/18、qoder 31/31、trae_cli 18/18）；release 构建输出 tokens 1.0.7 |
| 2026-12-11T18:20:51+08:00 | checking | in-progress | agy：开始 PR #37 第 1 轮 /ponytail-review 退回修复（补齐 5 组端到端测试、修复文档注释、补齐 Mode C 范围与 SHA-256 证据） | 审查基线 c5ce159768d2088d1e9481d7df85ae9add2e6315；2 项 Should fix + 1 项 Nice to have |
| 2026-12-11T18:26:42+08:00 | in-progress | in-progress | agy：完成 PR #37 第 1 轮 /ponytail-review 全部 3 项发现修复与全量本地验证 | clippy 0 警告；cargo test 2,607 passed / 0 failed / 5 ignored（含新迁回 5 组共 10 个 lib.rs 端到端测试、amp_sync 18/18、qoder 31/31、trae_cli 18/18）；release 输出 tokens 1.0.7；cargo doc -D broken-intra-doc-links 0 错误；22 现存变更文件真实 SHA-256 与 6 删除文件已落盘（task.md 自身不自引用） |
| 2026-12-11T18:26:42+08:00 | in-progress | checking | agy：全量本地验证与 Mode C 文件证据齐备，重新推进至 checking 并准备提交推送 | scope=[.github/workflows, ai/tasks, cli]；29 文件相对 main 变更已核验（22 文件 SHA-256 + task.md 自排除 + 6 删除文件）；clippy/test/release/rustdoc 全绿 |
| 2026-12-11T22:56:36+08:00 | checking | done | agy：PR #37 执行 B 方案单文件收尾（获用户授权选 B，以本机 macOS arm64 全量实测替代云端 CI / macOS 排队取消） | 父提交 e438a7dcce1c3d6cbf0815a51631d30dba67873b 已通过 /ponytail-review 第 2 轮（Verdict: Ship.，0 必改 / 0 应改）；CI run 48764042537（https://github.com/KunoLu/tokens/actions/runs/48764042537，attempt 1 & attempt 2）Web/Linux/Windows 与 Vercel 预览全绿，macOS（macos-latest）连续两次排队 15m01s 未获托管机分配被平台取消（runner_id: 0、steps: []，零代码失败）；获用户于 2026-12-11 明确授权（选 B）仅本次以本机 macOS arm64 全量实测（clippy -D warnings 0 警告、cargo test 2,607 passed / 0 failed / 5 ignored、cargo build --release 输出 tokens 1.0.7、cargo doc -D rustdoc::broken-intra-doc-links 0 错误）替代托管 CI / macOS 排队取消 |

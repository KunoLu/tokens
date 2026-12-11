---
schema_version: 1
id: 20261211-v110-pr1-cli-prune-ci
workflow_mode: default
mode_source: default
mode_note: 按用户确认的 v1.1.0 PRD 执行 PR 1，单 PR；不合并、不部署。
status: "checking"
branch: sync/v1.1.0-pr1-cli-prune-ci
created_at: "2026-12-11T17:54:48+08:00"
updated_at: "2026-12-11T18:04:34+08:00"
completed_at: null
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
- `cargo test --manifest-path cli/Cargo.toml`：全绿，共 **2,597 passed / 0 failed / 5 ignored**（其中 `tokens-cli` 单元测试 287 passed + 1 ignored、`amp_sync` **18/18**、`tokens-core` 单元测试 2,179 passed + 2 ignored、`anthropic_catalog` 2 ignored、`qoder` **31/31**、`trae_cli` **18/18**，其余集成测试均全绿；5 个 ignored 不计入通过）。
- `cargo build --release --manifest-path cli/Cargo.toml -p tokens-cli && cli/target/release/tokens --version`：构建通过，输出 `tokens 1.0.7`（版本号保持不变）。
- 边界复核：未触碰 PR 2–PR 5 代码与 `web/`；当前已推进至 `checking`，随本次提交推送分支，即将创建 PR、运行 `/ponytail-review` 与等待 CI。

## 状态事件

| at | from | to | reason | evidence |
|---|---|---|---|---|
| 2026-12-11T17:54:48+08:00 | planned | in-progress | agy：开始 PR 1（改良版 #161 CLI 死代码与依赖裁剪 + #165 publish-cli.yml Zig 0.13.0 缓存直装） | 基线 main@d0846a28；按已确认 v1.1.0 PRD 实施 |
| 2026-12-11T18:03:14+08:00 | in-progress | in-progress | agy：完成 PR 1 代码、CI 实现与本地全量验证 | clippy 0 警告；cargo test 2597 passed / 0 failed / 5 ignored（amp_sync 18/18、qoder 31/31、trae_cli 18/18）；release 输出 tokens 1.0.7；29 文件变更（含 task.md），未 commit/push |
| 2026-12-11T18:04:34+08:00 | in-progress | checking | agy：本地验证全绿，提交并推送分支进入 PR 审查与 CI 检查 | clippy 0 警告；cargo test 2,597 passed / 0 failed / 5 ignored（amp_sync 18/18、qoder 31/31、trae_cli 18/18）；release 构建输出 tokens 1.0.7 |

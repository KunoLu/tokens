---
schema_version: 1
id: 20261212-v110-pr3-sources-crossplat-308
workflow_mode: default
mode_source: default
mode_note: 按用户确认的 v1.1.0 PRD 执行 PR 3，单 PR；严禁 B 方案 done 收尾、严禁合并/推送 main、严禁修改 ai/tasks/index.md、严禁改动版本号 1.0.7。
status: "done"
branch: sync/v1.1.0-pr3-sources-crossplat-308
sync_scope:
  - "ai/tasks"
  - "cli"
  - "packages/cli"
  - "web"
created_at: "2026-12-12T00:09:27+08:00"
updated_at: "2026-12-12T00:57:53+08:00"
completed_at: "2026-12-12T00:57:53+08:00"
---
# PR 3：安全数据源 + 跨平台 CLI 修复 + API 308 重定向（v1.1.0）

基线 `b56a39bfadfb3c8a6d4a7a7388a461bdab8fdd98`（`main@b56a39bf`）。本任务仅实施 `KunoLu/tokens v1.1.0` 的 PR 3：

- 上游 `#155`（`3e04d008` + `44e52d2a` / merge `223cea1b`）：旧版 TRAE CLI v1 / CoCo `traces.jsonl`（Jaeger span）流式叶子节点去重解析（含 start-anchored timestamps 修复），跳过大字段并排除 `events.jsonl` 防重；完整保留本仓 `v1.0.7` 的 `token_count` 优先策略、`RolloutCopies` 归并、`.jsonl.zst` 损坏帧拒绝逻辑及全部 18 项既有集成测试（`rollout_id` 对 `traces.jsonl` 提前返回 `None` 避免误分组）；**缓存版本说明**：本仓 `v1.0.7`（`8ecf75ae`）本地加固已将 `TRAE_CLI_PARSER_OFFSET` 由 `0` 升至 `3`（`v1.0.7` 发布为 `21+3=24`，PR 2 后 `main@b56a39bf` 已为 `22+3=25`），为防止版本号回退（若按上游字面改为 `1` 会倒退为 `23` 并低于 `v1.0.7` 的 `24`），本 PR 将 `TRAE_CLI_PARSER_OFFSET` 单调递增 `3 -> 4`，使 `ClientId::Codex == 22`、`ClientId::TraeCli == 26`；绝不修改 `README.md`。
- 上游 `#162`（`86ed911d` + `0958a3e8` / merge `e3c61215`）：Devin Cloud 统计与本地会话精确去重（CLI 侧），新增 `tokens devin-cloud login|logout|status|sync`，注册 `ClientId::DevinCloud = 57`（`ClientId::COUNT = 58`，`submit_default: false`），凭据经 `atomic_write_secret` 以 `0600` 写入自有 `devin-cloud-cache/credentials.json`（`rpassword` 隐藏输入或 `DEVIN_API_KEY` 注入，不接受 `--key`），缓存绑定 `SHA-256(api_key + sorted user_ids)`，与本地 `devin-cli`/`devin-desktop` 按精确 `session_id` 本地优先去重，零新增 Cargo 依赖；Web 端核对与 PR 2 已注册目录完全一致，未重复改动。
- 上游 `#168`（`f0f9e7e4`）：`packages/cli/src/index.ts` 在 `process.platform === "win32" && binary.length >= 260` 时通过 `toNamespacedPath(binary)` 转为 `\\?\` 扩展路径后启动；`cli/tokens-cli/src/commands/import.rs` 新增 `read_export` 支持 UTF-8 / UTF-8 BOM / UTF-16 LE BOM / UTF-16 BE BOM 并拒绝奇数截断、孤立代理项与非法 UTF-8；同步更新 `main.rs` 与 `locales/{en,ja,zh-CN}/cli.json` 的 `import --format` 帮助文案（同时列出 `clawdboard` 与 `ccusage`）。
- 上游 `#174` Part A（`d32f5617` 局部）：仅修复 `cli/tokens-cli/locales/{en,ja,zh-CN}/top.json` 中 `top.cursor.sessionExpired` 的 `'bunx tokens@latest cursor login'` 为 `'tokens cursor login'`；绝不触碰文档与 `README.md`。
- 上游 `#167`（`5cdd6199` 局部）：新增 `web/src/lib/canonicalUrl.ts` 与 `web/src/lib/canonicalUrl.test.ts`，接入 `web/src/lib/publicProfileData.ts` 与 `web/src/app/api/embed/[username]/svg/route.ts`（不创建或触碰 `getWrappedData.ts`，不触碰 `web/src/middleware.ts` 同名局部函数）。

未完整调用 `grill-with-docs` 的原因：用户已确认 `v1.1.0` PRD，PR 3 五项范围、保护红线与验收标准均明确；针对 `TRAE_CLI_PARSER_OFFSET` 当前基线已为 `3`（`TraeCli == 25`）的事实差异已向用户提问，用户跳过后按真实代码单调递增原则采用 `3 -> 4`（`TraeCli == 26`）并如实记录。

## 验收要点

- **#155 红线**：完整保留本仓 `v1.0.7` `token_count` 优先与 `.jsonl.zst` 损坏帧拒绝逻辑及全部既有 `trae_cli` 单测；`ClientId::Codex == 22`、`TRAE_CLI_PARSER_OFFSET == 4`、`ClientId::TraeCli == 26`（避免从 `v1.0.7` 的 `24` / `main` 的 `25` 倒退至 `23`）；不修改 `README.md`。
- **#162 红线**：默认 `submit_default: false`，无新增 Cargo 依赖（`cli/Cargo.toml`、`cli/tokens-cli/Cargo.toml`、`cli/tokens-core/Cargo.toml`、`cli/Cargo.lock` 保持干净），仅读写自有 `devin-cloud-cache/credentials.json`（`0600`），与本地 `devin-cli`/`devin-desktop` 按精确 `session_id` 本地优先去重。
- **#168 红线**：`packages/cli/src/index.ts` 仅 `win32 && binary.length >= 260` 时使用 `toNamespacedPath`；`read_export` 通过 `reads_export_in_supported_encodings` 与 `rejects_invalid_export_encoding`。
- **#174 Part A 红线**：仅改 3 个 `top.json`；全局静态扫描 `rg -n "bunx tokens@latest|npx tokens@latest" cli/ web/ README*` 命中数为 `0`。
- **#167 红线**：仅新增 `canonicalUrl.ts` / `canonicalUrl.test.ts` 并接入 `publicProfileData.ts` 与 `embed/[username]/svg/route.ts`；不触碰 `middleware.ts` 与 `getWrappedData.ts`。
- **范围边界**：版本号保持 `1.0.7`；不触碰 `ai/tasks/index.md`、PR 4（Wrapped）或 PR 5（文档/升版）。

## 本地验证结果

### CLI
- `cargo clippy --manifest-path cli/Cargo.toml --all-targets -- -D warnings`：通过，0 警告、0 错误。
- `cargo test --manifest-path cli/Cargo.toml`：全绿，19 个测试套共 **2,640 passed / 0 failed / 5 ignored**（其中 `tokens-cli` 单元测试 295 passed + 1 ignored、`amp_sync` 18/18、`tokens-core` 单元测试 2,207 passed + 2 ignored、`anthropic_catalog` 2 ignored、`devin_cloud` 4/4、`trae_cli` 19/19、`qoder` 31/31、`hermes` 25/25、`inference_speed` 5/5、`opencode_claude_agent` 1/1，其余集成测试与 doctests 全绿；5 个 ignored 不计入通过）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-cli -- reads_export_in_supported_encodings rejects_invalid_export_encoding`：通过，**2 passed / 0 failed**（各 1/1）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core parser_version`：通过，**23 passed / 0 failed**（核实 `ClientId::Codex == 22`、`TRAE_CLI_PARSER_OFFSET == 4`、`ClientId::TraeCli == 26`、`ClientId::DevinCloud == 1`）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core --test trae_cli`：通过，**19 passed / 0 failed**（含 18 项既有 `v1.0.7` 测试 + 1 项新增 `legacy_coco_traces_are_discovered_and_counted_under_trae_cli`）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core --test devin_cloud`：通过，**4 passed / 0 failed**（含新增热缓存回归测试 `devin_cloud_warm_persistent_cache_respects_credential_scope_changes`）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-cli devin_cloud`：通过，**6 passed / 0 failed**。
- `cargo build --release --manifest-path cli/Cargo.toml -p tokens-cli && cli/target/release/tokens --version`：构建通过，输出 **`tokens 1.0.7`**（版本号未变动）。
- `RUSTDOCFLAGS="-D rustdoc::broken-intra-doc-links" cargo doc --manifest-path cli/Cargo.toml --no-deps`：通过，0 断链错误。
- `cd packages/cli && tsc --noEmit`：通过，0 错误。

### Web
- `cd web && bun run lint`：通过，0 errors（1 条既有 `docs/page.tsx:354` `no-img-element` warning，非本 PR 引入）。
- `cd web && bun run typecheck`：通过，0 errors。
- `cd web && bun test`：全绿，**192 pass / 0 fail**（23 个测试文件，5,669 expect() calls；含 `src/lib/canonicalUrl.test.ts` 3 pass / 0 fail）。
- `cd web && bun run test:node`：全绿，**2 pass / 0 fail**。
- `cd web && env -u DATABASE_URL bun run build`：通过（Compiled in 2.9s，TypeScript 3.7s，43/43 静态页生成）。

### 静态红线扫描
- `rg -n "bunx tokens@latest|npx tokens@latest" cli/ web/ README*`：命中数 **`0`**。

## Mode C 核对范围与变更文件证据

- **核对方式**：Mode C（`workflow_mode: default`，声明目录范围 + 相对 `main@b56a39bf` 的全部变更文件清单及真实字节数与 SHA-256；`ai/tasks/20261212-v110-pr3-sources-crossplat-308/task.md` 自身无法自包含自身哈希，不参与自引用哈希）。
- **声明目录范围（`sync_scope`）**：`ai/tasks`、`cli`、`packages/cli`、`web`（严格不触碰 `ai/tasks/index.md`、`README*`、`Cargo.toml`/`Cargo.lock`、`web/src/middleware.ts`、版本号 `1.0.7`、PR 4 或 PR 5）。
- **相对 `main` 现存新增/修改文件（共 24 个，其中 23 个附真实 SHA-256，`task.md` 自身排除；删除文件 0 个）**：

| 状态 | 路径 | 字节数 | SHA-256 |
|---|---|---:|---|
| A | `ai/tasks/20261212-v110-pr3-sources-crossplat-308/task.md` | — | self-excluded（任务记录文件自身不自引用） |
| M | `cli/tokens-cli/locales/en/cli.json` | 28849 | `dbb5ee605bed81da4b611fb69a02fcff5aaa8ad24e108043831f0949c11151be` |
| M | `cli/tokens-cli/locales/en/top.json` | 28497 | `5b4a287894fbc0050ad7cc543a6868d4ffeabdec2e16b8f5ad3e6c818b39d14b` |
| M | `cli/tokens-cli/locales/ja/cli.json` | 36743 | `cdf814e267e65229c6778a9590a61da9c5df9a91d54cb1632623c473790eaf38` |
| M | `cli/tokens-cli/locales/ja/top.json` | 36746 | `4a2075f95327384f72c1feefc88d81d6c68eb08b5054ad47affdc46ddb4848de` |
| M | `cli/tokens-cli/locales/zh-CN/cli.json` | 28641 | `9215e0393d2f6df2f4c69d01f41c6874aa0f618ef24bafb0d54ab340dfad8507` |
| M | `cli/tokens-cli/locales/zh-CN/top.json` | 27754 | `867c560967bccb21741d04e52494ce1b94c59f10255a380d0d11d1bde7fed167` |
| M | `cli/tokens-cli/src/commands/import.rs` | 89508 | `e3dd02d954815eb7c465ba6a49259e778249f99b727995ad629de5d8071b204d` |
| A | `cli/tokens-cli/src/devin_cloud.rs` | 26580 | `86c381e1c1886147190b7b938e56bf6eb07ed60a14cfe3e9cf638b6a55157526` |
| M | `cli/tokens-cli/src/main.rs` | 164848 | `b6795547b98110777f5f493d1120cc86114f0b355dc5f787281b47f6131581e5` |
| M | `cli/tokens-core/src/clients.rs` | 92423 | `3761d0380a7f02bc3d4636bee0ec926c2db11c7c9b8c6beb79aaabc96c9b3044` |
| M | `cli/tokens-core/src/lib.rs` | 611738 | `d86075c85d62fc83a74b18304e463fa8b42f2d871ecb88a4a6900aff6fab2e61` |
| M | `cli/tokens-core/src/message_cache.rs` | 333233 | `b50fee474b785fa93e819bff84a535a687b0aa80d522be84a5fc9f310903eaaf` |
| M | `cli/tokens-core/src/scanner.rs` | 399746 | `85b954022243cf7bf7d0b4cbb874f0bf556046ee4f80b1a05ce6b0d7b1af36e9` |
| A | `cli/tokens-core/src/sessions/devin_cloud.rs` | 13251 | `90c49f781893ac48dd923890f7caf6003edc062710401cefcd1925ae6873e2c5` |
| M | `cli/tokens-core/src/sessions/mod.rs` | 26708 | `8b9993492fad258e7e25abe56c895339014537939df4e80c4d86b391923c5701` |
| M | `cli/tokens-core/src/sessions/trae_cli.rs` | 65290 | `e5d7a4288e97976ff2a6abbcade363e5924bed4e15a7172b31ec6c05a5a7cb66` |
| A | `cli/tokens-core/tests/devin_cloud.rs` | 14317 | `5c5c69eac7fac1451f4d214fcb9f5184a1187519a22c1c4dc281bfdc1a0aafb9` |
| M | `cli/tokens-core/tests/trae_cli.rs` | 42121 | `3b6d04def86d7303cd74b7fc0e5ac357a876da0596e3413d174a1c100aefa762` |
| M | `packages/cli/src/index.ts` | 8204 | `3682131027a95e16c8b4b635bddf920269eb9a1477afebf659673f6d22c3bf73` |
| M | `web/src/app/api/embed/[username]/svg/route.ts` | 10444 | `951664c80a25c199239cc5e9f824cc03a10edd1b7c667865ce6beab15d1cdebe` |
| A | `web/src/lib/canonicalUrl.test.ts` | 1266 | `d917059fc5c0d1b4a929a5c504236c53e79acdd03380d0705d96ee59986a2444` |
| A | `web/src/lib/canonicalUrl.ts` | 1015 | `b450ed42206db0426493ecbe31fd5bd52a7f6e4a9f0f0e8938a55909abc2a5c7` |
| M | `web/src/lib/publicProfileData.ts` | 26849 | `4cd3b7715a71af869f56db655151e06f2b6582a0cf8e19dff92363517599e146` |

## 状态事件

| at | from | to | reason | evidence |
|---|---|---|---|---|
| 2026-12-12T00:09:27+08:00 | planned | in-progress | agy：开始 PR 3（#155 + #162 + #168 + #174 Part A + #167） | 基线 main@b56a39bfadfb3c8a6d4a7a7388a461bdab8fdd98；已切出分支 sync/v1.1.0-pr3-sources-crossplat-308；按已确认 v1.1.0 PRD 实施 |
| 2026-12-12T00:19:46+08:00 | in-progress | in-progress | agy：完成 PR 3 全部 5 项上游合入、本地红线适配与 CLI/Web 全量本地验证 | clippy 0 警告；cargo test 2,639 passed / 0 failed / 5 ignored（import encoding 2/2、parser_version 23/23 含 Codex=22 与 TraeCli=26、trae_cli 19/19、devin_cloud 3/3、tokens-cli devin_cloud 6/6）；release 输出 tokens 1.0.7；rustdoc 0 断链；packages/cli tsc 0 错误；web lint/typecheck/bun test (192 pass, canonicalUrl 3/3)/test:node (2 pass)/offline build (43/43) 全绿；静态红线 rg 0 命中 |
| 2026-12-12T00:19:46+08:00 | in-progress | checking | agy：全量本地验证与 Mode C 文件证据齐备，推进至 checking 并提交推送创建 PR | scope=[ai/tasks, cli, packages/cli, web]；24 文件相对 main 变更已核验（23 文件真实 SHA-256 + task.md 自排除）；零越界（Cargo.toml/Cargo.lock/README/middleware.ts/index.md/版本号 1.0.7 全未改动），待独立会话审查与 CI 检查 |
| 2026-12-12T00:37:31+08:00 | checking | checking | agy：修复 `/ponytail-review` R1 Must fix #1（`devin-cloud` 热缓存跳过凭据指纹校验），新增热缓存回归测试并完成全量重测 | 在 `cli/tokens-core/src/lib.rs` 调用 `load_or_parse_source` 前增加 `sessions::devin_cloud::usage_cache_is_eligible(path)` 过滤（确认 `parse_all_messages_streaming` 为唯一读取入口无遗漏）；`cli/tokens-core/tests/devin_cloud.rs` 新增 `devin_cloud_warm_persistent_cache_respects_credential_scope_changes`（先复现失败后转绿，覆盖切换 API key、增加 `--user` 过滤、切换 `DEVIN_API_KEY` 与恢复原凭据）；全量重测通过：clippy 0 警告、cargo test 19 套件 2,640 passed / 0 failed / 5 ignored（import encoding 2/2、parser_version 23/23 含 Codex=22/TraeCli=26、trae_cli 19/19、devin_cloud 4/4、tokens-cli devin_cloud 6/6）、release 输出 tokens 1.0.7、rustdoc 0 断链、packages/cli tsc 0 错误、web lint/typecheck/bun test (192 pass)/test:node (2 pass)/offline build (43/43) 全绿、rg 红线 0 命中；23 个非自引用文件字节数与 SHA-256 100% 重算核验一致 |
| 2026-12-12T00:57:53+08:00 | checking | done | agy：PR #39（PR 3）B 方案单文件收尾，审查与验证通过后关闭任务 | 父提交 `ee18a595f3b6db65b780114dea713620829e6c9b` 已通过 `/ponytail-review` 第 2 轮（`Looks good. Ship.` / `Verdict: Ship.`，0 必改 / 0 应改 / 0 建议；第 1 轮发现的 Devin Cloud 热缓存凭据校验绕过已修复并补齐回归测试）；GitHub Actions CI run `48827908523`（https://github.com/KunoLu/tokens/actions/runs/48827908523）：`CI / Web`（`1m01s`）、`CI / Linux`（`3m01s`）、`CI / Windows`（`5m39s`）与 Vercel / Vercel Preview Comments 全部绿灯；`CI / macOS`（Job `150134087306`）排队 `15m00s`（北京时间 `00:42:07`–`00:57:07`）未获托管机分配被平台取消（`runner_id: 0`、`steps: []`，零代码失败）；按用户于 2026-12-11 明确授权的选项 C（适用于 v1.1.0 PR 2–PR 5）以本机 macOS arm64 全量实测（CLI `clippy -D warnings` 0 警告、`cargo test` 2,640 passed / 0 failed / 5 ignored、`import` 编码 2/2、`parser_version` 23/23 含 `Codex=22`/`TraeCli=26`、`trae_cli` 19/19、`devin_cloud` 4/4、`tokens-cli devin_cloud` 6/6、`cargo build --release` 输出 `tokens 1.0.7`、`cargo doc -D rustdoc::broken-intra-doc-links` 0 错误、`packages/cli` `tsc --noEmit` 0 错误；Web `lint` / `typecheck` / `bun test` 192 pass / `test:node` 2 pass / `env -u DATABASE_URL bun run build` 43/43 静态页全绿；静态红线 `rg` 0 命中）替代托管 `CI / macOS` 排队取消 |

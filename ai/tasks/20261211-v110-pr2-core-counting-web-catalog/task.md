---
schema_version: 1
id: 20261211-v110-pr2-core-counting-web-catalog
workflow_mode: default
mode_source: default
mode_note: 按用户确认的 v1.1.0 PRD 执行 PR 2，单 PR；严禁 B 方案 done 收尾、严禁合并/推送 main、严禁修改 ai/tasks/index.md、严禁改动版本号 1.0.7。
status: "done"
branch: sync/v1.1.0-pr2-core-counting-web-catalog
sync_scope:
  - "ai/tasks"
  - "cli"
  - "web"
created_at: "2026-12-11T23:09:49+08:00"
updated_at: "2026-12-11T23:56:29+08:00"
completed_at: "2026-12-11T23:56:29+08:00"
---
# PR 2：核心计数/速度纠偏 + Web 全量客户端目录兼容（v1.1.0）

基线 `2be24a8a090568bf10ff2634ba23f0dd8c8504a0`（`main@2be24a8a`）。本任务仅实施 `KunoLu/tokens v1.1.0` 的 PR 2：

- 上游 `#158`（`d31abdea` / `e79d9a55`）：Antigravity protobuf 用量字段解码修复（`#2` input、`#3` total_output、`#4` cache_write、`#10` 缺失回退 `#3 - #9`，不再将 `#1` 模型枚举计入 input），精准合入本仓 `scan_antigravity_conversation_db` 并递增 `ClientId::Antigravity` / `ClientId::AntigravityCli` 缓存版本至 `2`；执行**硬红线 1A** 将 `is_rejected_generation` 豁免字段由 `[5, 9, 10]` 扩展至 `[2, 3, 4, 5, 9, 10]` 并补齐单测；CLI 与 Web `antigravity` / `antigravity-cli` revision 同步升至 `2`。
- 上游 `#159`（`b58c4e17` / `261287bb`）：WorkBuddy 复制会话联合键去重（provider message ID + event ID + 时间戳，通过并查集消除扫描顺序依赖），局部更新 `SHARED_PARSER_FAMILIES` 中 WorkBuddy 偏移量 `0 -> 1`；保持 `submit_parser_revision = 1`。
- 上游 `#164`（`aa9ded01` / `9cb9a0ff`）：OpenCode `claude-agent` 与本地 `~/.claude/projects` 去重（优先保留本地完整 Claude 记录，支持 `native.sessionID` 跨代映射及 ±10 分钟精确 token 兜底，保留 >30 天已清理会话的 OpenCode 兜底），补齐 `cli/tokens-core/tests/opencode_claude_agent.rs`；CLI 与 Web `opencode` revision 同步升至 `2`。
- 上游 `#171`（`01354225`）：Codex 首轮对话保留 `selected_speed`（`CodexParseState` 新增 `#[serde(default)] pub pending_turn_settings: bool`，下条非空行经 `std::mem::take` 清零，保留 `repeated_turn_context` 保护 `compacted` 重放）；执行**硬红线 1B** 将本仓 `ClientId::Codex` 缓存版本由 `21` 单调递增至 `22`（同步更新 `Codex` 与派生 `TraeCli` 断言），Web `codex` revision 保持 `4`。
- Web 全量客户端目录兼容注册（57 -> 60，仅 Web 侧，参考 `3b08dc57`、`b23b1bf9`、`e3c61215`）：在 `constants.ts`、`types.ts`、`submission.test.ts` 注册 `artex`（`#126A9B`）、`factory-cloud`（`#1F1D1C`）、`devin-cloud`（`#334155`），零 CLI 采集器代码改动，零紫色 UI 主题改动。

未完整调用 `grill-with-docs` 的原因：用户已确认 `v1.1.0` PRD，PR 2 范围、红线 1A/1B 与验收标准均明确。

## 验收要点

- **红线 1A**：`cli/tokens-core/src/sessions/antigravity_cli.rs` 中 `is_rejected_generation` 豁免字段为 `[2, 3, 4, 5, 9, 10]`，新增单测 `error_row_without_response_id_or_field_10_still_counts_fallback_output_and_cache_write` 覆盖「`#10` 缺失回退 `#3` 且同时包含 `#5` 错误文本」场景；CLI 与 Web `antigravity` / `antigravity-cli` revision 同为 `2`。
- **红线 1B**：`cli/tokens-core/src/message_cache.rs` 中 `ClientId::Codex` 本地缓存版本确为 **`22`**（由 `21` 递增），同步更新 `Codex` 及派生 `TraeCli` 断言；Web `codex` revision 保持 `4`。
- **范围边界**：版本号保持 `1.0.7`；不触碰 `ai/tasks/index.md`、PR 3/4/5 或任何 `artex` / `factory-cloud` / `devin-cloud` CLI 采集器代码；Web 客户端总数由 57 增至 60。

## 本地验证结果

### CLI
- `cargo clippy --manifest-path cli/Cargo.toml --all-targets -- -D warnings`：通过，0 警告、0 错误。
- `cargo test --manifest-path cli/Cargo.toml`：全绿，18 个测试套共 **2,616 passed / 0 failed / 5 ignored**（其中 `tokens-cli` 单元测试 287 passed + 1 ignored、`amp_sync` 18/18、`tokens-core` 单元测试 2,196 passed + 2 ignored、`anthropic_catalog` 2 ignored、`inference_speed` 5/5、`opencode_claude_agent` 1/1、`qoder` 31/31、`trae_cli` 18/18，其余集成测试全绿；5 个 ignored 不计入通过）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core --test inference_speed`：通过，**5 passed / 0 failed**（含 `codex_startup_checkpoint_attributes_the_first_turn` 与 `compacted` 场景）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core parser_version`：通过，**23 passed / 0 failed**（确认 `ClientId::Codex == 22`、`TraeCli == 22 + TRAE_CLI_PARSER_OFFSET`、`Antigravity == 2`、`AntigravityCli == 2`）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core antigravity`：通过，**75 passed / 0 failed**（含红线 1A 回归单测与 `antigravity.rs` 同步夹具）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core tencent_buddy`：通过，**8 passed / 0 failed**（连同 `lib.rs` 中 3 项新增 WorkBuddy 复制会话去重测试全绿）。
- `cargo test --manifest-path cli/Cargo.toml -p tokens-core --test opencode_claude_agent`：通过，**1 passed / 0 failed**。
- `cargo build --release --manifest-path cli/Cargo.toml -p tokens-cli && cli/target/release/tokens --version`：构建通过，输出 **`tokens 1.0.7`**（版本号未变动）。
- `RUSTDOCFLAGS="-D rustdoc::broken-intra-doc-links" cargo doc --manifest-path cli/Cargo.toml --no-deps`：通过，0 断链错误。

### Web
- `cd web && bun run lint && bun run typecheck && bun test && bun run test:node`：
  - `bun run lint`：通过，0 errors（1 条既有 `docs/page.tsx:354` `no-img-element` warning，非本 PR 引入）。
  - `bun run typecheck`：通过，0 errors。
  - `bun test`：全绿，**189 pass / 0 fail**（22 个测试文件，5,666 expect() calls；含 60 客户端目录、品牌色与 revision 矩阵测试）。
  - `bun run test:node`：全绿，**2 pass / 0 fail**。
- `cd web && env -u DATABASE_URL bun run build`：通过（Compiled in 2.5s，TypeScript 3.6s，43/43 静态页生成）。

## Mode C 核对范围与变更文件证据

- **核对方式**：Mode C（`workflow_mode: default`，声明目录范围 + 相对 `main@2be24a8a` 的全部变更文件清单及真实字节数与 SHA-256；`ai/tasks/20261211-v110-pr2-core-counting-web-catalog/task.md` 自身无法自包含自身哈希，不参与自引用哈希）。
- **声明目录范围（`sync_scope`）**：`ai/tasks`、`cli`、`web`（严格不触碰 `ai/tasks/index.md`、版本号 `1.0.7`、PR 3–PR 5 或任何 `artex`/`factory-cloud`/`devin-cloud` CLI 采集器代码）。
- **相对 `main` 现存新增/修改文件（共 16 个，其中 15 个附真实 SHA-256，`task.md` 自身排除；删除文件 0 个）**：

| 状态 | 路径 | 字节数 | SHA-256 |
|---|---|---:|---|
| A | `ai/tasks/20261211-v110-pr2-core-counting-web-catalog/task.md` | — | self-excluded（任务记录文件自身不自引用） |
| M | `cli/tokens-cli/src/main.rs` | 159225 | `964ea716beee18f7328a31beadf183eb4535c78e46d66d725b1a0bcc0fbc4cf3` |
| M | `cli/tokens-core/src/lib.rs` | 609592 | `b34cbdae5d3012a66c8a0053c7846de6b91aa94744671726c4d111d582351fce` |
| M | `cli/tokens-core/src/message_cache.rs` | 332973 | `5d359f9df5d09f3dff0e844e5e891f0f729dab13959cfa55e3e155c3f89c13e9` |
| M | `cli/tokens-core/src/scanner.rs` | 393825 | `68dbda954845cf71d15ed65b75c2504f940367640b5ee845269f1fbc8a8febd9` |
| M | `cli/tokens-core/src/sessions/antigravity.rs` | 23408 | `f61ebaae5413be479d209537ea59e706949d510ccdfcc169f387f2f951a2feb9` |
| M | `cli/tokens-core/src/sessions/antigravity_cli.rs` | 134096 | `5bc4f6ec6d9aee90407f09072bbc6396536508c0b9289cf8be4cba1481bc7385` |
| M | `cli/tokens-core/src/sessions/codex.rs` | 231797 | `dbb358207d77e6fc20ce5e2fa57f3d9d2963bd6b990a1263aa98ba0b910acfcd` |
| M | `cli/tokens-core/src/sessions/opencode.rs` | 108995 | `1302711b7cd5bc8ab1d405acc5cb560123dbca0a935de671fdcdbc4ebd116bf1` |
| M | `cli/tokens-core/src/sessions/tencent_buddy.rs` | 28529 | `8adadabaaf583329d5efebb986ebf029f625782817670b91f00f5b35de82af12` |
| M | `cli/tokens-core/tests/inference_speed.rs` | 9889 | `4cf495e65d2dea60507f9d17b008d860de345a7a486640df7da50561e06115a2` |
| A | `cli/tokens-core/tests/opencode_claude_agent.rs` | 10504 | `c45f248dc461c4b571814d17c0836d8949b451fb161fd0028bcc596f1de3d74d` |
| M | `web/src/lib/constants.ts` | 9342 | `91404fb1ab670bc4235a01c899a562043a53af8e7340a28702bc08aed0837e81` |
| M | `web/src/lib/types.ts` | 3737 | `c219914801a8b51104a84c98f0201111ace3135e29a95a5c4221b7c9c5e27e59` |
| M | `web/src/lib/validation/submission.test.ts` | 8533 | `ae65b466c900890950b78360555ac3b0caf3ab4f4c5375e6b4e72a4f70132427` |
| M | `web/src/lib/validation/submission.ts` | 35977 | `ecc7c06dceb5b11937dfc2d702dfedbd200e58077302bf2842e9115d76497091` |

## 状态事件

| at | from | to | reason | evidence |
|---|---|---|---|---|
| 2026-12-11T23:09:49+08:00 | planned | in-progress | agy：开始 PR 2（#158 + #159 + #164 + #171 + Web 全量客户端目录兼容 57->60） | 基线 main@2be24a8a090568bf10ff2634ba23f0dd8c8504a0；已切出分支 sync/v1.1.0-pr2-core-counting-web-catalog；按已确认 v1.1.0 PRD 实施 |
| 2026-12-11T23:21:12+08:00 | in-progress | in-progress | agy：完成 PR 2 全部 5 项上游合入、红线 1A/1B 适配与 CLI/Web 全量本地验证 | clippy 0 警告；cargo test 2,616 passed / 0 failed / 5 ignored（inference_speed 5/5、parser_version 23/23、antigravity 75/75、tencent_buddy 8/8、opencode_claude_agent 1/1）；release 输出 tokens 1.0.7；rustdoc 0 断链；web lint/typecheck/bun test (189 pass)/test:node (2 pass)/offline build (43/43) 全绿 |
| 2026-12-11T23:21:12+08:00 | in-progress | checking | agy：全量本地验证与 Mode C 文件证据齐备，推进至 checking 并提交推送创建 PR | scope=[ai/tasks, cli, web]；16 文件相对 main 变更已核验（15 文件真实 SHA-256 + task.md 自排除）；红线 1A（is_rejected_generation [2,3,4,5,9,10]）与红线 1B（ClientId::Codex=22）已锁死；零越界，待独立会话审查与 CI 检查 |
| 2026-12-11T23:56:29+08:00 | checking | done | agy：PR #38（PR 2）执行 B 方案单文件收尾（获用户授权选 C，以本机 macOS arm64 全量实测替代云端 CI / macOS 排队取消） | 父提交 62a7d35aa81637aee90efa791fd8d72076081cb4 已通过 /ponytail-review 第 1 轮（Verdict: Ship.，0 必改 / 0 应改 / 0 建议）；CI run 48813079810（https://github.com/KunoLu/tokens/actions/runs/48813079810）Web/Linux/Windows 与 Vercel 预览全部绿灯，macOS（macos-latest）排队 15m01s 未获托管机分配被平台取消（runner_id: 0、steps: []，零代码失败）；获用户于 2026-12-11 明确授权（选 C，适用于 v1.1.0 PR 2–PR 5）以本机 macOS arm64 全量实测（CLI clippy -D warnings 0 警告、cargo test 2,616 passed / 0 failed / 5 ignored、cargo build --release 输出 tokens 1.0.7、cargo doc -D rustdoc::broken-intra-doc-links 0 错误；Web lint / typecheck / bun test 189 pass / test:node 2 pass / env -u DATABASE_URL bun run build 43/43 静态页全绿）替代托管 CI / macOS 排队取消 |

---
schema_version: 1
id: 20261212-v110-pr5-release-docs-version
workflow_mode: default
mode_source: default
mode_note: 按用户确认的 v1.1.0 PRD 执行 PR 5（自托管双语 CLI 升级指引 + 统一升版 1.1.0 + 双语 Changelog 与 Release Notes 草稿）；严禁合并 PR、严禁打 v1.1.0 tag、严禁推送 main、严禁改动 agent-dotfiles、严禁改动 ai/tasks/index.md、严禁改动历史 v1.0.5 及更早版本发布说明、严禁推进 task.md 到 done。
status: "done"
branch: sync/v1.1.0-pr5-release-docs-version
sync_scope:
  - "ai/tasks"
  - "cli"
  - "docs/deploy"
  - "packages"
  - "web"
  - "CHANGELOG.md"
  - "CHANGELOG.zh.md"
  - "README.md"
  - "README_zh.md"
created_at: "2026-12-12T02:24:34+08:00"
updated_at: "2026-12-12T02:49:27+08:00"
completed_at: "2026-12-12T02:49:27+08:00"
---
# PR 5：自托管双语 CLI 升级指引 + 统一升版 `1.1.0` + 双语 Changelog 与 Release Notes 草稿

基线 `93a87a5bbb8169c317cd1e58936d5a73c0020aaf`（`main@93a87a5b`）。本任务实施 `KunoLu/tokens v1.1.0` 最后一棒 PR 5：

1. **新增本仓自托管双语 CLI 升级指引**（独立编写，未照搬上游 `#174` 原文）：
   - 同步更新 `web/src/app/(main)/docs/page.tsx`、`web/src/lib/i18n/messages/docs/{en,zh-CN,ja}.ts`、`docs/deploy/tokens-cli-usage.md`、`docs/deploy/tokens-cli-usage.en.md`、`README.md`、`README_zh.md`。
   - **macOS**：`brew upgrade owo-network/brew/tokens`；明确提醒不要启动或重启常驻后台服务（避免绕过 shell alias 中的 `TOKENS_API_URL` 误报上游）；全程零 `brew services` 字面量（同步清理 `docs/page.tsx` 注释与 `tokens-cli-usage*.md` 中原有字面量）。
   - **Linux**：`curl -fsSL https://<站点>/install.sh | TOKENS_NO_SERVICE=1 sh`（`/docs` 动态使用 `SITE_URL`），保留原有指向本站的 systemd drop-in，若此前已通过 `enable-tokens-service.sh` 启用常驻服务，升级后执行 `systemctl --user restart tokens`；零 `tokens.ci`。
   - **Windows**：`npm i -g tokens-cli@latest`（原有 PowerShell `$PROFILE` function 自动生效，无需重跑 `pre-install-tokens.ps1`）；零 `bunx tokens-cli` / `bunx tokens@latest` / `npx tokens@latest`。
   - **历史计数刷新提示**：升级后运行 `tokens submit` 自动覆盖 Antigravity / OpenCode / Codex 历史修正项；若曾受 WorkBuddy 复制会话虚高或 OpenCode 全天归零影响，执行 `tokens submit --replace`。
   - **顺手修复 `/docs` 标签切换一帧叠加闪烁**：为 `web/src/app/(main)/docs/page.tsx` 的三个 `<TabsContent>` 增加 `data-ending-style:hidden`，使 `@base-ui/react/tabs` 切出面板在过渡首帧即隐藏，同时保障 `tests/e2e/t9-acceptance.spec.ts` 在真实浏览器下零竞态通过。
2. **统一版本脚本与固定脚本引用推进**：
   - 执行 `bash scripts/set-version.sh 1.1.0`：
     - `cli/Cargo.toml`、`cli/Cargo.lock` -> `1.1.0`
     - 全部 9 个 `packages/cli*/package.json`（含 `packages/cli/package.json` 下 8 个 `optionalDependencies`）-> `1.1.0`
     - 5 处 `PINNED_SCRIPTS_REF` 文件（`web/src/lib/scriptsRef.ts` (1)、`README.md` (1)、`README_zh.md` (1)、`docs/deploy/tokens-cli-usage.md` (2)、`docs/deploy/tokens-cli-usage.en.md` (2)）由 `v1.0.7` 推进至 `v1.1.0`。
   - 经全仓核查无锁定 `1.0.7` / `v1.0.7` 的测试用例。
3. **英中双语 Changelog 与 Release Notes 草稿（对齐 `v1.0.4` / `v1.0.7` 布局）**：
   - 更新 `CHANGELOG.md` 与 `CHANGELOG.zh.md`：顶部版本线说明更新为 `1.x`，新增 `## [1.1.0] - 2026-12-12`，完整保留 `## [1.0.7]`、`## [1.0.6]`、`## [1.0.5]` 及更早版本记录原样不动。
   - 准确核实并写入代码真实值：上游 `missuo/tokens v27.4.4` 对齐、Web 目录 57 -> 60（新增 `artex`、`factory-cloud`、`devin-cloud`；CLI 本地扫描 58 个）、零 DB 迁移、`CACHE_FORMAT_VERSION` 保持 `9`、`parser_version` 精确变更（`Codex` `21 -> 22`、`TraeCli` `24 -> 26`、`Antigravity`/`AntigravityCli` `1 -> 2`、`WorkBuddy` `1 -> 2`、`DevinCloud` `1`）、历史统计回落说明与 `tokens submit --replace` 指引、紫色 `#7C3AED` 2026 Wrapped 与 `{ expire: 0 }` 硬失效等。
   - 仓库外共享 Release Notes 草稿写入：`/Users/lusonglin/OpenBot/Shared/tokens-v1.1.0-release-notes.md`（12,139 bytes，SHA-256 `9432b69c45d45174c835793bb3efe81b68e58056bfd24f3162a5273e33076bcc`；`Release identity` 中待 PR 5 合并后回填的 SHA 与 CI 信息已明确标注）。

未完整调用 `grill-with-docs` 的原因：用户已确认 `v1.1.0` PRD（第 4 节 PR 5 与第 5 节红线），自托管升级指引口径、版本推进脚本、Changelog/Release Notes 内容边界与全量验证门禁均明确无歧义。

## 本地 macOS arm64 全量验证与静态红线扫描结果

### 静态红线扫描
- `rg -n "tokens\.ci|brew services|bunx tokens-cli" web/src/app/\(main\)/docs/ web/src/lib/i18n/messages/docs/`：命中数 **`0`**。
- `rg -n "bunx tokens@latest|npx tokens@latest" cli/ web/ README* docs/`：命中数 **`0`**。
- Markdown 文档与 Release Notes 核查（`docs/deploy/tokens-cli-usage*.md`、`README*.md`、`/Users/lusonglin/OpenBot/Shared/tokens-v1.1.0-release-notes.md`）：
  - `brew services`：全部命中数 **`0`**。
  - `tokens.ci` / `bunx tokens-cli`：全部升级段落与 Release Notes 命中数 **`0`**（仅保留既有的 `README.md:85` / `README_zh.md:68`「不要用 `bunx tokens-cli@latest`」负向警示与 `tokens-cli-usage*.md:7,94/97` 关于上游默认地址/数据不迁移的历史说明）。

### CLI 全量验证
- `cargo clippy --manifest-path cli/Cargo.toml --all-targets -- -D warnings`：通过，0 warnings。
- `cargo test --manifest-path cli/Cargo.toml`：全绿，**19 suites，2,640 passed / 0 failed / 5 ignored**（本机沙箱屏蔽 127.0.0.1 回环连接，已在授权外层实跑全量通过）。
- `RUSTDOCFLAGS="-D rustdoc::broken-intra-doc-links" cargo doc --manifest-path cli/Cargo.toml --no-deps`：通过，0 broken intra-doc links。
- `cargo build --release --manifest-path cli/Cargo.toml -p tokens-cli && cli/target/release/tokens --version`：通过，输出 **`tokens 1.1.0`**。
- `cd packages/cli && bunx tsc --noEmit`：通过，0 errors。

### Web 与 `/docs` 门禁验证
- `cd web && bun run lint`：通过，0 errors（仅 1 条既有 `docs/page.tsx:396` `no-img-element` warning）。
- `cd web && bun run typecheck`：通过，0 errors。
- `cd web && bun test`：全绿，**207 pass / 0 fail**（25 个测试文件，6,208 expect() calls，含 `i18n/coverage.test.ts` 三语零缺漏）。
- `cd web && bun test --randomize`（`--seed=1486142666`）：全绿，**207 pass / 0 fail**（25 个测试文件，6,208 expect() calls）。
- `cd web && bun run test:node`：全绿，**2 pass / 0 fail**。
- `cd web && env -u DATABASE_URL bun run build`：通过（Compiled in 2.3s，TypeScript 3.8s，45/45 静态页生成）。
- `tests/e2e/t9-acceptance.spec.ts`（`-g "Docs"`）与三语 `/docs` 实测：
  - 说明：本机缺少 Playwright 托管的 `chromium_headless_shell-1243` 二进制，且本机 `3000` 端口由 OrbStack 占用；本地启动刚构建好的 Next.js 生产服务于 `127.0.0.1:3015`（注入 `env -u DATABASE_URL NEXT_PUBLIC_URL=http://localhost:3000`），通过本机系统 Chrome（`channel: "chrome"`、`headless: true`）实跑原版 `tests/e2e/t9-acceptance.spec.ts -g "Docs" --repeat-each=3`：**6/6 passed（3.4s）**，完整覆盖两条 Docs 用例全部正负向断言（含 `brew install` -> `pre-install-tokens.sh` -> `tokens login` 顺序、macOS/Windows/Linux tabpanel 断言、390x844 窄屏、主章节保留与已删章节排除）。
  - 同步对本地生产服务 `/docs`、`/zh-CN/docs`、`/ja/docs` 实测抓取渲染 HTML 逐条核验：全部 HTTP 200、零 `tokens.ci` / `brew services` / `bunx tokens-cli` / `bunx tokens@latest` / `npx tokens@latest`，且均正确渲染 `v1.1.0/pre-install-tokens.sh`、`brew upgrade owo-network/brew/tokens` 与 `tokens submit --replace`。
  - 测试结束后已关闭后台 Next.js 进程并清理 `/tmp` 临时配置与日志，仓库内零临时文件。

## Mode C 核对范围与变更文件证据

- **核对方式**：Mode C（`workflow_mode: default`，声明目录范围 + 相对 `main@93a87a5b` 的全部变更文件清单及真实字节数与 SHA-256；`ai/tasks/20261212-v110-pr5-release-docs-version/task.md` 自身无法自包含自身哈希，不参与自引用哈希）。
- **声明目录范围（`sync_scope`）**：`ai/tasks`、`cli`、`docs/deploy`、`packages`、`web`、`CHANGELOG.md`、`CHANGELOG.zh.md`、`README.md`、`README_zh.md`（严格不触碰 `ai/tasks/index.md`、`agent-dotfiles`、历史 `v1.0.7` 及更早发布说明）。
- **相对 `main` 现存新增/修改文件（共 23 个，其中 22 个附真实 SHA-256，`task.md` 自身排除；删除文件 0 个）**：

| 状态 | 路径 | 字节数 | SHA-256 |
|---|---|---:|---|
| M | `CHANGELOG.md` | 20666 | `56e7238e7719280f3b5b790199c52189c9312df66894aaf5890be67d717d2115` |
| M | `CHANGELOG.zh.md` | 19240 | `c7a6a28c283fafa70cebbd464e385bf3cef988195028e305403ce1699aee0c72` |
| M | `README.md` | 16930 | `00dd09872ddcee71c42fd2130999b6804307ca5d2fcdab7fd8321f340b930cfc` |
| M | `README_zh.md` | 16200 | `3862327d641b5f31fe1b7aad2726dae9c70e0bb8c2a5f1a16229addeadae7ff1` |
| A | `ai/tasks/20261212-v110-pr5-release-docs-version/task.md` | — | self-excluded（任务记录文件自身不自引用） |
| M | `cli/Cargo.lock` | 73700 | `d9f48c14c786f74d48e26fabbf476129bf9007ba40ecfcc387fffb92ec8dd351` |
| M | `cli/Cargo.toml` | 2456 | `52037b22bd59c1e81b4a2b61475e68da1fc212c9f40f87bf4974c11e780f9a2d` |
| M | `docs/deploy/tokens-cli-usage.en.md` | 9815 | `6fcb8f814f290538882c9b35a78af6c3122bc4fe6e7d8c3b3172688ae9078385` |
| M | `docs/deploy/tokens-cli-usage.md` | 9407 | `2d5ccb9b396a0926c3066e64e208ed65eca56ea2d6938a6df77a80c2e51f1996` |
| M | `packages/cli-darwin-arm64/package.json` | 503 | `2ba6ae1435251ec1ad6325f2ed18c09fdb86f7f1e109ea827299e041f33f3c75` |
| M | `packages/cli-darwin-x64/package.json` | 495 | `227bddd462d7eb0274299f55ecb15ab418e0ef77c0bc68cee1ecb5afbb83d0fa` |
| M | `packages/cli-linux-arm64-gnu/package.json` | 540 | `ca49c9ba16d0070b965093199f53cde3669e0094f61e462d59fb5dc5d735b69d` |
| M | `packages/cli-linux-arm64-musl/package.json` | 542 | `c74ec2f978157790af87497a7706a0a39b585bd6c5f78a2bae95768ab5204635` |
| M | `packages/cli-linux-x64-gnu/package.json` | 532 | `19985258f6e5c35c208ea4fc238a44dad042ec78ef104ccb275ad9029e5a929c` |
| M | `packages/cli-linux-x64-musl/package.json` | 534 | `166e40887d29f467b2f209c2e2c87ca074469d91ce928535f0f328652159731f` |
| M | `packages/cli-win32-arm64-msvc/package.json` | 518 | `a4a1ff1f5216c011e1bd4237993d3da44e38b8fb08582157bee07fd17c09c34c` |
| M | `packages/cli-win32-x64-msvc/package.json` | 510 | `041caa65fff82fe0606d3ef664e4ba385fb7a9764092c7c1b08da80eb254a8ec` |
| M | `packages/cli/package.json` | 1328 | `5679f61ef3dfc04f4c3f843232d2fb8dfe60060a75f74795c158897ba9708676` |
| M | `web/src/app/(main)/docs/page.tsx` | 16273 | `cda8f9b405c613e8c8b4bfdfe847a5c26cbfedc9a03264ad953d0db39b436773` |
| M | `web/src/lib/i18n/messages/docs/en.ts` | 5998 | `7d9a89242f52e09dbd4eba69ed5aaa1d9a6437009f86b6e52596469a6be9da73` |
| M | `web/src/lib/i18n/messages/docs/ja.ts` | 8436 | `a7b4393281e4b3aaf3fc727bfce57560dd7f6270f2b6acc540af842552ee23a8` |
| M | `web/src/lib/i18n/messages/docs/zh-CN.ts` | 5749 | `37ea969424b44e3a3272e91d0843a5eea81374368069dc3f9980e2c614da764c` |
| M | `web/src/lib/scriptsRef.ts` | 1091 | `76a8cfaddb4eb13f16d99751f9fafafc231af8922a0d0dff64c88ef88a76c378` |

## 状态事件

| at | from | to | reason | evidence |
|---|---|---|---|---|
| 2026-12-12T02:24:34+08:00 | planned | in-progress | agy：开始 PR 5（自托管双语 CLI 升级指引 + 统一升版 1.1.0 + 双语 Changelog 与 Release Notes 草稿） | 基线 main@93a87a5bbb8169c317cd1e58936d5a73c0020aaf；已切出分支 sync/v1.1.0-pr5-release-docs-version；按已确认 v1.1.0 PRD 与用户规范执行 |
| 2026-12-12T02:34:38+08:00 | in-progress | in-progress | agy：完成自托管双语 CLI 升级指引、`scripts/set-version.sh 1.1.0`、双语 Changelog、仓外 Release Notes 草稿与全量本地验证 | 静态红线全部 0 命中；`clippy -D warnings` 0 warnings、`cargo test` 2,640 pass / 0 fail / 5 ignored、`cargo doc` 0 broken links、release `tokens --version` = `tokens 1.1.0`、`packages/cli` `tsc --noEmit` 0 errors；Web `lint` 0 errors、`typecheck` 0 errors、`bun test` 与 `--randomize` 均 207 pass / 0 fail（6,208 expect）、`test:node` 2/2、`env -u DATABASE_URL bun run build` 45/45 静态页通过；Playwright（系统 Chrome）实跑 `t9-acceptance.spec.ts -g "Docs" --repeat-each=3` 6/6 passed + `/docs`/`/zh-CN/docs`/`/ja/docs` 实测 HTML 全通过；仓外 Release Notes 草稿已写入 `/Users/lusonglin/OpenBot/Shared/tokens-v1.1.0-release-notes.md`（12,139B） |
| 2026-12-12T02:34:38+08:00 | in-progress | checking | agy：全量验证与 Mode C 文件证据齐备，推进至 checking，准备提交推送分支并创建 PR | scope=[ai/tasks, cli, docs/deploy, packages, web, CHANGELOG.md, CHANGELOG.zh.md, README.md, README_zh.md]；23 文件相对 main 变更已核验（22 文件真实 SHA-256 + task.md 自排除）；零无关文件、零临时文件、未改 ai/tasks/index.md、未改历史 v1.0.7 及更早发布说明、未改 agent-dotfiles、未打 tag、未合并 |
| 2026-12-12T02:49:27+08:00 | checking | done | agy：PR #41（PR 5）B 方案单文件收尾，审查与云端 CI 全绿后关闭任务 | PR #41（https://github.com/KunoLu/tokens/pull/41）；父提交完整 40 位 SHA `6096f876447ac08fe29217e603c99969e4bad470` 已通过独立只读 `/ponytail-review` R1（`Verdict: Ship.`，0 Must fix / 0 Should fix，1 条 PR 5 范围外 Nice to have）；父提交云端 CI Run `48849338359` 全部绿灯：CI / Web（`150210242951`，`1m3s`）、CI / Linux（`150210243633`，`3m20s`）、CI / macOS（`150210243480`，`5m52s`）、CI / Windows（`150210244048`，`7m47s`）以及 Vercel / Vercel Preview Comments 全部 `success` |

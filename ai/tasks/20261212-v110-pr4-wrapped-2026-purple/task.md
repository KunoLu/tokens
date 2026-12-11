---
schema_version: 1
id: 20261212-v110-pr4-wrapped-2026-purple
workflow_mode: default
mode_source: default
mode_note: 按用户确认的 v1.1.0 PRD 执行 PR 4，单 PR；严禁 B 方案 done 收尾、严禁合并/推送 main、严禁修改 ai/tasks/index.md、cli/、packages/cli/、版本号 1.0.7 与 PR 5 文档/Changelog。
status: "checking"
branch: sync/v1.1.0-pr4-wrapped-2026-purple
sync_scope:
  - "ai/tasks"
  - "web"
created_at: "2026-12-12T01:10:45+08:00"
updated_at: "2026-12-12T01:23:29+08:00"
completed_at: null
---
# PR 4：紫色版 2026 年度回顾专项（v1.1.0）

基线 `5afa01f645cb841daf36fed3fa38eec6d87b56c4`（`main@5afa01f6`）。本任务仅实施 `KunoLu/tokens v1.1.0` 的 PR 4（`#163 + #166` 一次性合体移植 + `#167` Wrapped 接入），零数据库迁移（只读查询既有 `users`、`submissions`、`daily_breakdown`、`submitted_devices` 表），严格隔离在 `web/` 与本任务文件范围内：

- 上游 `#163`（`8f798b09` / `4021bee2`）：2026 Year in Review（Tokens Wrapped 基础版）、`/wrapped`、`/wrapped/2026`、`/u/[username]/wrapped/2026`、`/api/users/[username]/wrapped/[year]`、`WrappedBanner`、`WrappedView`、三语 i18n 与 OG 支持。
- 上游 `#166`（`d13ba985`）：7 章节全屏故事模式（`WrappedStoryModal`）、全年 53 周热力图（`WrappedCalendarHeatmap`）、里程碑时间线、周节奏与 Top 5 峰值日、模型厂商与设备/MCP 脱敏分布（不暴露主机名）、深浅双主题 `/api/og?mode=wrapped` 分享卡。
- 上游 `#167`（`5cdd6199` Wrapped 部分）：在 `web/src/lib/wrapped/getWrappedData.ts` 接入 `@/lib/canonicalUrl` 构造大小写规范化 `308` 重定向。
- 本仓 4 项强制定制改造：
  1. **Fork 架构解耦**：移除 `getWrappedData.ts`、`types.ts`、`compute.test.ts` 与 `WrappedView.tsx` 对 `socialVerification` / `VerifiedBadge` / `verified` 的依赖；`web/src/lib/i18n/messages/index.ts` 不含 `shame` 引用；`/wrapped/2026` 未登录跳转改用本仓邮箱登录路由 `/login?returnTo=...`；全部 Wrapped 文件与 `/api/og` 清除 `tokens.ci` 硬编码，改用 `@/lib/site` 的 `SITE_URL` / `SITE_HOST`（客户端分享 URL 优先 `window.location.origin` 并以 `SITE_URL` 兜底）；`WrappedBanner.tsx`、`WrappedView.tsx`、`WrappedStoryModal.tsx` 彻底移除 `https://github.com/${username}.png` 兜底，统一改用 `@/lib/avatar` 的 `avatarUrlFor`；`web/src/middleware.ts` 保留删 `/shame` 与 `tt_locale=zh` 映射并平滑合入 Wrapped 路由 matcher 与动态每日刷新 `Cache-Control`。
  2. **全站紫色主题 `#7C3AED` 完整色阶重映射**：`TokensMiniMark` / `TokensCoverMark` / OG `Mark` 统一使用 `#7C3AED`；清除上游全部蓝色/天蓝/深海蓝底色及阴影，重映射为紫色主色阶（`#7C3AED` / `#8B5CF6` / `#A78BFA` / `#C4B5FD` / `#DDD6FE` / `#6D28D9` 及 `violet-*`）与深紫夜空体系（`#120B24` / `#1A1033` / `#2B1D4F` / `#3B276B`）；`web/src/app/api/og/route.tsx` 保留本仓既有非 wrapped 紫化代码，新增 `WRAPPED_DARK_PALETTE` / `WRAPPED_PAPER_PALETTE` 与紫系热力阶（保留缓存金 `#F4B740` / `#B47409` 与第三方供应商识别色，`zhipu` 调整为 `#3655F5` 避开上游 `#2563EB`）。
  3. **隐私缓存硬失效改造**：新增共享 helper `web/src/lib/wrapped/cache.ts`（`revalidateWrappedCache`），与 `getWrappedData.ts` 共享 `wrapped:<username>`、`wrapped-rankings`、`wrapped-rankings:2026` tag 常量，全部采用 `{ expire: 0 }` 同步硬失效并同步清理三语页面与 API 路径；在 `web/src/lib/privacy.ts`（覆盖 `PATCH /api/settings/privacy` 与 `POST /api/me/private`）、`web/src/app/api/settings/account/route.ts` 与 `web/src/app/api/settings/submitted-data/route.ts` 统一调用，严禁对 Wrapped tag 使用 `"max"`；新增 `web/src/lib/wrapped/cache.test.ts`（6 项单测）锁定全路径。
  4. **三语 i18n 完整覆盖**：完整合入 `en` / `zh-CN` / `ja` 三语 `wrapped`、`nav.wrapped2026`、`og` 词条（含 `PrivateWrappedOwnerView` 所需的 `wrapped.privacy.*` 三语词条，且将深色卡主题名适配为 `Midnight Violet` / `深紫夜空` / `ミッドナイトバイオレット`）；将 `wrapped` 与 `og` 补入 `web/src/lib/i18n/coverage.test.ts` 的 `KEY_PATTERN` 并新增 `wrapped` 命名空间三语叶子全覆盖断言。

未完整调用 `grill-with-docs` 的原因：用户已确认 `v1.1.0` PRD，PR 4 上游参考提交、4 项强制定制红线、双主题 OG PNG 实测要求与全量本地验证门禁均明确无歧义。

## 双主题 `/api/og?mode=wrapped` PNG 实测渲染证据

通过调用 `web/src/app/api/og/route.tsx` 真实 `GET` 处理器（环境变量 `NEXT_PUBLIC_URL=https://tokens.camp`，完整真实样本数据覆盖 12 月紫色热力柱与金色峰值月、数值/Top 2% 排位、称号 `Cache Architect`、`Tokens` 紫标、4 个客户端图标与 `tokens.camp/u/kunolu/wrapped/2026` 底部水印），实测导出并视觉核验两张 PNG（临时脚本执行后已清理，仓库内零残留）：

- **深色主题（Midnight Violet）**：`/Users/lusonglin/OpenBot/Shared/pr4-wrapped-og-dark.png`
  - 尺寸与格式：`PNG image data, 1200 x 630, 8-bit/color RGBA, non-interlaced`
  - 字节数：`136336` bytes
  - SHA-256：`14c0b7a2d6b3718f505ea48ffca1ea61721498732ebfecbe2110a4cae5b2ae36`
- **浅色主题（Editorial Paper）**：`/Users/lusonglin/OpenBot/Shared/pr4-wrapped-og-light.png`
  - 尺寸与格式：`PNG image data, 1200 x 630, 8-bit/color RGBA, non-interlaced`
  - 字节数：`89673` bytes
  - SHA-256：`3c7ac9cd9211cd4bc2e3313260c4d4a103591a138da2be4d8898b39a6a8400d0`

## 本地验证与静态红线扫描结果

### 静态红线扫描
- Wrapped 代码与 OG 路由扩展扫描（`#2F6FDB|#3B7CEB|#2563EB|#60A5FA|#7BB2FF|#BFDBFE|#1E4FA8|#0D1729|#0B1424|#13223D|#162744|#24395D|#375990|text-sky-|bg-sky-|border-sky-|ring-sky-|from-sky-|to-sky-|tokens\.ci|/api/auth/github|VerifiedBadge|socialVerification|github\.com/\$\{`）：命中数 **`0`**。
- 三语 i18n 扫描（`wrapped`、`og`、`nav` 含 `tokens.ci` / `/api/auth/github` / `github`）：命中数 **`0`**。
- Wrapped tag 禁用 `"max"` 扫描（`revalidateTag(.*wrapped.*"max")`）：命中数 **`0`**。
- `web/src/lib/i18n/messages/index.ts` `shame` 引用扫描：命中数 **`0`**。

### Web 全量验证
- `cd web && bun run lint`：通过，0 errors（仅 1 条既有 `docs/page.tsx:354` `no-img-element` warning，非本 PR 引入）。
- `cd web && bun run typecheck`：通过，0 errors。
- `cd web && bun test`：全绿，**205 pass / 0 fail**（25 个测试文件，6,188 expect() calls；含 `wrapped/compute.test.ts` 5/5、`wrapped/cache.test.ts` 6/6、`i18n/coverage.test.ts` 4/4、`middleware.test.ts` 25/25）。
- `cd web && bun run test:node`：全绿，**2 pass / 0 fail**。
- `cd web && env -u DATABASE_URL bun run build`：通过（Compiled in 3.6s，TypeScript 5.7s，45/45 静态页生成；路由表包含 `/wrapped`、`/wrapped/2026`、`/u/[username]/wrapped/2026`、`/api/users/[username]/wrapped/[year]`）。

### 范围隔离校验
- 相对 `main@5afa01f6` 零 `cli/`、零 `packages/cli/`、零 `ai/tasks/index.md`、零数据库迁移、零 PR 5 文档/Changelog、仓库版本号保持 **`1.0.7`**。

## Mode C 核对范围与变更文件证据

- **核对方式**：Mode C（`workflow_mode: default`，声明目录范围 + 相对 `main@5afa01f6` 的全部变更文件清单及真实字节数与 SHA-256；`ai/tasks/20261212-v110-pr4-wrapped-2026-purple/task.md` 自身无法自包含自身哈希，不参与自引用哈希）。
- **声明目录范围（`sync_scope`）**：`ai/tasks`、`web`（严格不触碰 `ai/tasks/index.md`、`cli/`、`packages/cli/`、版本号 `1.0.7`、数据库迁移与 PR 5 文档/Changelog）。
- **相对 `main` 现存新增/修改文件（共 39 个，其中 38 个附真实 SHA-256，`task.md` 自身排除；删除文件 0 个）**：

| 状态 | 路径 | 字节数 | SHA-256 |
|---|---|---:|---|
| A | `ai/tasks/20261212-v110-pr4-wrapped-2026-purple/task.md` | — | self-excluded（任务记录文件自身不自引用） |
| M | `web/src/app/api/og/route.tsx` | 34071 | `298aba9bda274cc932ad22c61ca3a0518688d3fe18ff97bf5e327536f483b664` |
| M | `web/src/app/api/settings/account/route.ts` | 2805 | `e50bbcaf6db8f0029e58d527d25b48d513802d27e68484b57310d9d1c2d5b3fa` |
| M | `web/src/app/api/settings/submitted-data/route.ts` | 2898 | `730c9b43f69ab211c0e9d3e1d0b153865b7d752945c4fdc9f3187153032ef1f5` |
| A | `web/src/app/api/users/[username]/wrapped/[year]/route.ts` | 516 | `dec8e03778df3774b7622d2e03c7f1afcf6f5967baeb4c58610cd5ae283d4f6a` |
| A | `web/src/app/u/[username]/wrapped/2026/PrivateWrappedOwnerView.tsx` | 3459 | `45027847d8b99953ffb4d4cef58fc8a36bf048678b11495c8e850f131893f5ca` |
| A | `web/src/app/u/[username]/wrapped/2026/not-found.tsx` | 1274 | `3a48d72e71ab35eef6e47b807626aaa1553386c7bc4a67aeeec66f91c9638dbb` |
| A | `web/src/app/u/[username]/wrapped/2026/page.tsx` | 4327 | `f11ecffbe3ccab81237bb4553d6185a9ef237e2d40bd2e62dfb7aaacebbacfcb` |
| A | `web/src/app/wrapped/2026/page.tsx` | 630 | `a7ab59058be8ea9d67ff1c952fd31ffd936b708cd32f28eea555b78743bdce4d` |
| A | `web/src/app/wrapped/page.tsx` | 359 | `f5712286b349bf63da5a5bb540baae58d579e90e34f0df7eea448a2575c41156` |
| M | `web/src/components/layout/Navigation.tsx` | 12008 | `cc33e62d9fc480042f51bff24b5c69a8eb6672fad7677031e2418361b9965b3c` |
| M | `web/src/components/leaderboard/Leaderboard.tsx` | 31857 | `50410899ef944bd6d7f2400ffc3071e040ad692386d1f3461937d6a9e7fc9d22` |
| M | `web/src/components/profile/ProfileView.tsx` | 17324 | `98550140f40243d56bb1a3d3f02d6d3774842ee92beca5489d2ccf1d6fe87126` |
| A | `web/src/components/wrapped/WrappedBanner.tsx` | 11670 | `378f94943c1a6ce0cf9b431b6e9e36df247ca432909bcef4b3e5b0bd8c0d8c7c` |
| A | `web/src/components/wrapped/WrappedCalendarHeatmap.tsx` | 8658 | `46543708828e8d747d5ed52b16f4e324de6f5bf389c7b5053cf2d9aaba21fcb9` |
| A | `web/src/components/wrapped/WrappedStoryModal.tsx` | 34291 | `ba47f2ad1186574e26f5481f5bdb350398cf65cf47d8892f464c0870ac331527` |
| A | `web/src/components/wrapped/WrappedView.tsx` | 77382 | `fe98aa1d0edbf5bf1ec1d65f4cb63f666f31582699688adc9c748c736a149de6` |
| M | `web/src/lib/db/usernameLookup.ts` | 1728 | `6b54d452ac8fed613196d805eab6f0feee6844fdce4b764353d4764f49a77f66` |
| M | `web/src/lib/i18n/coverage.test.ts` | 4489 | `21c993aa43ae708bc4a4a2bc0806e19ad0957e06f9584623b90bfddd1dfe5f8e` |
| M | `web/src/lib/i18n/messages/index.ts` | 5319 | `a0fae2b747b375c8e9612dd121fcd3782d136713b22c0a07b7052445bd27cf11` |
| M | `web/src/lib/i18n/messages/nav/en.ts` | 596 | `80f24a633daca4d09adde1dc39fde8913a1eaed221a65656fe73653512df7255` |
| M | `web/src/lib/i18n/messages/nav/ja.ts` | 673 | `be0102cdd3d2fa134df07ee84eea24aa6f8bb81376c2d452a1eaaf5e5b2b2416` |
| M | `web/src/lib/i18n/messages/nav/zh-CN.ts` | 526 | `1596afa78da20545db3d9a6f26107cb0a1861c37c67b3aa6dd67be1cbba10dfd` |
| M | `web/src/lib/i18n/messages/og/en.ts` | 1156 | `288d5046eebbdd525f40fc92932c19c857b130b8b4c3afeeb88f6344326b2e86` |
| M | `web/src/lib/i18n/messages/og/ja.ts` | 893 | `a6cbe8c92e40297f545f824574ff98417309cdcb0a313c5e40acf4512dde30a3` |
| M | `web/src/lib/i18n/messages/og/zh-CN.ts` | 780 | `b0d67baed5633c75b165f0149c787b3f30af9448a05ded26bc7520873f7801ac` |
| A | `web/src/lib/i18n/messages/wrapped/en.ts` | 11800 | `d1b82a42e7b477af5eac9301c851852f90759b36124c1426ce70da41ef15c901` |
| A | `web/src/lib/i18n/messages/wrapped/ja.ts` | 13742 | `1af6a32b0d418090718c8f662cb7cf9c855ec9ef1ba091c359d4da0dc11f2417` |
| A | `web/src/lib/i18n/messages/wrapped/zh-CN.ts` | 12152 | `2903778aeae5a5b506239e3aa3a91f28d5a4ede693a69b4863e8a3ec8216abf1` |
| M | `web/src/lib/og/ogImage.ts` | 4687 | `d0127379592f7466922c64fbd3bc771ac121fb93a7474ea967f1d47909f0406c` |
| M | `web/src/lib/privacy.ts` | 5538 | `d6847a44ae0dd2deaf348c74ef7ba02b36545e5c54f422371c19f10c5d729e81` |
| A | `web/src/lib/wrapped/cache.test.ts` | 6631 | `f5b5b73a915014653d906818bf0a2a44021385ad3f64f40ca61e26301586bd82` |
| A | `web/src/lib/wrapped/cache.ts` | 1733 | `3a673f9d235604b7ff14eb8756e1166a65d0c996537030a4cb38d5c888d047e5` |
| A | `web/src/lib/wrapped/compute.test.ts` | 9572 | `f011bf450a5e6f1a9c996fd669425a14ed314db1ca853f97d4d3f5c358dd4f6d` |
| A | `web/src/lib/wrapped/compute.ts` | 29746 | `6331ecc1b551f51531177388b65dac0926cb7c7b3dd649262b8e40db9bfc22c3` |
| A | `web/src/lib/wrapped/getWrappedData.ts` | 10322 | `4200eccdfe1e03c26f3a66b41cd461ce18e26e340394e959f6e8702784b878ba` |
| A | `web/src/lib/wrapped/types.ts` | 6555 | `b62fb8b9cd8fa561fa20b6fffd47a5e24ea680129f9a7d888db8a899e03feddf` |
| M | `web/src/middleware.test.ts` | 6164 | `f61b5cd1ded331c2c9aa6564003d2ca89048d8162af0d5b9d23d3b0189910661` |
| M | `web/src/middleware.ts` | 13173 | `ecdfe5a6ea9e4e6931f8a50030d7839674d42768d770550457d2b6f928b6571c` |

## 状态事件

| at | from | to | reason | evidence |
|---|---|---|---|---|
| 2026-12-12T01:10:45+08:00 | planned | in-progress | agy：开始 PR 4（紫色版 2026 年度回顾 `#163 + #166 + #167`） | 基线 main@5afa01f645cb841daf36fed3fa38eec6d87b56c4；已切出分支 sync/v1.1.0-pr4-wrapped-2026-purple；按已确认 v1.1.0 PRD 实施 |
| 2026-12-12T01:23:29+08:00 | in-progress | in-progress | agy：完成 `#163 + #166 + #167` 合体移植、4 项本仓红线定制、双主题 OG PNG 实测渲染与全量验证 | 静态红线 4 项扫描全部 0 命中；双主题 OG PNG 实测导出 1200x630（dark 136336B / light 89673B，含紫标/紫热力阶/`tokens.camp` 水印）；web lint 0 errors、typecheck 0 errors、bun test 205 pass / 0 fail（25 文件，含 compute 5/5、cache 硬失效 6/6、i18n coverage 4/4、middleware 25/25）、test:node 2 pass / 0 fail、offline build 45/45 静态页通过 |
| 2026-12-12T01:23:29+08:00 | in-progress | checking | agy：全量验证、双主题 OG 实证与 Mode C 文件证据齐备，推进至 checking 并提交推送分支 | scope=[ai/tasks, web]；39 文件相对 main 变更已核验（38 文件真实 SHA-256 + task.md 自排除）；零越界（cli/、packages/cli/、ai/tasks/index.md、版本号 1.0.7、DB 迁移、PR 5 文档均未改动），待外层创建 PR、独立审查与 CI 检查 |

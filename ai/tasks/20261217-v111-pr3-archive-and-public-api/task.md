---
schema_version: 1
id: 20261217-v111-pr3-archive-and-public-api
workflow_mode: strict
mode_source: user
mode_note: 用户第 768 条确认全程 strict，第 1009 条继续，第 1126 条指派本项。
status: "done"
branch: sync/v1.1.1-strict-pr3-archive-and-public-api
created_at: '2026-12-17T09:57:35.754247+08:00'
updated_at: "2026-12-17T12:10:39.038342+08:00"
completed_at: "2026-12-17T12:10:39.038342+08:00"
---
# Tokens v1.1.1 第 3 项 · 历史归档与公开用量 API

基线 `23bae743e6ca7b54bc51d65c767916fc2569cd67`。目标 KunoLu/tokens main。按第 767、768、1009、1126 条，仅交付 CLI 历史归档、现有归档表的写入冲突保护与个人主页展示，以及公开只读用量 API。使用独立工作树、合成数据和回环验收，零新增迁移。保留 #42 的扫描去重、#43 的路由和计费边界、私密模式与现有站点样式。

## Book Gate Plan

| 门禁 | 阶段 | 触发及验收 | 初始状态 |
|---|---|---|---|
| DDIA | before-dev | 真实扫描与归档各有数据源，事务内检查归档重叠，成功后失效缓存，匿名数据按实时可见性筛选 | planned |
| Legacy | before-dev | 锁定原 CLI 文件导入、排行、归档和 #43 路由展示，记录失败验收 | planned |
| Refactoring | before-dev | 复用现有导入转换、归档表、唯一用户名和资料聚合 | planned |
| DDD | before-dev | 范围与术语已确认，无完整 grill | not-required |
| Release Readiness | check | 真 CLI、事务竞争、可见性、限速、缓存、移动与桌面验收 | planned |

确认方案已有范围、业务规则和验收条件，未重复运行完整 grill。

## 状态事件

| at | from | to | reason | evidence |
|---|---|---|---|---|
| 2026-12-17T09:57:38.976377+08:00 | planned | in-progress | OMP：开始开工门禁与持久红灯 | 锁定新 main 23bae743e6ca7b54bc51d65c767916fc2569cd67。旧检出仅供只读参考。 |
| 2026-12-17T10:05:32.277854+08:00 | in-progress | checking | OMP：完成实现和定向复验，进入精确提交验收 | DDIA confirmed、Legacy characterized、Refactoring proceed。旧基线复现公开 API 404、归档竞争双写入和缺上传参数，Bun 持久红灯 4 项。定向 23 项通过；独立 PostgreSQL 验证锁竞争、409、旧习惯和缓存，真实 Claude 归档验证无排名写入。手写与 Ponytail 复核已记录，浏览器和完整套件将在精确 SHA 重跑；等待独立审查。 |
| 2026-12-17T10:27:50.980729+08:00 | checking | in-progress | OMP：开始第 1143 条退审复现和三项修复 | PR #44 远端与本地锁定 4ed0f373aff0d398f89e2b5bb0788b44482fba3a，工作树干净，基线 23bae743e6ca7b54bc51d65c767916fc2569cd67。按第 1146 条加持久红灯。 |
| 2026-12-17T10:31:30.196255+08:00 | in-progress | checking | OMP：完成三项修复，进入精确提交验收 | DDIA confirmed、Legacy characterized、Refactoring proceed。父版三项回环红灯；修后定向 77 通过，预验 Chromium 11 通过。混合日保留 43、旧别名 409、定序只见 17/100 或 42/200。等待精确 SHA 原生项目验证和 PR 独立复审。 |
| 2026-12-17T11:03:25.013624+08:00 | checking | in-progress | OMP：开始第 1158 条退审复现及两项修复 | 本地、远端与 PR #44 绑定 744f5a7cfd987d65c707b4d4b4135098c99afe55，基线 23bae743e6ca7b54bc51d65c767916fc2569cd67。工作树干净，未发现同工作树并发写者。 |
| 2026-12-17T11:07:17.843982+08:00 | in-progress | checking | OMP：完成第 1158 条两项修复及定向预验 | DDIA confirmed、Legacy characterized、Refactoring proceed。父版三项正确预期红灯，修复预验 14 通过。提交后重跑精确 SHA 全套并等独立复审。 |
| 2026-12-17T11:20:57.147632+08:00 | checking | in-progress | OMP：开始第 1179 条退审复现及两项修复 | 本地、远端与 PR #44 为 64c72d133829bae35c0f8e0588643011fa6efd53，基线 23bae743e6ca7b54bc51d65c767916fc2569cd67。工作树干净，未发现并发写入。 |
| 2026-12-17T11:26:36.071786+08:00 | in-progress | checking | OMP：修复第 1179 条两项重叠并通过定向预验 | DDIA confirmed、Legacy characterized、Refactoring proceed。父版两项回环红灯，修后定向两项通过，正反序、并发、重交、旧 CLI、旧数据和范围对照通过。进入精确提交验证，等待独立复审。 |
| 2026-12-17T11:43:51.233085+08:00 | checking | in-progress | OMP：开始第 1194 条退审复现及两项修复 | 本地、远端与 PR #44 锁定 12ce20ee719f26497158b9c50705403381aa01bf；未见同工作树并发写者。 |
| 2026-12-17T11:47:26.963913+08:00 | in-progress | checking | OMP：第 1194 条窗口冲突与 CLI 日期兼容修复通过定向预验 | DDIA confirmed、Legacy characterized、Refactoring proceed。父版三项正确预期红灯，修后四项定向通过，含真实 CLI、回环 PostgreSQL、浏览器及替换快照。进入精确提交验收，等待独立复审。 |
| 2026-12-17T12:10:39.038342+08:00 | checking | done | OMP：第 1210 条第五轮独立复审 CLEAN，审查意见已齐。同一提交的开发验收为 Rust 2694 通过、0 失败、5 跳过，Bun 268、Node 2、Chromium 19 通过，296 份证据校验一致。独立复验 Chromium 21 项及 Bun 268 项通过。同一父提交的 Linux、Windows、Web 与 Vercel 预览均通过。GitHub 托管 macOS 作业 154028037409 因容量不足排队 900 秒后取消，未分配运行器，执行 0 步，原始工作流结论为 failure。同一父提交于 2026-12-17 12:08:03（UTC+8）完成本机独立干净检出的 macOS 全作业补验，Clippy、发布构建与启动通过，Rust 2694 通过、0 失败、5 跳过。收尾提交待独立复核及适用 CI。 | {"clean_sha":"1c4c8b8dd77b39c7112b12c2e53b278b21d0eb3c","ci_run":"https://github.com/KunoLu/tokens/actions/runs/49970720749"} |

## 首轮退审 Book Gate Plan

| 门禁 | 阶段 | 验收 | 初始状态 |
|---|---|---|---|
| DDIA | before-dev | 已扫描用量为真源、识别同客户端别名、同一快照读取归档、零迁移 | planned |
| Legacy | before-dev | 正确预期的三项红灯与原有归档/API 行为 | planned |
| Refactoring | before-dev | 保留写锁、原始 JSON、发布 API 和归档响应协议 | planned |
| DDD | before-dev | 复现已确定所需行为，无完整 grill | not-required |
| Release Readiness | check | 精确提交、回环 PostgreSQL、旧新 CLI、原生报告及目检 | planned |

## 第二轮退审 Book Gate Plan

| 门禁 | 阶段 | 验收 | 初始状态 |
|---|---|---|---|
| DDIA | before-dev | 只排除可证实的零用量，统一旧键，缓存按窗口覆盖，与日明细共享快照 | planned |
| Legacy | before-dev | 零值归档、混合扫描零值及纯缓存日三项正确预期的持久红灯 | planned |
| Refactoring | before-dev | 共享覆盖谓词，保留锁、替换与写后缓存失效，零迁移 | planned |
| DDD | before-dev | 复现和预期已明确，无需完整 grill | not-required |
| Release Readiness | check | 精确提交全套、回环 PostgreSQL、真实 CLI、原生报告和 PNG 目检 | planned |

## 第三轮退审 Book Gate Plan

| 门禁 | 阶段 | 验收 | 初始状态 |
|---|---|---|---|
| DDIA | before-dev | 有证据的窗口下界、旧数据保守处理、现有锁内双向冲突、同快照读取 | planned |
| Legacy | before-dev | 真实 CLI 两项正确预期的红灯，覆盖正反序与重交 | planned |
| Refactoring | before-dev | 共享客户端及窗口覆盖规则，保留原事务和缓存入口，无迁移 | planned |
| DDD | before-dev | 第 1179 条已明确契约与可重放案例，无需完整 grill | not-required |
| Release Readiness | check | 精确提交全套、回环 PostgreSQL、原生报告与 PNG 目检 | planned |

## 第四轮退审 Book Gate Plan

| 门禁 | 阶段 | 验收 | 初始状态 |
|---|---|---|---|
| DDIA | before-dev | 用户锁内拒绝不同来源同客户端重叠窗口，读取同快照按稳定顺序选取可展示窗口 | planned |
| Legacy | before-dev | 两窗冲突、已存重复与非字符串首会话日期的持久回归 | planned |
| Refactoring | before-dev | 复用客户端和区间判断、现有事务与回退，不改存储结构 | planned |
| DDD | before-dev | 第 1194 条已明确契约与回归，无需完整 grill | not-required |
| Release Readiness | check | 精确提交全套、回环 PostgreSQL、真实 CLI、原生报告和 PNG 目检 | planned |

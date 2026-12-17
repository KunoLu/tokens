---
schema_version: 1
id: 20261217-v111-pr3-archive-and-public-api
workflow_mode: strict
mode_source: user
mode_note: 用户第 768 条确认全程 strict，第 1009 条继续，第 1126 条指派本项。
status: "checking"
branch: sync/v1.1.1-strict-pr3-archive-and-public-api
created_at: '2026-12-17T09:57:35.754247+08:00'
updated_at: "2026-12-17T10:05:32.277854+08:00"
completed_at: null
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

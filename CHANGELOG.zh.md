# 更新日志

[English](./CHANGELOG.md)

本文件只记录本仓库发布的 tag。版本线是 `1.x`。`v27.x` 属于上游 `missuo/tokens`，不是本 fork 的发布版本。

## [1.1.4] - 2027-01-02

### 新增

- 扫描湛卢（Zhanlu）的 SQLite 数据库，作为独立本地客户端计量，站点目录和提交均支持湛卢。
- 扫描 Ada 已保存的模型调用，按消息 ID 对分支和克隆去重，站点接受 Ada 提交。清理后可用完整的本地 Ada 数据库纠正指定日期范围，但范围内须至少保留一条 Ada 用量记录。
- `tokens amp sync --days`（1–365）使用账户日模型汇总核对 Amp 线程导出。本仓 CLI 的全新配置仍需明确同意才会自动刷新，不缓存提示词或标题，云端线程和日汇总不用于 `--replace`。
- 排行榜和团队榜增加按 UTC 的「今年」与「去年」筛选，同步支持对应 API 周期，并按目标年份区分缓存。
- 模型缺少费率、用量按 `$0.00` 计费时，提交会发出警告，但不阻止提交，也不改变定价。

### 修复

- 统计 Antigravity 检查点调用与独立重试，对 Antigravity CLI 分叉会话的共享响应去重，并接受 Antigravity CLI 提交来源修订 3 的纠正用量。
- 恢复 Codex 孤立分叉的用量且只计一次，保留 Magpie 的模型和定价归因。
- 改进 Cursor 账单不可用时的回退与旧版分页；不发布不完整的账单窗口，保留本仓 Cookie 安全检查。

### 变更

- 更新双语 README 与 CLI 手册。Web 目录从 67 增至 69 个客户端，本仓 CLI 扫描从 64 增至 66 个。
- 无新增 SQL 迁移，本地 `CACHE_FORMAT_VERSION` 维持 9。Antigravity 和 Antigravity CLI 使用识别检查点的新缓存命名空间，只有 Antigravity CLI 提交来源修订升到 3。Codex 解析修订从 24 升到 25，TraeCli 从 28 升到 29。
- 本仓清单版本（Cargo workspace 与 `packages/cli*`）和钉版脚本 ref 分别推进到 `1.1.4` 与 `v1.1.4`。本仓只发布 tag，没有 GitHub Release；`/install.sh` 仍安装上游 `missuo/tokens` 最新发行版二进制（准备本次 tag 时为 v27.5.7）。

## [1.1.3] - 2026-12-27

### 新增

- 扫描 Cindy 的 Pi 子代理会话，与父会话用量一并计入 Pi（上游 v27.5.6）。
- `tokens status` 显示内置自动提交诊断，含 Windows 任务计划程序提示。内置自动提交启用后，若距上次成功超过两个配置周期，`tokens status` 与 `tokens autosubmit status` 均会标记 `overdue`（逾期）。

### 修复

- Cindy 代理的环境变量指向托管账户时，仍扫描 `~/.claude` 与 `~/.codex`。扫描归档 Codex 会话时，将空白的 `CODEX_HOME` 视为未设置。
- `tokens status` 的进程探测最多等待五秒。Windows 内置自动提交由 `tokensw.exe` 无控制台窗口运行，低于正常的进程优先级会在运行时提升至正常。

### 变更

- 更新 [Lody 仓库](https://github.com/LodyAI/Lody) 链接，双语 README 和 CLI 手册补充 Cindy 发现与自动提交说明，`/docs` 补充 Windows 提示，不改变自托管脚本。
- 无新增 SQL 迁移；本地 `CACHE_FORMAT_VERSION` 维持 9。
- 本仓清单版本（Cargo workspace 与 `packages/cli*`）和钉版脚本 ref 分别推进到 `1.1.3` 与 `v1.1.3`。本仓只发布 tag，没有 GitHub Release；`/install.sh` 仍安装上游 `missuo/tokens` 最新发行版二进制（准备本次 tag 时为 v27.5.6）。

## [1.1.2] - 2026-12-26

### 新增

- 解析 Grok Build 的 agent-host 会话快照（`usage.json`、`meta.json` 与 `grok-session-model`），跨来源对账去重（#46；上游 v27.5.4–v27.5.5）。
- 只读扫描 MiniMax Code（`mcode`）本地运行时数据库 `~/.minimax/v2/sqlite/runtime-state.sqlite`，跳过 `backups/`，并与 `headless/mcode/*.jsonl` 中重叠的记录去重（#46）。
- 在 `~/.lody`、`~/.lody-oss` 与 `LODY_DATA_DIR` 下发现 Lody 隔离配置和 Magpie 网关会话目录（#46）。
- 新增 Raven、Raycast Agents 与 Alma 本地采集器，本仓 CLI 本地扫描范围由 61 扩至 64 个客户端。Web 目录新增 `raven`、`raycast-agents`、`alma` 与 `new-api`，由 63 扩至 67 个，并在本站提供 `client-artex.png`、`client-raven.png` 与 `client-raycast-agents.png`（#46）。

### 修复

- 修正 Grok Build 在 `updates.jsonl`、`logs/unified.jsonl` 和 agent-host 快照间的重复计数与日志截断造成的漏计。子代理模型证据冲突时回退到 `grok-unknown`，不猜测模型（#46）。
- 原生 Codex 与 Claude 扫描排除 Raycast Agents 内嵌的 `provider-sessions`，避免同一用量被重复计算（#46）。
- `/docs` 的 CLI 统计排除仅 Web 支持的 `new-api`，准确显示 Web 目录 67 个、本仓 CLI 扫描 64 个（#46）。

### 变更

- 无新增数据库 Schema 迁移。本地 `CACHE_FORMAT_VERSION` 维持 9，仅 Grok 的本地 `parser_version(ClientId::Grok)` 从 7 升至 9，自动重扫。Web 提交的 provenance 修订号维持 1。
- 如果去重后 Grok 历史用量回落，请先核实原设备日志覆盖受影响的每一天，再按需使用 `tokens submit -c grok --replace`，以 `--since` 和 `--until` 限定替换日期。
- 本仓清单版本（Cargo workspace 与 `packages/cli*`）和钉版脚本 ref 分别推进到 `1.1.2` 与 `v1.1.2`。本仓只发布 tag，没有 GitHub Release；`/install.sh` 仍安装上游 `missuo/tokens` 最新发行版二进制（准备本次 tag 时为 v27.5.5）。

## [1.1.1] - 2026-12-17

### 新增

- 发现 Cindy 管理的本地 Claude Code、Codex CLI 与 Pi 会话，以及 Orca 隔离目录中的 Antigravity CLI 数据库。新增 Mizar、Freehand 与 Mistral Vibe 本地解析。Web 目录接受 63 个客户端，本仓 CLI 扫描其中 61 个。 (#42)
- 依据本地 Magpie 账本，把 Codex 路由归到实际模型与定价档位。Web 个人主页展示请求路由，响应 ID 留在本机。 (#43)
- 导入历史用量作为个人主页的独立归档。通过 `/api/v1/users/<username>` 及其 `stats`、`daily`、`models` 读取公开扫描用量。接口支持免 Key 跨域读取，每个 IP 每分钟最多 60 次，私密或封禁账号返回 404。 (#44)

### 变更

- 本仓版本清单推进至 `1.1.1`，安装脚本引用推进至 `v1.1.1`。保留缓存格式 9，路由归因刷新 Codex（22 → 24）和 TRAE CLI（26 → 28）的解析结果。无新增 SQL 迁移。

### 修复

- 对提供商名称被改写的 Codex 累计用量副本去重，并复用 Antigravity 桌面会话数据库的扫描缓存。 (#42)
- 拒绝覆盖范围重叠且冲突的归档上传。个人主页全部时间视图剔除已由扫描覆盖的归档用量。排行榜和公开用量 API 不计入归档。 (#44)

### 移除

- 撤下 Vercel Hobby 部署指南、两份 README 对应章节及相关链接。生产 Vercel Cron 继续使用 GET，自托管 Cron 指南继续使用 POST。

## [1.1.0] - 2026-12-12

### 新增

- 全站紫色 `#7C3AED` 主题 2026 年度回顾（Tokens Wrapped），覆盖 `/wrapped`、`/wrapped/2026`、`/u/[username]/wrapped/2026` 与 `/api/users/[username]/wrapped/[year]`（#40；上游 v27.4.2–v27.4.3）：包含 7 章节全屏故事模式、53 周热力图、里程碑时间线、周节奏与 Top 5 峰值日、脱敏设备与 MCP 分布、深紫夜空 / 纸白双主题 `/api/og?mode=wrapped` 分享卡（底部 `SITE_HOST` 水印）、本仓邮箱 `/login` 认证跳回，以及完整 `en` / `zh-CN` / `ja` 三语覆盖。切换私密模式、清空提交数据或注销账号时，以 `{ expire: 0 }` 同步硬失效 `wrapped:<username>`、`wrapped-rankings` 与 `wrapped-rankings:2026` 缓存。
- 支持旧版 TRAE CLI（v1 / CoCo）`traces.jsonl` 流式叶子节点去重解析，同时保留本仓 `token_count` 优先策略与 `.jsonl.zst` 损坏帧拒绝逻辑（#39；上游 v27.4.2）。
- 新增 Devin Cloud CLI 采集（`tokens devin-cloud login|logout|status|sync`），支持与本地 `devin-cli` / `devin-desktop` 按精确 `session_id` 本地优先去重，默认不上报（`submit_default: false`，需显式 opt-in），凭据以 `0600` 权限独立存于 `devin-cloud-cache/credentials.json`（#39；上游 v27.4.2）。
- Web 客户端目录与提交校验由 57 扩展至 60 个：注册 `artex`、`factory-cloud` 与 `devin-cloud`，全面兼容上游 `v27.4.4` CLI 提交（#38；上游 v27.4.2）。本仓 CLI 本地扫描 58 个客户端（跳过 ARTEX `psql` 采集，暂缓 Factory Cloud CLI）。
- 在站点 `/docs`（`en` / `zh-CN` / `ja`）、`docs/deploy/tokens-cli-usage*.md` 与 `README*.md` 新增本仓自托管双语 CLI 升级指引：macOS 执行 `brew upgrade owo-network/brew/tokens`（不启动或重启常驻后台服务）、Linux 执行 `curl -fsSL https://<站点域名>/install.sh | TOKENS_NO_SERVICE=1 sh`（保留既有 systemd drop-in，若已启常驻服务则补跑 `systemctl --user restart tokens`）、Windows 执行 `npm i -g tokens-cli@latest`（原有 PowerShell `$PROFILE` 函数自动生效），并附升级后历史统计刷新指引。

### 修复

- 修复 Antigravity protobuf 用量字段解码：不再把字段 `#1`（模型枚举）误计为 input，提取缓存写入（`#4`），`#10` 缺失时回退 `#3 - #9`，并将本仓 `is_rejected_generation` 豁免字段扩至 `[2, 3, 4, 5, 9, 10]`；CLI 与 Web 同步将 `antigravity` / `antigravity-cli` 解析修订号升至 `2`（#38；上游 v27.4.2）。
- 修复 WorkBuddy 复制会话跨文件重复计数：按 provider message ID、event ID 与时间戳联合去重；提交解析修订号维持 `1`，避免已清理旧日志用户的线上历史被误抹（#38；上游 v27.4.2）。
- 修复 OpenCode `claude-agent` 与本地 Claude Code 重复计数：优先采用本地 `~/.claude/projects` 完整记录（`native.sessionID` 及 ±10 分钟精确 token 兜底匹配），超出本地保留期的历史仍保留 OpenCode 兜底；CLI 与 Web 同步将 `opencode` 解析修订号升至 `2`（#38；上游 v27.4.2）。
- 修复 Codex 首轮对话丢失启动快照 `thread_settings_applied` 的 `selected_speed`，并保护 `compacted` 重放不篡改已锁定速度；Web 端 `codex` 解析修订号维持 `4`（#38；上游 v27.4.4）。
- 修复 Windows 长路径（`win32` 路径长度 `>= 260` 时通过 `toNamespacedPath` 启动内置二进制）以及 `tokens import` 读取 PowerShell UTF-8 / UTF-8 BOM / UTF-16 LE/BE BOM 导出文件的问题（#39；上游 v27.4.3）。
- 修正 CLI 三语（`en` / `ja` / `zh-CN`）中 Cursor 会话过期提示命令为 `'tokens cursor login'`（#39；上游 v27.4.4）。
- API 用户名大小写规范化 `308` 重定向改为优先基于 `NEXT_PUBLIC_URL` 构造目标地址（缺失或非法时安全回退 `request.url`），覆盖 `/api/users/[username]`、`/api/embed/[username]/svg` 与 `/api/users/[username]/wrapped/[year]`（#39、#40；上游 v27.4.3）。

### 变更

- **无数据库 Schema 迁移。** `CACHE_FORMAT_VERSION` 保持 **9**；仅 `parser_version` 变更的客户端自动局部刷新本地解析缓存（`Codex` `21 -> 22`、`TraeCli` `24 -> 26`、`Antigravity` / `AntigravityCli` `1 -> 2`、`WorkBuddy` `1 -> 2`，以及新增的 `DevinCloud` `1`），无需清空全局缓存。
- **历史统计回落说明与刷新指引：** Antigravity 解码修正、OpenCode `claude-agent` 去重与 WorkBuddy 复制会话去重后，受影响用户的历史统计可能出现合理回落。升级后常规运行 `tokens submit` 即可自动覆盖 Antigravity、OpenCode 与 Codex 的历史修正项；若曾受 WorkBuddy 复制会话虚高或 OpenCode 全天归零影响，请执行 `tokens submit --replace`。
- 清理 6 个上游遗留死代码 Rust 模块与冗余 Cargo 依赖（保留 `assert_cmd` 及本仓全量测试断言），并将 `.github/workflows/publish-cli.yml` 中的 `mlugg/setup-zig@v2` 替换为带缓存与 SHA-256 校验的官方 Zig `0.13.0` 直装（#37；上游 v27.4.2–v27.4.3）。
- 同步对齐上游 `missuo/tokens v27.4.4`。本仓 Cargo workspace 与全部 `packages/cli*` 清单版本推进至 `1.1.0`，5 处 `PINNED_SCRIPTS_REF`（`web/src/lib/scriptsRef.ts`、`README.md`、`README_zh.md`、`docs/deploy/tokens-cli-usage.md`、`docs/deploy/tokens-cli-usage.en.md`）由 `v1.0.7` 推进至 `v1.1.0`（推送 `v1.1.0` tag 后脚本直链可用）。`/install.sh` 仍拉取上游 `missuo/tokens` 最新 Release 二进制（本次准备时为 `v27.4.4`），不安装本仓构建的 CLI。

## [1.0.7] - 2026-11-28

### 新增

- 扫描器与站点支持 Qoder（含中国版，统一记为 `qoder`）、`kwwk` 和 TRAE CLI（`trae-cli`，与 `trae` 分开）。扫描器现支持 57 个客户端（#30–32）。
- Antigravity 支持读取桌面会话数据库，并能发现 T3 Code 下的 ACP 会话。Copilot 支持读取 SDK `session-state` 用量（#32）。
- `tokens amp sync` 通过本机已登录的 Amp CLI 导入用量；`tokens amp status` 只查看本地缓存，不访问 Amp。只有手动同步成功后，`submit` 和 `serve` 才会自动刷新。缓存不保留提示词、回复、标题或工具输出。刷新失败时普通提交仍可沿用缓存；云同步的 Amp 历史不能用于 `--replace`（#33）。

### 修复

- Hermes 按助手消息分摊会话用量；Amp 按消息时间计量，不再把整个线程归到创建当天。Amp 模型 ID 去掉上游组织前缀。站点接受 Hermes 和 Amp 的第 2 版解析，允许纠正后的计数取代旧计数（#30、#32）。
- CLI 桌面登录兼容桥接后的 Cursor JWT subject。自动提交从运行开始时计时，并容忍调度抖动，不再因此隔次跳过（#32）。
- 修正受影响解析器对重叠或重放数据的重复计数，包括 Qoder 用量记录和派生的 Codex 会话（#32）。切换站点语言后现在会整页刷新（#31）。

### 变更

- pi 格式会话保留已上报的推理速度。个人页的速度明细只展示已知档位；隐藏「未知」行不会减少用量总数（#31、#32）。CLI 与文档也区分 Claude Code 日志和不会被扫描的 Claude 网页、桌面及移动应用。
- `CACHE_FORMAT_VERSION` 仍为 **9**。仅 `parser_version` 发生变化的客户端自动刷新本地解析缓存，无需重置整个缓存，也没有新增数据库迁移。CLI 与 CI 使用 Rust `1.100.0`（#32、#33）。
- 本仓 Cargo 和 npm 清单版本为 `1.0.7`，文档中的辅助脚本钉在 `v1.0.7`，推送 tag 后链接才可用。`/install.sh` 仍安装上游 `missuo/tokens` 最新发行版的二进制（本次准备时为 `v27.4.1`），不安装本仓构建的 CLI。

## [1.0.6] - 2026-11-15

### 变更

- 页头左上角图标恢复为品牌紫（#27）：紫底白 T（#7C3AED），与 favicon 同色。上游 v27.2.1 同步曾把它带回上游蓝色。
- 按钮、链接、焦点框与主图表序列由蓝色改为品牌紫（#27）：主题变量在亮色主题为 #7C3AED、暗色主题为 #A78BFA，两套主题的悬停面同步改为紫色调。
- 页面顶部加载进度条由蓝色改为紫色（#27）。
- Open Graph 分享卡改用品牌紫（#27）：强调色与一年活跃热力阶梯组成紫色阶梯，头像兜底底色改为浅紫，背景光晕改紫。
- 嵌入卡片亮／暗两主题的品牌色与 token 渐变末端改紫，亮色主题光晕改紫；3D 嵌入卡的强调色同步改紫（#27）。
- 嵌入徽章的 tokens 度量色由蓝色改为紫色（#27）。
- 应用图标改紫（#27）：iPhone 主屏图标（180）及其 1024 原图改为铺满的不透明紫色方块，版式与原蓝色版相同；安卓／PWA 的 192 与 512 图标按站内紫色 favicon 重新导出，紫底白 T、圆角外透明。
- 本仓清单版本（Cargo workspace 与 `packages/cli*`）和钉版脚本 ref 分别推进到 `1.0.6` 与 `v1.0.6`，对应本仓 `v1.0.6` tag。本仓只发布 tag，没有 GitHub Release；这些版本与 ref 改动不改变 `/install.sh` 安装的上游二进制版本。

## [1.0.5] - 2026-11-14

### 新增

- 同步上游 v27.2.1 多语言界面（#20）：web 与 CLI 提供 English、中文、日本语词条，含语言切换器与带语言前缀的 URL。旧 `tt_locale=zh` cookie 映射为 `zh-CN`，旧不带前缀的中文 URL 会重定向而不是 404。CLI 支持 `--lang` 与 `TOKENS_LANG`。
- 榜单新增「昨天」期间；资料页的「今天」卡片固定为今天，可切换到昨天——是卡片上的切换，不是期间选项（#22；上游 v27.2.1）。
- Open Graph 卡片重做（#23；上游 v27.2.1）：站点卡、页面卡、资料卡按三种语言渲染，资料卡展示 token 总量、花费、排名、活跃天数、常用客户端与一年活跃条。
- Cursor 桌面端登录与 Cursor 统一计费（#23；上游 v27.2.1）。
- 账号时区设置（#21，#24）：设置页新增时区选项，留空按浏览器自动检测；个人页的「今天」与图表结束日按看的人的时区归日——看的人已设置时区用设置值，否则用其浏览器检测值。填 IANA 名称（如 `Asia/Shanghai`）或 `UTC`；`+08:00` 这类偏移、`EST` 这类缩写会被拒绝。
- 发现 Cursor CLI 账号登录（#23；上游 v27.2.1）：没有桌面端 IDE 也能用 Cursor Agent CLI 的账号登录——macOS 读该 CLI 的 Keychain 项，macOS／Linux／Windows 读其 `auth.json`——可用 `tokens cursor login --source cli` 显式选择；只有 API key 的 CLI 会话不能读取仪表盘用量。

### 修复

- Cursor 同步改为增量（#22；上游 v27.2.1）：CLI 从按修正窗与钟差回退的水位线只拉取近期增量，按事件标识合并且不丢历史，空增量不动缓存，冷缓存仍全量同步。
- 榜单改为整榜一次下发、在客户端定位当前用户（#22；上游 v27.2.1）；不再流式渲染，失败直接表现为 500，不再是断开的流。
- GitHub 限流不再清空资料页社交链接：只有两路 GitHub 请求都完整时才写入快照（#23；上游 v27.2.1）。
- 同步上游 v27.2.1 解析器修复（#23）：Devin 会话按 request ID 去重，扫描 Codex `.jsonl.zst` 日志；修正 Pi 与 DSH 少计、Codex compaction 计数、Cursor 跨事件快照重复计数与 DSH 负值。
- 同步上游 v27.2.1 的 Windows autosubmit 修复（#23），含随 CLI 打包的无窗启动器 `tokensw`。
- 转为私密时立即清除排行榜缓存（#23）：共享数据缓存与 en、zh-CN、ja 三个榜单地址同时失效，不再滞留。
- 资料页数据库抖动不再被折叠成缓存的 404：5xx 直接抛出、不入缓存（#23；上游 v27.2.1）。
- 设置页空状态图标居中（#22；上游 v27.2.1）。

### 变更

- **本版本要执行一次数据库迁移 `0028_add_user_timezone`（`users` 表新增可为空的 `timezone` 列），必须先迁移再上线。** Vercel Production 构建会先自动执行 `db:migrate` 再编译（`web/vercel.json`：仅 `VERCEL_ENV` 为 `production` 时执行，且 `main` 分支不自动部署）。自部署要在升级前手动执行 `DATABASE_URL=… bun run db:migrate`，再构建上线新 web 代码（`docs/deploy/self-host-production.md`）；Docker 升级按 `docs/deploy/docker/prod/README.md` 的发版流程在 web 容器内执行 `docker compose exec web bun run --cwd web db:migrate`。未迁移的库上会话解析不报错（时区降级为自动检测），但密码登录、设备轮询、团队相关查询与设置接口的时区读写（503）会出错，所以必须先迁移再上线。
- MCP 服务器名称默认不再扫描与上报（#22，#23；上游 v27.2.1）。用 `tokens mcp-names`、`settings.json` 的 `shareMcpServerNames` 或 `submit --include-mcp` 开启；`submit --dry-run --json` 打印与真实提交同源的载荷。服务端只存载荷带 `mcpServersOptIn: true` 的名称，旧 CLI 上报的名称被丢弃并在下一次本地提交清空已存列表；隐私页与文档页已说明该默认行为。
- 设置页撤销读令牌前新增确认弹窗（#22）：弹窗写明令牌立即失效——用它读取私密主页的徽章或嵌入卡片会显示「找不到」，直到换用新令牌。
- 本仓清单版本（Cargo workspace 与 `packages/cli*`）和钉版脚本 ref 分别推进到 `1.0.5` 与 `v1.0.5`，对应本仓 `v1.0.5` tag。本仓只发布 tag，没有 GitHub Release；这些版本与 ref 改动不改变 `/install.sh` 安装的上游二进制版本。

## [1.0.4] - 2026-10-25

### 新增

- 模型级推理速度用量：区分 Claude 服务端报告速度与 Codex 选择速度，贯穿 CLI 缓存、提交和 profile 数据，不改变 token 总量或计价（#14；上游 v27.1.5）。
- Profile 的 token 构成占比，以及当天用量、日详情和周期模型表中的推理速度档位；缺失速度仍保持未知（#15）。
- 通过原生提供商数据目录发现 Paseo 管理的 Claude Code 与 Codex CLI 会话，复用既有解析器和文件去重（#15）。
- 本仓 CLI 源码新增面向 Claude Code on the web 会话的 `tokens cloud submit` 和 `tokens cloud status`，采用哈希会话设备，并在 profile／设置页按提供商合并展示（#16）。通过 `/install.sh` 安装的二进制来自上游 Release，上游自 v27.1.4 起同样包含 `tokens cloud`。不支持 Codex cloud。服务端校验 `cloud_` key 与提供商／客户端对应关系，拒绝 backfill 和 replacement，强制设备名为 null、禁止改名、不接管 legacy 历史，也不覆盖账号的 MCP 列表。

### 修复

- 同步上游 v27.1.4 的 Antigravity CLI 修复：存在活跃 language server 时在 submit／autosubmit／serve 提交前同步，隐式同步 RPC 共用 60 秒预算，部分刷新失败时报告结果并保留缓存会话（#13）。显式同步在部分会话刷新失败时成功退出，发现失败或锁错误仍失败；同时包含 Windows 测试 helper 的 clippy 修复。
- Profile 使用官方 OMP 图标（#15）。
- 设备名掩码描述明确：名称不超过四个字符时只显示首字符，更长的名称保留首尾各两个字符。
- Cloud 配置文档改用本站提供的 `/install.sh`；该脚本默认安装上游 `missuo/tokens` 的最新 GitHub Release 二进制（当前为 v27.1.5，`tokens --version` 显示 27.1.5）。Token 设置改为指向 `tokens.camp`，提交要求设置 `TOKENS_API_URL=https://tokens.camp`，文档列出实际 GitHub 下载域名。

### 变更

- 通过 `web/vercel.json` 的 `git.deploymentEnabled` 关闭 `main` 的 Vercel Git 自动部署（#11）。Production 改为手动触发部署。
- 本地缓存格式从 8 升至 9（#14）。**降级到旧 CLI 会从会话日志重建本地缓存。** 若历史仅存在于新版缓存、源日志已删除，则无法从日志恢复；降级前请同时备份缓存与源日志。
- 本仓清单版本（Cargo workspace 与 `packages/cli*`）和钉版脚本 ref 分别推进到 `1.0.4` 与 `v1.0.4`，对应本仓 `v1.0.4` tag。本仓只发布 tag，没有 GitHub Release；这些版本与 ref 改动不改变 `/install.sh` 安装的上游二进制版本。

## [1.0.3] - 2026-10-17

对应提交 `a752960`，即 tokens.camp 上运行的 Production 版本。

### 新增

- 首个在 tokens.camp（https://tokens.camp）上线的生产版本。
- Vercel Hobby 部署路径（#9）。只有同时设置 REST URL 和 token 时才启用 Upstash 限流；自托管和 Docker 继续用进程内 10/60s 限流。Vercel Cron 可用 GET 调用每日维护路由。新增 Vercel Hobby 部署手册。

### 修复

- Upstash 认证限流的 key 按 `VERCEL_ENV` 分命名空间（缺省为 `local`），Preview 与 Production 不再共用一个桶（#10）。

### 变更

- README 顶栏按语言分成两行。`Changelog`、`Deploy`、`CLI` 打开英文文档；`更新日志`、`部署`、`手册` 打开中文文档。英文部署清单和 CLI 手册是 `docs/deploy/self-host-production.en.md` 与 `docs/deploy/tokens-cli-usage.en.md`。（#8）
- 文档的自定义域名章节使用 Vercel 项目名 `tokens`，Vercel 免费地址更正为 `tokens-blush.vercel.app`。

## [1.0.2] - 2026-10-13

### 新增

- 私密模式。`tokens login --private` 让账号离开公开排名，并打印一次性读令牌。设置页可以改回公开；提交令牌不能。
- 文档页增加私密模式说明，并写明 CLI 登录前要先在网站登录，再到 `/device` 填授权码。
- 本 fork 的 tag 更新日志。

### 变更

- 把上游解析器修复拣进 `1.0.x`：Pi 用量记到实际模型，Claude 1 小时缓存写入按 1 小时单价计，可在 `settings.json` 里剥离模型 ID 前缀。
- 用量图不再输出体积过大的 SVG 路径。
- README 不再写 CLI 与上游完全一致，不再推荐用 `bunx` 登录或提交，客户端数量改为目录中的 54 个。
- 已完成的 Teamboard 清单移到 `docs/archive/`。HTML demo 已删除。
- 脚本下载地址和包版本推进到 `v1.0.2`。

## [1.0.1] - 2026-09-21

### 新增

- Team、Group 和 Teamboard 随这个 tag 进入已发布版本线。
- 增加 Craft Agent 扫描，并支持 `WORKBUDDY_CONFIG_DIR`。

### 修复

- 用 cherry-pick 把 CLI 核心对齐到上游 `27.1.1`，不采用 `27.x` 版本号。
- Codex 不再把 exec 捕获计两次；提交解析器修订号为 3。
- Grok 会话区间只取一份日志。Command Code 的缓存 prompt token 只计一次。Antigravity 的限长读取不在 Windows 上启用。用量 helper 仍只在 macOS。
- 脚本下载地址推进到 `v1.0.1`。

## [1.0.0] - 2026-09-18

### 新增

- 本自托管 fork 的第一个 tag：邮箱密码登录，树里已有 Team 数据，中英文界面，紫色品牌标。
- 生产 Docker 资产、本地 Compose 参考副本和部署清单。
- 预安装脚本和常驻提交脚本，把 `TOKENS_API_URL` 固定到操作者自己的站。
- 文档页安装命令指向本站，登录和提交不使用 `brew services` 或 `bunx`。

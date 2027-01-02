Feature: CLI 按客户端来源与消息日期统计本地用量
  本地扫描不读取 Claude 网页、桌面、移动应用或 Projects 里的聊天。

  Scenario: 两个 Qoder 版本归入同一个客户端
    Given Qoder 和 Qoder CN 均记录了带计数的请求
    When CLI 扫描本地用量
    Then 这两个版本都归入 qoder
    And 同一请求出现在多个来源时不重复计数
    And 不同版本即使请求标识相同也分别计数

  Scenario: Qoder 多个来源对同一请求提供不同完整度的记录
    Given 一份记录只有用量和文件修改时间，另一份含请求实际发生时间
    When CLI 合并同一请求并按日计价
    Then 用量归到实际发生的日期，不随文件修改时间漂移
    And 明确报告的请求模型优先于会话的默认模型

  Scenario: 区分独立客户端及其记录格式
    Given 本地存在 kwwk 的 pi 格式用量和 TRAE CLI 会话
    When CLI 扫描本地用量
    Then kwwk 的用量归入 kwwk 而不是 pi
    And TRAE CLI 的用量归入 trae-cli 而不是 trae

  Scenario: TRAE CLI 不会用空增量屏蔽已记录的请求
    Given 子会话有 17 个实测 token，另有历史累计快照但没有本次增量
    When CLI 汇总该会话
    Then 保留这 17 个 token，不把历史累计归入本次用量

  Scenario: Codex 的压缩和重放不依赖记录完整写出日期
    Given 一次压缩请求已经记录用量，其后的快照只确认本轮没有新用量
    When CLI 汇总当前会话及其归档副本
    Then 压缩用量只计一次

  Scenario: 同一 TRAE 请求在归档与当前副本中使用不同用量记录
    Given 归档中的一个 17-token 请求也出现在当前副本的已计用量中
    When CLI 一起汇总这两个来源
    Then 该请求只计 17 token
    And 不同会话同一时刻的独立请求不因用量相等而合并

  Scenario: TRAE 的累计零值没有被最后一次空记录反证
    Given 同一会话的有效快照明确报告累计用量为零，最后一次用量对象为空
    When CLI 在逐响应记录与快照之间选择计数来源
    Then 保留快照的零值，不重复计入回退来源

  Scenario: kwwk 同毫秒的不同摘要不会因不完整副本而错位
    Given 同一会话有两次同毫秒摘要，分别消耗 20 和 3 个输入 token
    And 另一份副本将第一次摘要的用量记为零
    When CLI 同时读取两个副本
    Then 两次摘要的输入合计为 23 个 token

  Scenario Outline: 跨日会话按消息日期归账
    Given <客户端> 的一个会话含两个不同日期的带用量助手消息
    When CLI 汇总这两个日期的用量
    Then 各日只包含属于当天的消息用量

    Examples:
      | 客户端 |
      | Hermes |
      | Amp    |

  Scenario: 本地发现新的用量来源
    Given 本地存在带用量的 Copilot SDK session-state、Antigravity 桌面会话库及 T3 下的 Antigravity ACP 会话
    When CLI 扫描这些来源
    Then 每个来源的已记录用量计入对应客户端

  Scenario: Copilot 日志报告的输入已包含缓存
    Given SDK 将同一批输入的缓存读取和写入同时列在输入总量之内
    When CLI 汇总用量
    Then 每个输入 token 只计一次，缓存类别仍分别保留

  Scenario: 已取消的 Copilot 模型选择不再影响下一次请求
    Given 用户从指定模型切回自动选择
    When 后续请求没有报告具体模型
    Then CLI 不把该用量记到已取消的模型

  Scenario: pi 格式保留已上报速度
    Given 一条 pi 格式用量记录包含明确上报的推理速度
    When CLI 解析该记录
    Then 保留已上报速度且不改变总 token 数

  Scenario: 自动提交容忍调度抖动
    Given 上次自动提交已开始且正常结束
    When 下一次调度因轻微抖动提前到达允许窗口
    Then CLI 不会仅因上次提交的执行耗时而跳过本次提交
    And 相对日期筛选不会因为跨午夜的早醒而使用前一天

  Scenario: Cindy 下的原生会话归入原客户端
    Given Cindy 导入了一份累计 token 数相同但提供商名称已改写的 Codex 会话
    When CLI 同时扫描原会话和导入副本
    Then 该会话的用量只计一次，并保留原会话的提供商

  Scenario: 本地发现三种新增客户端的用量
    Given Mizar、Freehand 和 Mistral Vibe 分别在本地写入用量
    When CLI 扫描本地客户端
    Then 三份用量分别归入 mizar、freehand 和 vibe

  Scenario: Grok Build 在没有旧日志时仍统计 agent-host 快照
    Given 同一 Grok Build 会话只有 agent-host 用量快照和一份较旧的快照副本
    When CLI 冷扫后再次使用缓存扫描
    Then 两次均按较新的快照统计 grok 用量，不把旧副本当作新增用量

  Scenario: Grok Build 的部分统一日志不漏计快照和旧日志里的独立用量
    Given 同一 Grok Build 会话的快照、旧日志和统一日志记录了部分相同用量
    And 统一日志仅覆盖部分推理调用，旧日志还有更早的独立用量
    When CLI 汇总三个来源
    Then 已覆盖的调用只计一次并保留统一日志中的用量分项
    And 快照中未覆盖的用量和旧日志中的独立用量仍计入 grok

  Scenario: MiniMax Code 本地数据库与无头日志重叠时优先使用本地记录
    Given 同一 MiniMax Code 调用同时记录在本地 SQLite 和无头 JSONL 中
    And 数据库记录了该调用的实际费用与推理用量，两种来源也各有不重叠的调用
    When CLI 冷扫后再次使用缓存汇总
    Then 两次均只统计一次重叠调用并保留数据库的费用与推理用量
    And 两种来源独有的调用仍归入 mcode

  Scenario: MiniMax Code 重新扫描活动数据库而不计备份
    Given CLI 已扫描 MiniMax Code 的活动数据库，备份目录也留有历史副本
    When 应用提交一笔仍在 WAL 中的新用量后 CLI 再次扫描
    Then mcode 汇总包含新增用量且不计入备份中的记录

  Scenario: Lody 云端和本地 profile 的隔离会话归入原客户端
    Given Lody 的云端与本地配置分别保有受管理的会话及 Magpie 路由会话
    When CLI 扫描指定主目录下的已启用客户端
    Then 发现隔离目录中的用量并按原客户端归类
    And 不另设 Lody 客户端

  Scenario: Lody 中重复的 Codex 用量仍保留原生来源
    Given 同一 Codex 会话的用量出现在原生归档、Lody 和 Cindy 中，Lody 也有独立会话
    When CLI 同时扫描这些来源
    Then 重复用量只计一次并保留原生来源的提供商
    And Lody 中独立的 Codex 会话仍计入

  Scenario: Raven 统计本地调用遥测而不重计委派副本
    Given Raven 本地记录一次调用的用量、明确上报的零费用及一条重复的委派记录
    When CLI 扫描本地用量
    Then 调用只计入 raven 一次，推理用量不重复计入输出，零费用仍保留

  Scenario: Raycast Agents 使用本地账本而不重计嵌入的提供商会话
    Given Raycast Agents 的活动账本记录两笔用量相同但独立的调用增量
    And 应用内还有对应的 Codex 或 Claude 会话副本
    When CLI 同时扫描 Raycast Agents 和对应提供商客户端
    Then 两笔增量分别计入 raycast-agents，缓存用量仍分项统计
    And 应用内的提供商副本不另计为 Codex 或 Claude 用量

  Scenario: Alma 活动数据库的主会话及辅助调用均计入用量
    Given Alma 的本地数据库记录了主会话用量和仍在 WAL 中的辅助调用用量
    When CLI 扫描 Alma
    Then 主会话和辅助调用均计入 alma，已包含在输入或输出中的缓存或推理用量不重复计算

  Scenario: Orca 隔离会话归到 Antigravity CLI
    Given Orca 在隔离配置中写入 Antigravity CLI 会话
    When CLI 扫描 Antigravity CLI 用量
    Then 隔离目录的该会话归入 antigravity-cli

  Scenario: Antigravity 桌面数据库更新后刷新统计
    Given 本地已扫描桌面数据库并保存增量缓存
    When 桌面客户端写入新的用量
    Then 下次扫描包含新增用量
    And 未变化的重复扫描返回相同用量

  Scenario: 下次重扫未完整读取的 Antigravity CLI 数据库
    Given Antigravity CLI 数据库只有部分用量可读取
    When CLI 扫描该数据库
    Then 本次统计包含可读用量
    And 下次扫描重新读取该数据库

  Scenario: 手动添加 Cindy 路径也保留 Codex 原生归属
    Given 同一 Codex 累计用量同时出现在原生会话和 Cindy 中，Cindy 也有独立会话
    When CLI 在自动发现 Cindy 的同时扫描用户手动添加的 Cindy 路径
    Then 重复用量按原生来源计价且只计一次，独立会话保留
    And 调换附加路径顺序或使用缓存不会改变结果

  Scenario: Freehand 初始化或移除空 trace 后重新判定历史用量
    Given 一个没有 trace 的 Freehand 会话用旧版累计值计量
    When 创建空 trace 后再次扫描，再删除该目录并重扫
    Then 空 trace 存在时不计入旧累计值，删除后恢复旧累计值

  Scenario: Vibe 重复记录使用有清单依据的日期
    Given 同一笔 Vibe 用量出现在两个日志段，只有一个有带日期的清单
    When 扫描并交换两个日志段的文件名后再次扫描
    Then 用量只计一次且归入清单日期

  Scenario: Vibe 只提交已识别的模型和提供商
    Given Vibe 的活动模型是用户自定义配置名
    When 汇总 Vibe 会话用量
    Then 提供商使用明确记录的值或可信模型映射，证据缺失时为 unknown
    And 自定义配置名不会进入模型或提供商字段

  Scenario: Mizar 分支保留可读前缀
    Given 一个 Mizar 分支复制了父会话前缀，另有一个无关会话记录相同用量
    When 扫描所有会话，再移除父日志后扫描
    Then 父子共用的记录只计一次且独立会话仍单独计数
    And 父日志缺失时仍保留分支日志里的用量

  Scenario: Antigravity 日期资料读取不完整时保留可读用量
    Given 桌面版与 CLI 的对话库均有可读用量和部分不可读的日期资料
    When 扫描旧版缺表、现有表读取失败和修复后的数据库
    Then 缺可选表的旧库仍可复用扫描结果
    And 读取失败时保留可读用量，下次重试日期资料

  Scenario: Codex 环境路径与设置路径并用时保留原生归属
    Given 原生 Codex 会话或归档及其 Cindy 副本可读，另有独立会话
    When 自动发现与环境变量、设置文件的额外路径同时启用并交换附加路径顺序
    Then 冷扫和热扫均按原生来源计价，重复记录只计一次
    And 显式指定主目录时略过环境变量提供的路径

  Scenario: Vibe 跨根副本优先使用清单时间
    Given 同一个 Vibe 会话与记录跨两个扫描根可读，另有不同记录和无法证明相同的会话
    When 冷扫、热扫并交替新增或移除有效清单
    Then 重复用量只计一次并优先归入清单日期，与扫描根顺序无关
    And 仅扫描归档时保留可读用量，独立记录也保留

  Scenario: Vibe 归档清单提供日期但缺少计价归属
    Given 原会话有已知模型和提供商，同一条记录的归档副本有清单日期但缺少完整归属
    When CLI 交换扫描根顺序并进行冷扫、热扫和单根缓存重用
    Then 用量在清单日期只计一次，并按可信的模型和提供商组合计价
    And 单独扫描任一副本时使用其自身证据，未知和独立记录保留

  # Trace: test_antigravity_checkpoint_stale_cache_rebuilds_unchanged_databases
  Scenario: Antigravity CLI 分支与重试按响应去重
    Given 两个会话共享一个回答，且其中一个会话另有检查点和重试用量
    When CLI 冷扫和热扫这些会话
    Then 共用回答只计一次，独立的检查点与重试用量继续计入

  # Trace: codex_orphan_forks_reconcile_siblings_nested_archives_and_restored_parent
  Scenario: Codex 父会话缺失时只恢复一次共有历史
    Given 多个分支保有同一父会话历史，且父会话文件不可用
    When CLI 扫描这些分支，再恢复父会话文件并重扫
    Then 两次都只计一次父历史，并保留各分支的独立用量

  # Trace: zhanlu_parses_as_its_own_client_and_is_filtered_like_any_other
  Scenario: Zhanlu 的多个安装渠道不会重复计入共有用量
    Given Zhanlu 的两个渠道数据库都记录了同一笔用量
    When CLI 同时扫描这两个数据库
    Then 重复用量只计一次，并归入 Zhanlu

  # Trace: ada_counts_calls_once_and_rescans_after_cleanup
  Scenario: Ada 清理活动数据库后重新汇总用量
    Given Ada 本地数据库的会话与辅助记录含有重叠用量
    When CLI 汇总用量，再在 Ada 完成清理后重新汇总
    Then 同一消息只计一次，已清理记录不再计入用量

  # Trace: ada_replacement_requires_a_complete_scan_and_an_in_window_contribution
  Scenario: Ada 仅在完整扫描且窗口仍有用量时覆盖历史
    Given Ada 本地数据库可以完整读取，且目标窗口内仍有至少一条 Ada 用量
    When 用户预览 Ada 覆盖提交
    Then 预览包含保留的用量，并标记清除窗口内没有用量的日期
    But 如果数据库缺失或不能完整读取，或者窗口内没有 Ada 用量，CLI 在本地拒绝且不输出提交数据

  # Trace: later_page_error_cancels_an_earlier_inflight_page; availability_after_a_page_is_not_an_idle_sync
  Scenario: Cursor 不发布分页不完整的计费窗口
    Given Cursor 的计费分页仅提供了窗口的一部分
    When CLI 同步 Cursor 用量
    Then 同步报告失败，不用部分窗口替换已缓存的用量

  # Trace: report_graph_lists_zero_cost_usage_that_has_no_price; magpie_resolves_codex_after_dedup_and_refreshes_without_rollout_changes
  Scenario: 提交提示缺少价格的模型而不误报已定价路由
    Given 一笔用量没有报价，另一笔可由 Magpie 证据归因到已定价模型
    When CLI 生成提交用量及终端诊断
    Then 只有缺少报价的模型触发零费用提醒，不改变费用或提交内容

  Scenario: Codex 路由仅以唯一的成功响应归因
    Given Codex 日志含有已去重的 group 和 auto 路由用量，Magpie 有同一响应的成功记录
    When CLI 冷扫、热扫或在会话增量写入后再次扫描
    Then 总用量保持一致，按实际模型、提供商和有证据的费率归因
    And 真正上报的费用保留，错误、拒绝、身份缺失或冲突时不猜测
    And 只改变或移除 Magpie 日志时，结果随当前证据变化

  Scenario: Web 显示请求路由且响应身份留在本机
    Given Codex 路由已成功归因且用户提交其汇总
    When 已有客户端重新提交或读取个人模型列表
    Then 实际模型保留可选请求路由，旧有用量仍可读取
    And 响应身份、本地路径、日志和密钥不进入提交或个人模型列表

  Scenario: Codex 不跨有冲突的轮次关联响应
    Given Codex 依次写入轮次、响应身份和 token_count，三者的明确轮次可能冲突
    When 消费分段写入的会话并再次扫描已缓存结果
    Then 轮次冲突时保留原路由和用量，轮次一致或无冲突证据时可关联响应

  Scenario: Magpie 的异常账本行也参与响应去重
    Given Magpie 的成功记录和类型不合规的记录具有同一个可读响应 ID
    When CLI 以两个顺序分别扫描，或扫描含 Windows 盘符路径的归因候选
    Then 两种顺序均保留原路由，盘符路径不进入提交预览

  Scenario: 旧 Codex 客户端重交保留已确认归因
    Given 新 CLI 已提交同设备同日且已归因的 Codex 用量
    When 旧 CLI 先重交等量，再重交更大的路由汇总
    Then 已确认的模型、费用和路由保留，净新增用量单列
    And 响应身份和本地路径不进入提交或公开模型列表

  Scenario: 旧 Codex 混合重交保留普通模型新增用量和费用
    Given 同一设备当天的 Codex 路由已经归因到实际模型并计费
    When 旧 CLI 重交原路由以及新增或增加的普通模型用量
    Then 实际模型的归因和费用保留，普通模型按已报告的用量和费用计入
    And 只有无法辨认归属的新增用量进入未知模型，重试不重复记账

  Scenario: 旧 Codex 连续重交按同一用量行核对费用
    Given 同一设备已保存带路由归因的 Codex 日用量
    When 旧版 CLI 在同一天提交新增用量且其他模型行的估价发生变化
    Then 已确认的费用和可识别的新增费用都保留
    And 未增长的路由估价差不会计入新用量
    And 重试或调换模型行顺序不会重复入账

  Scenario: 旧 Codex 首次重交保留独立新增路由费用
    Given 同一设备当天只有新版 Codex 用量，历史模型可能对应直连和多条请求路由
    When 旧版首次重交并新增具有报价的独立路由
    Then 根据关联行的全部用量分项和消息识别历史重叠
    And 保留已确认费用并计入可证实的独立新增费用
    And 等量重交后再增长、直接增长及换序重试的结果一致

  Scenario: 旧 Codex 首次重交计入可证实的同名直连费用
    Given 同设备同日的新版模型有多个路由消息，并保留已纠正的费用
    When 旧版首次重交该模型和分项可证实不与历史重叠的同名直连
    Then 已纠正费用和可证实的新增报价均保留
    And 单条消息的全部用量分项必须能由同一个候选历史模型覆盖才可能重叠
    And 扣除该消息后，同组模型的用量须同时容纳共享和专用路由及其余非零历史消息
    And 每份模型用量只能被占用一次，无法排除重叠时保留历史价格
    And 当日仅新增一条消息时，该消息的全部分项必须能放入同一个候选行并保留必要的历史消息
    And 扣除唯一增量后，各模型分组仍须独立覆盖历史消息和全部用量分项
    And 当唯一承载行已有历史消息时，只有旧端能区分历史报价和新增报价才计新增费用
    And 大量路由关联时仍检查必需消息及各分项的最低用量
    And 余下用量仍须覆盖全部历史，多条消息存在重叠可能时不另猜价
    And 直接增长、等量后增长及换序重试结果一致

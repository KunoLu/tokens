Feature: 公开用量接口与历史归档
  历史归档与扫描用量分开，公开接口只提供站点公开的扫描用量。

  Scenario: 匿名读取本站公开用户的用量
    Given 一个公开用户有扫描用量
    When 访客调用资料、汇总、每日用量或模型接口
    Then 接口返回对应的扫描用量
    And 跨域请求无需 API Key
    And 手机文档中的各条命令可完整阅读和复制

  Scenario: 匿名查询私密账号
    Given 一个私密账号
    When 访客查询该账号的公开用量
    Then 接口返回 404

  Scenario: 匿名查询封禁账号
    Given 一个封禁账号
    When 访客查询该账号的公开用量
    Then 接口返回 404

  Scenario: 与已扫描用量或其他归档重叠时拒绝替换
    Given 一个归档日期已被同客户端的扫描用量或其他归档覆盖
    When 用户尝试导入同一天的历史数据
    Then 归档接口返回 409
    And 保留已有的归档

  Scenario: 发布新的扫描用量后隐藏重叠归档日
    Given 一个账号有两天的导入归档
    When 其中一天后来由同一客户端扫描覆盖
    Then 个人主页只展示未覆盖的归档日
    And 排名用量只统计扫描数据

  Scenario: 同一天的并发归档只接受一份
    Given 一个用户尚未归档那一天同一客户端的用量
    When 两次不同来源的归档写入同时到达
    Then 一次写入成功，另一次返回 409
    And 同一来源重交只替换其原归档

  Scenario: 同一 IP 的公开用量请求共享限额
    Given 一个访客从同一 IP 查询公开用户
    When 在一分钟内访问公开用量接口 61 次
    Then 最后一次请求返回 429
    And 另一 IP 仍可查询

  Scenario: 导入本机 Claude 统计并预览或上传
    Given 一个合成 Claude 统计缓存和可以验证的重叠日志
    When 用户先预览，再显式上传历史归档
    Then 预览不写入服务端
    And 上传只保存早于扫描起点的归档
    And 只保留可验证的窗口缓存总量

  Scenario: 同日仅覆盖部分客户端时保留可拆分归档
    Given 同一天导入 17 个 Claude token 和 43 个 Codex token
    When 一台设备扫描到 Claude 用量，另一台设备只扫描不同日期
    Then 个人主页仍显示该日 43 个 Codex token
    And 该归档来源的不可拆窗口缓存隐藏
    When 又一台设备扫描到同日的 Codex 用量
    Then 个人主页隐藏该日归档

  Scenario: 新旧 Kilo 客户端键共享归档覆盖
    Given 扫描或另一来源已有同日 Kilo 用量
    When 用户通过等价的旧或新 Kilo 客户端键导入同日
    Then 归档接口返回 409
    And 不同客户端同日仍能归档
    And 后到扫描覆盖归档中的两个 Kilo 键

  Scenario: 同来源替换时日明细与窗口来自同一版本
    Given 旧归档在一月一日记录 17 个 token 和窗口 100 个缓存 token
    When 用户在主页读取期间替换为一月二日的 42 个 token 和窗口 200 个缓存 token
    Then 页面只看到完整的旧版本或完整的新版本
    And 替换完成后新请求看到完整的新版本

  Scenario: 零用量客户端不应挡住其他客户端的真实历史
    Given 同日扫描记录只有 Claude 用量
    When 真实 CLI 导入全零 Claude 和 43 个 Codex token
    Then 归档成功且用量与只导入 Codex 一致
    And 其他来源同日的真实 Codex 归档返回 409

  Scenario: 混合扫描中的零用量客户端不覆盖历史
    Given 同日已归档 17 个 Codex token
    When 后到扫描含真实 Claude 用量和全零 Codex
    Then 主页仍显示 17 个归档 token

  Scenario: 后到的纯缓存扫描覆盖统计窗口内无日明细的一天
    Given Claude 归档包含 17 个日用量 token 和 100 个窗口缓存 token
    And 窗口内的纯缓存日期没有日明细
    When 另一设备扫描并提交该日的 100 个缓存 token
    Then 主页只显示 17 个未覆盖的归档 token
    And 重新归档或先扫描后归档得到相同结果
    And 不同客户端或窗口终点的扫描保留原窗口缓存

  Scenario: 首笔非零日之前的纯缓存日也须去重
    Given 统计归档在一月一日只有缓存且一月二日有 17 个历史 token
    When 另一台设备扫描并提交一月一日的 100 个缓存 token
    Then 个人主页保留 17 个历史 token 且只显示一次缓存
    And 重交或交换提交顺序后结果相同

  Scenario: 不同真实导入来源的纯缓存日重叠必须拒绝
    Given Claude 统计窗口与另一导出存在同日同客户端缓存
    When 依次导入两种真实导出
    Then 第二次导入返回 409 且首份归档不变
    And 交换顺序或并发导入均只接受一份

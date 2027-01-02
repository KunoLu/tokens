Feature: 网站接收客户端用量与解析修正
  # Trace: web/src/lib/validation/submission.test.ts；提交校验与日用量合并契约，不运行生产数据库。

  Scenario Outline: 接收新客户端的第 1 版用量
    Given 有一份 <客户端> 的第 1 版日用量
    When 提交方提交这份用量
    Then 网站接受该客户端标识与用量

    Examples:
      | 客户端         |
      | qoder          |
      | kwwk           |
      | trae-cli       |
      | mizar          |
      | freehand       |
      | vibe           |
      | raven          |
      | raycast-agents |
      | alma           |
      | new-api        |
      | zhanlu         |
      | ada            |

  Scenario Outline: 新解析版本纠正同一设备的日用量
    Given <客户端> 的第 1 版解析将 3000 个 token 记在同一天
    When 同一设备用第 2 版重新提交当天的 1000 个 token
    Then 当天该客户端的计数为 1000
    And 重放第 1 版不会恢复到 3000

    Examples:
      | 客户端 |
      | hermes |
      | amp    |

  Scenario Outline: 未识别的修订不能覆盖已存用量
    Given 网站最高支持 <客户端> 的第 2 版解析
    When CLI 提交第 3 版用量
    Then 网站拒绝提交

    Examples:
      | 客户端 |
      | hermes |
      | amp    |

  Scenario: 接收 Antigravity CLI 第 3 版并纠正重复用量
    Given 同一设备已提交 Antigravity CLI 第 2 版用量
    When 该设备提交去重后的第 3 版用量
    Then 网站接受第 3 版及其较低的用量
    And 重放第 2 版不会恢复较高的用量

  Scenario: 拒绝未知的 Antigravity CLI 第 4 版
    Given 网站最高支持 Antigravity CLI 的第 3 版解析
    When CLI 提交第 4 版用量
    Then 网站拒绝提交

  Scenario: 同一设备显式纠正 Codex 历史重复用量
    Given 同设备已有重复计入的 Codex 用量和其他客户端的历史
    When 普通提交因本机日志缺失报告更少用量
    Then 已存的历史用量保留
    When 使用明确客户端和起止日期的替换提交纠正 Codex
    Then 可以降低指定窗口内已存的 Codex 用量
    And 窗口内该客户端未重新提交的日期从原设备记录移除
    And 窗口外、其他客户端与其他设备的用量保留

  Scenario: 文档展示 Codex 替换的范围与缺日后果
    Given 用户打开英文或简体中文使用文档
    When 查看历史用量纠正的命令
    Then 命令指定 Codex 与起止日期
    And 用户可看到窗口内缺少本地用量会删除原设备的对应记录

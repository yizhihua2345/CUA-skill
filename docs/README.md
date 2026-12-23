# 文档索引

| 文件 | 内容 | 说明 |
| --- | --- | --- |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | 架构设计（S0 骨架版 v0.1.0） | 模块边界、关键流程、18 接口→代码符号映射、依赖台账、**文档缺口 G1–G9**、GitHub 调研借鉴、S1 待办、验证清单 |
| [`INTERFACES.md`](INTERFACES.md) | 接口规范速查 | 18 个内部接口的签名 / JSON 示例 / 错误码 / 代码位置；7 类事件；8 个 MCP 工具 + 4 个资源；14 项错误码总表 |
| `spec/2-1_需求规格说明书.docx` | 需求规格说明书（原文） | 2026-12-23 自飞书知识库「CUA-skil」下载 |
| `spec/2-2_接口设计说明书.docx` | 接口设计说明书 V1.1（D2 冻结基线，原文） | 同上 |
| `spec/2-4_数据库说明书.docx` | 数据库说明书（原文） | 同上 |
| `spec/3_项目计划与项目管理计划.docx` | 项目计划（原文） | 同上 |
| `spec/4_系统设计文档.docx` | 系统设计文档（原文） | 同上 |
| `spec/5_技术规范文档.docx` | 技术规范文档（原文） | 同上 |
| `spec/extracted/*.txt` | 6 份原文的纯文本提取（便于 grep / 引用） | 由 `word` skill 的 `read.py -d 0` 生成，与原文一一对应 |

## 阅读顺序建议

1. `README.md`（仓库根）→ 了解怎么跑；
2. `ARCHITECTURE.md` §2–§4 → 了解系统如何分层、主链路如何走；
3. `INTERFACES.md` → 写代码 / 联调时查字段与错误码；
4. `ARCHITECTURE.md` §9「文档缺口」→ 评审时要拍板的 9 条（G1–G9）；
5. `skills/CATALOG.md` → 技能清单与复合技能规划（C01 已提供，C02–C11 待写）。

## 文件与上游文档的对应关系

| 上游文档 | 落地代码 / 资产 |
| --- | --- |
| 2-1 需求（FR / NFR / 验收指标） | `skills/`、`tasksets/`、`eval/metrics.py` |
| 2-2 接口（18 接口、MCP、错误码、事件、span） | `runtime/src/**`、`perception/**`、`schemas/**` |
| 2-4 数据库（14 表、3 视图、冻结触发器） | `deploy/sql/schema.sql` |
| 4 系统设计（分层、线程模型、恢复决策表） | `runtime/src/runtime/*`、`perception/*`、`ARCHITECTURE.md` §4/§8 |
| 5 技术规范（依赖白名单、目录 §13、退出码） | `runtime/Cargo.toml`、`deploy/requirements.txt`、`deploy/bootstrap.py`、`deploy/repro.ps1` |
| 3 项目计划（D1–D10 里程碑、验收分级） | `ARCHITECTURE.md` §12 完成度矩阵（S0 = D2） |
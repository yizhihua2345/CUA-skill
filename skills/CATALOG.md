# 技能库目录（CATALOG）

> 规范：技能定义以 JSON 文件为准（`skills/<domain>/<skill_id>.json`），本文件只做索引与规划。
> 技能 ID 命名 `<domain>.<snake_case>`，版本为语义化版本 `major.minor.patch`，结构见 `schemas/skill-node.schema.json`。

## 1. 基础技能（base）

《2-1 需求规格说明书》要求的基础技能 5 个已全部提供；另加 2 个供复合技能引用的适配算子。

| # | skill_id | 名称 | 版本 | 文件 | 说明 |
|---|----------|------|------|------|------|
| 1 | `app.launch` | 启动应用 | 1.0.0 | `base/app.launch.json` | 启动应用并等待主窗口就绪 |
| 2 | `ui.click` | 点击元素 | 1.0.0 | `base/ui.click.json` | UIA 优先，视觉 / 坐标兜底 |
| 3 | `ui.type_text` | 输入文本 | 1.0.0 | `base/ui.type_text.json` | 向焦点或指定输入框输入文本 |
| 4 | `fs.list_dir` | 读取目录列表 | 1.0.0 | `base/fs.list_dir.json` | 列目录（名称 / 大小 / 时间） |
| 5 | `fs.move_file` | 移动文件 | 1.0.0 | `base/fs.move_file.json` | 移动单个文件，可选覆盖 |
| S1 | `fs.ensure_dir` | 确保目录存在 | 1.0.0 | `base/fs.ensure_dir.json` | 适配算子：按 `$date` 建子目录 |
| S2 | `fs.group_by_date` | 按日期分组 | 1.0.0 | `base/fs.group_by_date.json` | 适配算子：按 modified/created 分组 |

## 2. 复合技能（composite）

验收要求：**复合技能 ≥ 10 个**（D7 冻结前完成）。当前已提供 1 个样例（《2-2》§3.1 原样），其余为规划清单。

| # | skill_id | 名称 | 场景 | 状态 | 说明 |
|---|----------|------|------|------|------|
| C01 | `file.archive_by_date` | 按日期归档文件夹 | file_management | 已提供 v1.2.0（`file_management/file.archive_by_date.json`） | n1 列目录 → n2 按日期分组 → n3 建目录 → n4 循环移动；检查点 `before:n3` / `before:n4` |
| C02 | `file.archive_by_type` | 按扩展名归档 | file_management | 规划 | 按后缀分到 文档 / 图片 / 压缩包 / 其他 |
| C03 | `file.clean_empty_dirs` | 清理空目录 | file_management | 规划 | 递归删除空子目录，依赖 `fs.list_dir` + `fs.remove_dir` |
| C04 | `file.batch_rename` | 批量重命名 | file_management | 规划 | 前缀 / 序号 / 日期模板 |
| C05 | `file.duplicate_scan` | 重复文件扫描 | file_management | 规划 | 按名称 + 大小分组输出候选清单 |
| C06 | `file.zip_by_type` | 按类型打包 | file_management | 规划 | 分组后压缩为 zip |
| C07 | `doc.batch_fill_template` | 批量填充模板 | office_doc | 规划 | 读取清单逐份替换占位符并另存 |
| C08 | `doc.keyword_replace` | 关键词批量替换 | office_doc | 规划 | 打开文档替换并另存（`ui.click` + `ui.type_text`） |
| C09 | `doc.merge_tables` | 合并多表 | office_doc | 规划 | 合并同目录表格文件 |
| C10 | `doc.export_pdf` | 批量导出 PDF | office_doc | 规划 | 另存为 PDF 到目标目录 |
| C11 | `doc.weekly_summary` | 生成周报摘要 | office_doc | 规划 | 读文件 → 写摘要 → 保存 |

> 提示：C02–C11 编写时应沿用 C01 的结构约束（≥2 节点、≥2 检查点 `before:<node>`、`recovery` 三段式、`meta.scenes/tags`），
> 并通过 `python deploy/bootstrap.py --import-skills` 的轻量校验与 Rust `IF-S01 validate_skill` 的完整校验。
> `office_doc/` 目前为空占位目录，待 C07–C11 落地后放入对应 JSON。
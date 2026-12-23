# CUA-Skill 接口规范速查（D2 冻结基线 → 代码）

| 项 | 内容 |
| --- | --- |
| 基线 | 《2-2 接口设计说明书》V1.1（2026-12-23 D2 冻结）；字段级原文以 `docs/spec/extracted/2-2_接口设计说明书.txt` 为准 |
| 作用 | 编码可直接查的速查表：签名、JSON 示例、错误码、**代码位置（S0 状态）** |
| 相关 | [`ARCHITECTURE.md`](ARCHITECTURE.md)（模块与流程）、`schemas/*.schema.json`（机器可读模式） |

## 0. 通用约定

- **消息**：JSON（UTF-8）；时间戳 ISO 8601 带时区（Asia/Shanghai，`+08:00`）；所有模式带 `schema_version: "1.0"`；接收方忽略未知字段。
- **标识**：`task_id`、`execution_id`、`node_id`、`skill_id@version`、`trace_id`/`span_id`。
- **统一错误信封**（`schemas/error-envelope.schema.json`）：

  ```json
  {"error": {"code": "ELEMENT_NOT_FOUND", "message": "未找到元素", "retryable": true, "detail": {"node_id": "n3"}}}
  ```

  14 项冻结错误码见 §10；`INTERNAL_ERROR` 仅实现层兜底（不属于总表）。
- **幂等**：只读（读树、截图、检索）天然幂等；写操作以幂等键 `task_id + node_id + attempt` 保证重试安全。
- **跨进程**：
  - MCP（对外，IF-M01）：JSON-RPC 2.0 over stdio，**NDJSON**（每行一条消息）；
  - Rust ↔ Python 感知桥（内部）：NDJSON，请求 `{"schema_version","id","trace_id","method","params"}` → 响应 `{"schema_version","id","trace_id","ok","result" | "error"}`，方法名见 §2 各接口「桥方法」。

## 1. 接口总表（18 个内部接口）

| 编号 | 名称 | 签名 | 提供方 | 代码位置（S0） |
| --- | --- | --- | --- | --- |
| IF-P01 | 截图采集 | `capture(region)` | 感知 | `perception/screenshot.py::ScreenshotService.capture` |
| IF-P02 | 可访问性树 | `get_tree(window, max_depth=6)` | 感知 | `perception/uia.py::AccessibilityService.get_tree` |
| IF-P03 | 元素定位 | `locate(query)` | 感知 | `perception/locator.py::LocatorService.locate` |
| IF-P04 | 视觉理解 | `describe(image_path, prompt_template, options)` | 感知 | `perception/vision.py::VisionAdapter.describe` |
| IF-P05 | 状态识别 | `recognize_state(ctx)` | 感知 | `perception/state.py::StateRecognizer.recognize_state` |
| IF-S01 | 技能校验 | `validate_skill(json)` | 技能库 | `runtime/src/skills/validator.rs::validate_skill` |
| IF-S02 | 技能注册 | `register_skill(json)` | 技能库 | `runtime/src/skills/registry.rs::SkillRegistry::register_skill` |
| IF-S03 | 技能检索 | `search(query, top_k=5)` | 技能库 | `runtime/src/skills/search.rs::search` |
| IF-S04 | 技能实例化 | `instantiate(skill_id, version?, params)` | 技能库 | `runtime/src/skills/instantiator.rs::instantiate` |
| IF-O01 | 任务解析 | `parse_task(text)` | 编排 | `runtime/src/runtime/task.rs::parse_task` |
| IF-O02 | 规划 | `plan(task)` | 编排 | `runtime/src/runtime/planner.rs::plan` |
| IF-O03 | 执行 | `execute(graph, ctx)` | 编排 | `runtime/src/runtime/executor.rs::Executor::execute` |
| IF-O04 | 检查点 | `save_checkpoint / restore` | 编排 | `runtime/src/checkpoint/mod.rs::CheckpointManager` |
| IF-R01 | 恢复决策 | `decide_recovery(event)` | 恢复 | `runtime/src/runtime/recovery.rs::decide_recovery` |
| IF-E01 | 评测运行 | `run_eval(taskset, config)` | 评测 | `eval/runner.py::run_eval` |
| IF-E02 | 统计 | `compute_metrics(results)` | 评测 | `eval/metrics.py::compute_metrics` |
| IF-T01 | 追踪上报 | OTel span API | 观测 | `runtime/src/observe/mod.rs` |
| IF-M01 | MCP 协议 | MCP over stdio | MCP 服务器 | `runtime/src/mcp/server.rs::McpServer` |

---

## 2. 感知接口（`perception/`）

### IF-P01 截图采集 — `capture(region)`

```json
{"path": "screenshots/<task_id>/<seq>.png",
 "timestamp": "2026-12-23T09:30:00+08:00",
 "resolution": [2560, 1600],
 "seq": 12}
```

- `region`：`"full"` 或区域对象。**《2-2》写 `{x,y,w,h}`；MCP `capture_screen` 用 `{x,y,width,height}` —— 代码两种键名都接受**（见 ARCHITECTURE G9）。
- 按任务内序号编号；`seq` 从 1 递增。
- 错误：`CAPTURE_FAILED`（可重试；不抛未包装异常中断执行器）、`INVALID_ARGUMENTS`（region 非法）。
- 代码：`ScreenshotService.capture(region="full", task_id="default") -> CaptureResult`；桥方法 `perception.capture`。
- 依赖：Pillow `ImageGrab`（函数内延迟导入；本机实测可用）。

### IF-P02 可访问性树 — `get_tree(window, max_depth=6)`

```json
{"root": {"name": "文件资源管理器", "control_type": "Window", "bbox": [0, 0, 1920, 1080],
          "enabled": true, "node_path": "uia://Window/0/0",
          "children": [
            {"name": "下载", "control_type": "ListItem", "bbox": [120, 300, 260, 340],
             "enabled": true, "node_path": "uia://ListItem/2/1", "children": []}
          ]},
 "truncated": false,
 "fetched_at": "2026-12-23T09:30:01+08:00"}
```

- `window`：`{hwnd}` 或 `{title}`（缺省前台窗口）；`bbox = [left, top, right, bottom]`；`max_depth` 缺省 6。
- 大树截断 `truncated: true`；`expand(node_path)` 二次展开 —— **TODO(S1)**（`uia.py` 当前抛 `NotImplementedError`）。
- 错误：`WINDOW_NOT_FOUND`、`UIA_COM_ERROR`（均可重试）。
- 代码：`AccessibilityService.get_tree(window=None, max_depth=None) -> TreeResult`；桥方法 `perception.get_tree`。依赖 `uiautomation`（已安装 2.0.29；`get_tree` 实测读到前台窗口）。

### IF-P03 元素定位 — `locate(query)`

```json
// query
{"name": "下载", "control_type": "ListItem", "container": "文件列表区域",
 "description": "可选：视觉描述", "bbox": [120, 300, 260, 340], "strategy": "uia_first"}

// result
{"method": "uia", "confidence": 0.93, "bbox": [120, 300, 260, 340],
 "element_ref": "uia://Window/0/0/ListItem/2/1", "elapsed_ms": 180,
 "candidates": [], "schema_version": "1.0"}
```

- `strategy ∈ {"uia_first"（默认）, "vision", "coordinate"}`；`uia_first`：UIA → 视觉兜底（截图 + `describe`）→ 坐标兜底（用 `query.bbox`）。
- `confidence < 0.6` 视为定位存疑，触发状态复核（由上层执行器处理）。
- 错误：`ELEMENT_NOT_FOUND`（可重试）、`AMBIGUOUS_MATCH`（不可重试；`detail.candidates` 带候选 `[{name, control_type, bbox, node_path}]`）。
- 代码：`LocatorService.locate(query, task_id="default") -> LocatorResult`、`find_matches(root, query)`（name 包含忽略大小写 + control_type 精确忽略大小写）；桥方法 `perception.locate`。

### IF-P04 视觉理解 — `describe(image_path, prompt_template, options)`

```json
// options: {"timeout_s": 15, "budget_left": 3}
{"candidates": [{"label": "确定按钮", "bbox": [900, 500, 980, 530], "confidence": 0.81}],
 "summary": "弹出对话框，询问是否覆盖文件",
 "model": "qwen2.5-vl-7b-int4", "elapsed_ms": 6200, "tokens": 812,
 "schema_version": "1.0"}
```

- 端点：`POST http://127.0.0.1:11434/v1/chat/completions`（Ollama OpenAI 兼容）；模型 `qwen2.5-vl-7b-int4`；`temperature=0`、`stream=false`；图像 base64（data URL）。
- 提示词模板：`prompts/locate_v1.txt`（要求模型**只输出 JSON**：`candidates[].label/bbox/confidence` + `summary`）；`vision.py::_parse_model_content` 解析，失败降级为摘要文本。
- 错误：`VISION_TIMEOUT`（可重试 → 执行器降级坐标兜底）、`VISION_BUDGET_EXHAUSTED`（不可重试）、`INVALID_ARGUMENTS`（模板不存在 / 图片不可读）。
- 预算：调用计数写 `budget_ledger`（`kind ∈ vision_local | vision_cloud | tokens`）—— **TODO(S1)**；云备份启用条件：本地超时率 > 30% 且预算未耗尽。
- 代码：`VisionAdapter.describe(image_path, prompt_template="locate_v1.txt", options=None) -> VisionResult`；桥方法 `perception.describe`。**已联调**：Ollama 0.40.25 + `qwen2.5-vl-7b-int4`（首次加载约 16.6 s，超过默认 `vision_timeout_s=15`，冷启动需预热或调大 `CUASKILL_VISION_TIMEOUT_S`）。

### IF-P05 状态识别 — `recognize_state(ctx)`

```json
// ctx: {"tree": {...TreeResult...}, "screenshot": "可选 path"}
{"state_tags": ["modal_dialog_open", "target_window_focused"],
 "dialog": {"title": "确认删除", "buttons": ["是", "否"]},
 "detected_at": "2026-12-23T09:30:02+08:00",
 "schema_version": "1.0"}
```

- `state_tags` 为**封闭枚举（8 个）**：`modal_dialog_open`、`window_focus_lost`、`element_missing`、`element_appeared`、`input_enabled`、`input_disabled`、`task_window_closed`、`target_window_focused`；新增标签须升 schema 版本（`perception/models.py::STATE_TAGS`）。
- `dialog` 无对话框时为 `null`。
- 代码：`StateRecognizer.recognize_state(ctx) -> StateResult`（目前基于树规则；视觉复核 TODO(S1)）；桥方法 `perception.recognize_state`。

---

## 3. 技能库接口（`runtime/src/skills/`）

### SkillNode 结构（《2-2》§3.1，样例见 `skills/file_management/file.archive_by_date.json`）

```json
{"schema_version": "1.0", "skill_id": "file.archive_by_date", "name": "按日期归档文件夹",
 "version": "1.2.0", "kind": "composite",
 "params": [
   {"name": "source_dir", "type": "path", "required": true},
   {"name": "target_dir", "type": "path", "required": true},
   {"name": "date_field", "type": "enum", "options": ["modified", "created"], "default": "modified"},
   {"name": "max_files", "type": "int", "default": 500, "min": 1, "max": 5000}],
 "preconditions": [{"type": "dir_exists", "param": "source_dir"}, {"type": "no_modal_dialog"}],
 "graph": {
   "nodes": [
     {"id": "n1", "skill": "fs.list_dir",     "params": {"dir": "$source_dir"}},
     {"id": "n2", "skill": "fs.group_by_date", "params": {"field": "$date_field"}},
     {"id": "n3", "skill": "fs.ensure_dir",   "params": {"path": "$target_dir/$date"}},
     {"id": "n4", "skill": "fs.move_file",    "params": {"src": "$item.path", "dst": "$target_dir/$date/"}}],
   "edges": [{"from": "n1", "to": "n2"}, {"from": "n2", "to": "n3"}, {"from": "n3", "to": "n4", "loop": true}],
   "checkpoints": ["before:n3", "before:n4"]},
 "postconditions": [{"type": "dir_exists", "param": "target_dir"},
                    {"type": "source_dir_empty_or_reduced", "param": "source_dir"}],
 "recovery": {"retry": {"max": 3, "backoff_s": 2},
              "fallback": ["vision_locate", "coordinate_locate"], "checkpoint_restore": true},
 "meta": {"scenes": ["file_management"], "tags": ["archive", "date"], "author": "team"}}
```

约定：`$param` 引用参数；循环局部变量 `$date`、`$item`（及 `group`、`index`）来自上一节点产物，**无需声明**（`LOOP_LOCALS`）；检查点写作 `before:<node_id>`；`kind=base` 用 `actions`（动作序列），`composite` 用 `graph`。机器可读模式：`schemas/skill-node.schema.json`。

### IF-S01 技能校验 — `validate_skill(json)`

```json
{"ok": true}
{"ok": false, "errors": [{"field": "params[2].type", "message": "枚举缺少 options"}]}
```

校验项：必填字段（`schema_version/skill_id/name/version/kind`）、`kind` 合法、语义化版本、参数类型（`path|int|enum|string|bool`）与边界/枚举 options、重复参数名、条件语法、composite ≥ 2 节点且边端点存在、检查点 `before:<node>` ≥ 2 且指向存在的节点、base `actions` 非空且每项有 `type`、`$param` 引用已声明（循环局部变量放行）；`skill_id` 形如 `domain.snake_case`。

- 代码：`validate_skill(&Value) -> Result<SkillNode, Vec<FieldError>>`；`FieldError{field, message}`；CLI `cuaskill skill validate <file>`。
- Python 轻量镜像：`deploy/bootstrap.py::validate_skill_lite`（导入时用；完整校验以 Rust 为准）。

### IF-S02 技能注册 — `register_skill(json)`

```json
{"skill_id": "file.archive_by_date", "version": "1.2.0", "registered_at": "2026-12-23T10:00:00+08:00"}
```

- 同 `(skill_id, version)` 重复 → `DUPLICATE_VERSION`（不可重试）。
- 单事务：`validate → sha256(canonical JSON) → 查重 → INSERT skill_versions`；
- `checksum`：JSON `sort_keys`、紧凑分隔符后的 SHA-256（Python `bootstrap._checksum` 同算法）；
- 注册成功触发向量嵌入更新（`embeddings` 表）—— **TODO(S1)**。
- 代码：`SkillRegistry::register_skill(&mut self, &Value) -> AppResult<RegisterResult>`。

### IF-S03 技能检索 — `search(query, top_k=5)`

```json
{"results": [{"skill_id": "file.archive_by_date", "name": "按日期归档文件夹",
              "version": "1.2.0", "kind": "composite", "score": 0.87}]}
```

- 混合打分：`score = 0.7 × 关键词分 + 0.3 × 向量分`（向量不可用时仅关键词分；`embeddings` 查询为 **TODO(S1)**）；
- **延迟 < 200ms**；无结果返回空数组 `{"results": []}`（不报错）；`top_k` 缺省 5。
- 代码：`search(conn: &Connection, query: &str, top_k: usize) -> AppResult<Vec<SearchHit>>`；`SearchHit{skill_id,name,version,kind,score}`。

### IF-S04 技能实例化 — `instantiate(skill_id, version?, params)`

```json
{"ok": true,
 "plan": {"skill_id": "file.archive_by_date", "version": "1.2.0", "kind": "composite",
          "params": {"source_dir": "...", "target_dir": "...", "date_field": "modified", "max_files": 500},
          "graph": {"nodes": [], "edges": [], "checkpoints": ["before:n3", "before:n4"]},
          "actions": []},
 "errors": []}

{"ok": false, "plan": null, "errors": [{"field": "params.max_files", "message": "..."}]}
```

- 校验：required 缺参、类型不符、枚举越界、数值范围、**`path` 必须在隔离测试目录 `test_dir` 内（拒绝 `..` 与越界）**、未声明的多余参数报错；缺省参数用 `default` 填充。
- **纯计算，不触碰文件系统**；`version` 省略时取最新版本。
- 代码：`instantiate(conn, skill_id, version: Option<&str>, params: &Map<String,Value>, test_dir: Option<&Path>) -> AppResult<InstantiateResult{ok, plan, errors}>`。

---

## 4. 编排接口（`runtime/src/runtime/`）

### IF-O01 任务解析 — `parse_task(text)`

```json
{"task_id": "task-20261223-0001", "scene": "file_management",
 "intent": "archive_by_date", "params": {"source_dir": "...", "target_dir": "..."}}
{"clarify": "请指明归档的源目录与目标目录"}
```

- 代码：`parse_task(input: &str) -> AppResult<ParseOutcome{task: Option<Task>, clarify: Option<String>}>`；`Task{task_id, scene, intent, params, raw_input}`。
- S0 规则版：输入为 JSON（含 `intent`）则透传；否则按中文关键词表匹配 `archive_by_date / batch_entry / report_summary / list_directory`；否则返回 `clarify`。

### IF-O02 规划 — `plan(task)`

```json
{"task_id": "task-20261223-0001", "skill_id": "file.archive_by_date", "skill_version": "1.2.0",
 "graph": {"nodes": [], "edges": [], "checkpoints": ["before:n3", "before:n4"]},
 "estimated_steps": 12, "checkpoint_plan": ["before:n3", "before:n4"]}
```

- 流程：`candidate_for(intent)` 直连（`archive_by_date → file.archive_by_date`、`list_directory → fs.list_dir`）→ 无则 `search(intent + scene, 3)` 兜底 → `get_skill_with_conn`；无候选 → `PLAN_FAILED`（附候选建议，TODO S1）。
- composite 用其 `graph`；base 包成单节点图（`estimated_steps`：composite 节点数 / base 1）。
- 规划结果必须可被 IF-O03 无修改执行。
- 代码：`plan(task: &Task, conn: &Connection) -> AppResult<TaskPlan>`；`TaskPlan{task_id, skill_id, skill_version, graph, estimated_steps, checkpoint_plan}`。

### IF-O03 执行 — `execute(graph, ctx) -> 事件流`

7 类事件（`schemas/event.schema.json`；所有事件带 `schema_version`、`task_id`、`ts`）：

| 事件 | 额外字段（粗体必填） |
| --- | --- |
| `node_started` | **node_id**, **attempt**, ts |
| `locate` | **node_id**, **method**(uia\|vision\|coordinate), **confidence**, **elapsed_ms** |
| `deviation` | **node_id**, **tag**, evidence |
| `recovery` | **node_id**, **action**(retry\|fallback_locate\|checkpoint_restore\|abort), **attempt**, **reason**, policy |
| `checkpoint_saved` | **node_id**, **checkpoint_id**, **size_mb** |
| `node_finished` | **node_id**, **ok**, **elapsed_ms**, fail_reason |
| `task_finished` | **ok**, **total_ms**, fail_reason, evidence |

- 单节点默认超时 **60s** → `NODE_TIMEOUT` → 恢复分支；事件双写 SQLite 轨迹表（`node_events`/`locate_events`）与 OTel span —— **TODO(S1)**；
- 代码：`Executor::new(task_id, node_timeout_s, driver).execute(&SkillGraph, &Map) -> Vec<ExecEvent>`；`NodeDriver` trait（`NodeOutcome{ok, elapsed_ms, deviation_tag, locate: Option<...>}`）；`DryRunDriver` 占位。
- 状态机：`StateMachine{start_node / on_deviation / resume_after_recovery / reset_to_pending / finish_node / finish_task}`。

### IF-O04 检查点 — `save_checkpoint(task_id, node_id, payload)` / `restore(checkpoint_id)`

```json
// save -> {"checkpoint_id": "exec-1__n4__1797994701123", "size_mb": 12.4}
// restore -> {"ok": true, "restored_at": "2026-12-23T10:01:00+08:00"}
```

- 载荷 `CheckpointPayload{ui_state, file_snapshot}`；文件快照**仅隔离测试目录**；落盘 `checkpoints/{execution_id}__{node_id}__{millis}.json`。
- 单任务检查点总量 ≤ **50MB**，超限淘汰最旧；仍超限 → `BUDGET_EXHAUSTED`；找不到 checkpoint → `CHECKPOINT_CONFLICT`。
- 代码：`CheckpointManager::new(root, budget_mb).save_checkpoint(execution_id, node_id, &payload) / restore(checkpoint_id) / total_size_mb()`。

---

## 5. 恢复接口 — IF-R01 `decide_recovery(event)`

```json
{"action": "retry", "policy": {"max_retries": 3}, "reason": "弹窗遮挡：关闭对话框后重试（第 1/3 次）"}
```

- `action ∈ {retry, fallback_locate, checkpoint_restore, abort}`；**纯函数**（只决策不执行），执行由状态机完成；每次决策记录 `reason`。
- 实现：`decide_recovery(tag: &str, attempt: u32) -> RecoveryDecision{action, policy, reason}`；`DEVIATION_TAGS = [modal_dialog_open, element_missing, window_focus_lost, input_disabled, task_window_closed]`；决策表见 `ARCHITECTURE.md` §4.2。

| 偏离类型 | 首选 | 次选 | 终止 |
| --- | --- | --- | --- |
| `modal_dialog_open` | 关闭对话框后重试（3 次） | 检查点回退 | 3 次耗尽 |
| `element_missing` | vision 兜底重新定位（1 次） | 检查点回退 | 替代定位失败 |
| `window_focus_lost` | 重新激活窗口重试（2 次） | 检查点回退 | 2 次耗尽 |
| `input_disabled` | 等待 ≤10s 重试（2 次） | — | 超时 → abort |
| `task_window_closed` | 重启应用（1 次） | abort 留证 | 启动失败 |

---

## 6. 评测接口（`eval/`）

### IF-E01 评测运行 — `run_eval(taskset, config, executor=None)`

- 输入：任务集路径或 dict（`set_id`, `version`, `source`, `tasks[{task_id, scene, min_steps, description, params, expect_json}]`）；`config{round_no, run_id?, test_dir?, max_tasks?}`。
- 返回：`{schema_version, run_id, set_id, set_version, round_no, task_count, plan[], status}`；注入 `executor(task)->{ok, steps, elapsed_ms, vision_calls, locate[], recovery_injected, recovery_succeeded}` 后追加 `results[]` 与 `metrics`（`status="finished"`）。
- **S0：未注入 executor 时只产出运行计划（`status="planned"`）**，不写 `eval_runs/eval_results`；S1 接线真实执行并入库（`eval_runs` 的 `(set_id, set_version, round_no)` 唯一；至少 3 轮）。
- 判定：`eval/judge.py::judge_task(task, test_dir)` → `{"ok": bool, "assertions": [{"op","passed","message"}]}`；断言 op：`file_exists / dir_exists / dir_empty / file_count_ge / file_count_eq / text_contains / eq`（`$name` 占位符多轮展开，`$TEST_DIR` = 测试目录）。
- CLI：`python -m eval.runner --set default --round 1 [--dry-run] [--out x.json]`。

### IF-E02 统计 — `compute_metrics(results)`

| 指标 | 口径 | 返回键 |
| --- | --- | --- |
| 任务成功率 | ok 任务 / 总任务 | `task_success{num,den,rate}` |
| 长时序完成率 | `min_steps ≥ 8` 子集 ok / 子集大小 | `long_horizon_completion{num,den,rate}` |
| 失败恢复成功率 | 恢复后完成数 / 注入失败事件数 | `recovery_success{num,den,rate}` |
| 定位命中率（按 method） | `uia / vision / coordinate` 分组 | `locate_by_method{method:{total,succeeded,rate}}` |
| 平均步数 / 平均耗时 / 视觉调用每任务 | 总 / 任务数 | `avg_steps / avg_elapsed_ms / vision_calls_per_task{num,den,value}` |

- 代码：`compute_metrics(results: Iterable[dict]) -> dict`；CLI `python -m eval.metrics --input <results.json>`（`--run` 读库为 TODO S1）。
- 落库：`metrics_snapshots.metric_json`（含分子/分母原始计数）。

---

## 7. 观测接口 — IF-T01（OpenTelemetry）

- Span 名（2-2 §9 原文）：`task.parse`、`task.plan`、`node.execute`、`locate.uia`、`locate.vision`、`locate.coordinate`、`recovery.decide`、`checkpoint.save`、`checkpoint.restore`、`eval.run`。
- 属性键：`task_id`、`node_id`、`skill_id`、`method`、`confidence`、`elapsed_ms`、`attempt`、`error.code`。
- 导出：本地 JSON 为主（`observe::TraceRecorder`，JSONL）；OTLP 可选；`tracing-opentelemetry` 在 `Cargo.toml` 中注释预留。
- 代码：`runtime/src/observe/mod.rs`（`SPAN_*` / `ATTR_*` 常量、`SpanRecord`、`TraceRecorder::new/record/snapshot`、`init_otel` 占位、`now_iso8601()`）。

---

## 8. MCP 协议接口 — IF-M01（stdio，JSON-RPC 2.0）

### 8.1 握手

```json
// initialize result
{"capabilities": {"tools": {}, "resources": {}},
 "serverInfo": {"name": "cuaskill-desktop", "version": "0.1.0"}}
```

支持方法：`initialize`、`notifications/initialized`、`notifications/cancelled`、`ping`、`tools/list`、`tools/call`、`resources/list`、`resources/read`；未知方法 → JSON-RPC error（`METHOD_NOT_FOUND`）。

### 8.2 工具清单（8 个，`mcp/tools.rs::TOOL_DEFS`）

| 工具 | inputSchema 要点 |
| --- | --- |
| `click` | `target{name?, control_type?, description?, bbox?[4]}`（必填）、`strategy ∈ uia_first\|vision\|coordinate`（默认 `uia_first`） |
| `type_text` | `text`（必填）、`target?`（对象）、`replace`（bool，默认 false） |
| `launch_app` | `app_name`（必填）、`wait_ready_s ∈ [1,60]`（默认 10） |
| `read_tree` | `window{hwnd?, title?}`、`max_depth ∈ [1,12]`（默认 6） |
| `capture_screen` | `region`: `"full"` 或 `{x,y,width,height}` |
| `organize_folder` | `source_dir`、`target_dir`（必填）、`date_field ∈ modified\|created`（默认 modified） |
| `skill_list` | `scene? ∈ file_management\|office_doc`、`kind? ∈ base\|composite` |
| `skill_run` | `skill_id`（必填）、`version?`、`params?`（object） |

`tools/call` 请求按 JSON-RPC 标准使用 `name` 字段：`{"name": "organize_folder", "arguments": {...}}`（2-2 §6.3 示例写 `"tool"`，见 ARCHITECTURE G3）。

- 成功：`{"content": [{"type": "text", "text": "..."}], "isError": false}`；失败：`{"content": [...], "isError": true}`；
- 未知工具：JSON-RPC error 含 `TOOL_NOT_FOUND`；预算超限：`BUDGET_EXHAUSTED`（`mcp/budget.rs::SessionBudget`：vision 15/session、steps 20/task）；
- **S0：已知工具的 `tools/call` 返回 `isError=true` 的占位文本（"SKELETON: 工具 `x` 已注册但尚未接线"）；S1 接线到 IF-O03 / 感知接口。**

### 8.3 资源（4 个，`mcp/resources.rs::RESOURCE_URIS`）

| URI | 内容（只读、脱敏） |
| --- | --- |
| `cuaskill://skills` | 技能库清单（ID、名称、版本、场景） |
| `cuaskill://tasksets` | 任务集清单与版本 |
| `cuaskill://eval/latest` | 最近一轮评测指标摘要 |
| `cuaskill://failures/recent` | 最近失败样本分类摘要 |

S0：`resources/read` 返回占位 JSON（含 `uri`、`note`）；S1 接入真实数据。

---

## 9. 错误码总表（《2-2》§10，14 项冻结）

| 错误码 | 含义 | 可重试 | 典型处置 |
| --- | --- | --- | --- |
| `CAPTURE_FAILED` | 截图失败 | 是 | 重采一次后上报 |
| `WINDOW_NOT_FOUND` | 目标窗口不存在 | 是 | 重新激活/启动应用 |
| `UIA_COM_ERROR` | UIA 调用异常 | 是 | 重试后降级视觉 |
| `ELEMENT_NOT_FOUND` | 元素未找到 | 是 | 视觉/坐标兜底 |
| `AMBIGUOUS_MATCH` | 多候选匹配 | 否 | 返回候选请上层选择 |
| `VISION_TIMEOUT` | 视觉调用超时 | 是 | 坐标兜底 |
| `VISION_BUDGET_EXHAUSTED` | 视觉预算耗尽 | 否 | 降级或中止 |
| `INVALID_ARGUMENTS` | 参数非法 | 否 | 字段级报错 |
| `DUPLICATE_VERSION` | 技能版本重复 | 否 | 升版本 |
| `PLAN_FAILED` | 规划失败 | 否 | 候选建议/澄清 |
| `NODE_TIMEOUT` | 节点执行超时 | 是 | 恢复分支 |
| `CHECKPOINT_CONFLICT` | 检查点冲突/超限 | 否 | 淘汰最旧或中止 |
| `BUDGET_EXHAUSTED` | 会话预算耗尽 | 否 | 拒绝调用并提示 |
| `TOOL_NOT_FOUND` | MCP 工具不存在 | 否 | 返回工具清单 |

- Rust：`error.rs::ErrorCode::FROZEN`（`FROZEN_TOTAL = 14`；`Internal → "INTERNAL_ERROR"` 仅兜底）；
- Python：`perception/errors.py::FROZEN_CODES`、`RETRYABLE`；
- 机器可读：`schemas/error-envelope.schema.json`。

## 10. 已知实现备注（与 2-2 原文的差异）

1. 每个 `ExecEvent` 额外带 `schema_version`、`task_id`、`ts`（G8）；
2. 每个感知结果对象额外带 `schema_version`；`LocatorResult` 额外带 `candidates`；
3. `capture(region)` 同时接受 `{x,y,w,h}` 与 `{x,y,width,height}`（G9）；
4. MCP `tools/call` 用 `name` 而非 `tool`（G3）；
5. `tools/call` 的 `capture_screen.region` schema 用 `{x,y,width,height}`；
6. 文档缺口清单与建议见 `ARCHITECTURE.md` §9。
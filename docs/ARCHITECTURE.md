# CUA-Skill 架构设计（S0 骨架版）

| 项 | 内容 |
| --- | --- |
| 文档版本 | v0.1.0 |
| 编制日期 | 2026-12-23（D2，接口冻结日） |
| 上游依据 | 《4_系统设计文档》《2-2_接口设计说明书》V1.1（D2 冻结基线）、《2-4_数据库说明书》、《5_技术规范文档》、《2-1_需求规格说明书》、《3_项目计划与项目管理计划》 |
| 范围 | 代码骨架（S0）：目录、模块边界、接口签名、数据模式、依赖台账、文档缺口 |

> 约定：**冻结基线**以 `docs/spec/` 下的 6 份文档原文为准（`docs/spec/extracted/*.txt` 为可检索文本）。
> 本文件描述"骨架如何落到代码"，不重复抄录需求条目；接口字段级契约见 [`INTERFACES.md`](INTERFACES.md)。

---

## 1. 项目定位

CUA-Skill（桌面计算机使用智能体技能库）把"桌面操作"沉淀为**可检索、可组合、可回放、可评测**的技能：

- **base 技能**：原子动作（启动应用、点击、输入、列目录、移动文件…）；
- **composite 技能**：技能图（`graph.nodes` + `edges` + `checkpoints`），把 base 技能编排成带检查点的任务级能力（如 `file.archive_by_date`）；
- **双语言分工**：**Rust** 负责运行时（技能库、状态机、检查点、MCP 服务器、观测）；**Python** 负责感知（截图 / UIA / 定位 / 视觉 / 状态）、评测（runner / metrics / archive）、部署（bootstrap / repro）。

## 2. 总体架构

```
┌──────────────────────────── 外部智能体 (MCP Client) / 评测 CLI ────────────────────────────┐
│  MCP over stdio：8 tools / 4 resources (IF-M01)        eval.runner (IF-E01) / eval.metrics  │
└──────────────────────┬─────────────────────────────────────────────────────┬─────────────────┘
                       │ JSON-RPC 2.0（NDJSON）                               │ executor 回调
                       ▼                                                     ▼
┌───────────────────────────────── Rust 运行时 cuaskill-runtime ────────────────────────────┐
│  mcp/          protocol · tools(8) · resources(4) · budget(SessionBudget) · server        │
│  runtime/      task(IF-O01) ─▶ planner(IF-O02) ─▶ executor(IF-O03) ◀─▶ state_machine    │
│                events(7 类 ExecEvent) · recovery(IF-R01 纯函数决策)                        │
│  skills/       schema · validator(IF-S01) · registry(IF-S02) · search(IF-S03) ·           │
│                instantiator(IF-S04)                                                       │
│  checkpoint/   CheckpointManager（IF-O04，单任务 ≤ 50MB，超限淘汰最旧）                   │
│  observe/      IF-T01：span 名 / 属性常量、TraceRecorder(JSONL)、OTel 占位 init_otel       │
│  error.rs      14 项冻结错误码 + Internal 兜底；统一错误信封                               │
└──────────────────────┬────────────────────────────────────────────────────────────────────┘
                       │ NDJSON over stdio（perception.service：request / response）
                       ▼
┌────────────────────────────────── Python 感知层 perception ───────────────────────────────┐
│  screenshot(IF-P01) · uia(IF-P02) · locator(IF-P03) · vision(IF-P04) · state(IF-P05)      │
│  errors.py（错误码与信封，与 Rust 同构） · models.py（bbox=[l,t,r,b]、STATE_TAGS 封闭枚举）│
└───────────────┬───────────────────────────────────────────────┬──────────────────────────┘
                │ Win32 / UI Automation (COM, STA)               │ HTTP  OpenAI 兼容端点
                ▼                                               ▼
          Windows 桌面                                   Ollama：qwen2.5-vl-7b-int4
                                                    http://127.0.0.1:11434/v1/chat/completions

   存储：SQLite 单文件 data/cuaskill.db（14 表 + 3 视图 + 3 冻结触发器）
   Python 评测/部署：eval/{judge,metrics,runner,archive}.py · deploy/{bootstrap.py,repro.ps1,sql/schema.sql}
   资产：skills/（技能 JSON） · prompts/（提示词模板） · tasksets/（任务集） · schemas/（JSON Schema）
```

### 2.1 目录规范（《5_技术规范》§13 对照）

```
cuaskill/
├── runtime/                      # Rust 运行时（cargo package: cuaskill-runtime，lib: cuaskill_runtime，bin: cuaskill）
│   ├── Cargo.toml
│   └── src/{lib.rs,main.rs,error.rs,config.rs}
│       ├── skills/{mod,schema,validator,registry,search,instantiator}.rs
│       ├── runtime/{mod,events,task,recovery,state_machine,planner,executor}.rs
│       ├── checkpoint/mod.rs
│       ├── mcp/{mod,protocol,tools,resources,budget,server}.rs
│       └── observe/mod.rs
├── perception/                   # Python 感知层（标准库可导入；三方依赖函数内延迟导入）
│   └── {__init__,errors,models,config,screenshot,uia,vision,state,locator,service}.py
├── eval/                         # Python 评测层（IF-E01 / IF-E02）
│   └── {__init__,judge,metrics,runner,archive}.py
├── deploy/                       # 部署（FR-D01）
│   ├── bootstrap.py              # --check / --init-db / --import-skills / --smoke
│   ├── repro.ps1                 # 一键复现：check → init-db → import → 评测计划
│   ├── requirements.txt
│   └── sql/schema.sql            # 14 表 + 3 视图 + 3 触发器
├── skills/                       # 技能定义（skills/<domain>/<skill_id>.json）+ CATALOG.md
│   ├── base/                     # 5 个必需基础技能 + 2 个适配算子
│   ├── file_management/          # file.archive_by_date.json（2-2 §3.1 样例）
│   └── office_doc/               # 占位（C07–C11 规划中）
├── prompts/locate_v1.txt         # IF-P04 视觉定位提示词（版本化）
├── tasksets/default.tasks.json   # 自建最小任务集（10 条，4 条 min_steps ≥ 8）
├── schemas/{skill-node,event,error-envelope}.schema.json
├── tests/test_contracts.py       # 契约测试（stdlib unittest）
├── data/                         # cuaskill.db（bootstrap 生成）
├── screenshots/ checkpoints/ backups/ failure_samples/   # 运行期产物（.gitkeep 占位，git 忽略内容）
├── docs/{ARCHITECTURE.md,INTERFACES.md,README.md,spec/}
├── README.md  .gitignore  pyproject.toml
```

## 3. 模块边界与职责

### 3.1 Rust 运行时（`runtime/`）

| 模块 | 文件 | 职责 | 接口 |
| --- | --- | --- | --- |
| 入口 | `main.rs` | CLI：`cuaskill mcp serve` / `skill validate <file>` / `skill list` / `--version`；退出码 0（成功）/ 2（环境缺项）/ 3（数据校验失败） | — |
| 公共 | `lib.rs` | `SCHEMA_VERSION="1.0"`、`SERVER_NAME="cuaskill-desktop"`、`SERVER_VERSION` | — |
| 错误 | `error.rs` | `ErrorCode` 14 项冻结总表（`FROZEN`、`FROZEN_TOTAL=14`、`retryable()`、`from_code_str()`）+ `Internal` 兜底；`AppError::to_envelope()` → `{"error":{code,message,retryable,detail}}` | §10 |
| 配置 | `config.rs` | `RuntimeConfig`（`test_dir`、`db_path="data/cuaskill.db"`、`node_timeout_s=60`、`vision_budget_per_task=4`、`max_steps_per_task=20`、`checkpoint_budget_mb=50`、`perception_endpoint`、`ollama_endpoint`、`vision_model`），环境变量前缀 `CUASKILL_` | — |
| 技能模型 | `skills/schema.rs` | `SkillNode` / `ParamSpec`(path\|int\|enum\|string\|bool) / `Condition` / `SkillGraph{GraphNode,GraphEdge(loop)}` / `Recovery` / `SkillMeta` | §3.1 |
| 校验 | `skills/validator.rs` | `validate_skill(&Value) -> Result<SkillNode, Vec<FieldError>>`：必填、参数类型边界、条件语法、边端点存在、检查点 `before:<node>` 合法性、semver、`$param` 引用（允许循环局部变量 `item/date/group/index`） | IF-S01 |
| 注册 | `skills/registry.rs` | `SkillRegistry{conn}`：`open/open_in_memory/init_schema/register_skill/get_skill/list_skills`；`register_skill` 单事务、查重 `DUPLICATE_VERSION`、SHA-256 → `checksum`；`get_skill_with_conn` 供规划/实例化复用 | IF-S02 |
| 检索 | `skills/search.rs` | `search(conn, query, top_k) -> Vec<SearchHit>`（关键词 0.7 + 向量 0.3 预留：`cosine_similarity`、`encode/decode_f32_blob`）；延迟目标 < 200ms；无结果空数组 | IF-S03 |
| 实例化 | `skills/instantiator.rs` | `instantiate(conn, skill_id, version, params, test_dir) -> InstantiateResult{ok, plan, errors}`：required / 类型 / 枚举 / 范围 / path 越界（拒绝 `..` 与 test_dir 外）/ 未声明参数；纯计算 | IF-S04 |
| 任务解析 | `runtime/task.rs` | `Task{task_id, scene, intent, params, raw_input}`、`ParseOutcome{task?, clarify?}`；`parse_task(input)`：JSON 透传 / 中文关键词意图表（archive_by_date、batch_entry、report_summary、list_directory）/ 否则 `clarify` | IF-O01 |
| 规划 | `runtime/planner.rs` | `TaskPlan{task_id, skill_id, skill_version, graph, estimated_steps, checkpoint_plan}`；`plan(task, conn)`：意图直连候选（`candidate_for`）→ `search` 兜底 → `get_skill_with_conn`；无候选 `PLAN_FAILED` | IF-O02 |
| 执行 | `runtime/executor.rs` | `Executor{task_id, node_timeout_s, driver}` + `NodeDriver` trait（`DryRunDriver` 占位）；`execute(graph, resolved) -> Vec<ExecEvent>`：节点循环、失败后 `decide_recovery`、按 `policy.max_retries` 判重试、超时 `NODE_TIMEOUT` → abort | IF-O03 |
| 事件 | `runtime/events.rs` | `ExecEvent` 7 变体（`#[serde(tag="event", rename_all="snake_case")]`），`LocateMethod{uia,vision,coordinate}` | §8 |
| 状态机 | `runtime/state_machine.rs` | `NodePhase` + `StateMachine`：`start_node / on_deviation / resume_after_recovery / reset_to_pending / finish_node / finish_task` | — |
| 恢复 | `runtime/recovery.rs` | `decide_recovery(tag, attempt) -> RecoveryDecision{action,policy,reason}` 纯函数；`RecoveryAction{Retry,FallbackLocate,CheckpointRestore,Abort}`；决策表见 §4.2 | IF-R01 |
| 检查点 | `checkpoint/mod.rs` | `CheckpointManager{root,budget_mb}`：`save_checkpoint / restore / total_size_mb`；载荷 `CheckpointPayload{ui_state,file_snapshot}`；单任务 ≤ 50MB 超限淘汰最旧 → `BUDGET_EXHAUSTED`；找不到 `CHECKPOINT_CONFLICT` | IF-O04 |
| MCP 协议 | `mcp/protocol.rs` | `JsonRpcRequest/Response/Error`、`rpc_err` 错误码常量 | IF-M01 |
| MCP 工具 | `mcp/tools.rs` | `TOOL_DEFS`（8 工具：`click,type_text,launch_app,read_tree,capture_screen,organize_folder,skill_list,skill_run`）+ inputSchema | §6.2 |
| MCP 资源 | `mcp/resources.rs` | `RESOURCE_URIS`（4 个 `cuaskill://…`） | §6.4 |
| MCP 预算 | `mcp/budget.rs` | `SessionBudget`（vision 15/session、steps 20/task） | §6.1 |
| MCP 服务 | `mcp/server.rs` | `McpServer::handle_request`：`initialize` / `notifications/*` / `ping` / `tools/list` / `tools/call` / `resources/list` / `resources/read`；`serve_stdio()` 逐行读写；**S0：已知工具的 `tools/call` 返回 `isError=true` 占位，未知工具 JSON-RPC error 含 `TOOL_NOT_FOUND`** | IF-M01 |
| 观测 | `observe/mod.rs` | span 名 / 属性键常量（2-2 §9 原文）、`TraceRecorder`（JSONL 落盘）、`init_otel` 占位、`now_iso8601()`（+08:00） | IF-T01 |

> 说明：`runtime/src/skills/validator.rs` 的 `LOOP_LOCALS = ["item","date","group","index"]` 是 §3.1 样例里 `$date` / `$item.path` 这类循环局部变量的白名单，不属于技能参数。

### 3.2 Python 感知层（`perception/`）

| 模块 | 接口 | 类 / 函数 | 说明 |
| --- | --- | --- | --- |
| `errors.py` | §10 | `ErrorCode`、`FROZEN_CODES`(14)、`RETRYABLE`(6)、`PerceptionError` + 8 个子类，`to_envelope()` | 与 Rust `AppError::to_envelope` 同构 |
| `models.py` | — | `SCHEMA_VERSION="1.0"`、`now_iso8601()`(+08:00)、`CaptureResult / TreeNode / TreeResult / LocateQuery / LocatorResult / VisionResult / StateResult`、`STATE_TAGS`(8)、`bbox_center` | bbox=`[left,top,right,bottom]` |
| `config.py` | — | `PerceptionConfig.from_env()`（前缀 `CUASKILL_`） | 含 `prompts_dir`、端点、超时、预算 |
| `screenshot.py` | IF-P01 | `ScreenshotService.capture(region, task_id) -> CaptureResult` | 按任务序号命名 `screenshots/<task_id>/<seq>.png`；Pillow `ImageGrab`（函数内导入） |
| `uia.py` | IF-P02 | `AccessibilityService.get_tree(window, max_depth) -> TreeResult` | `uiautomation`（函数内导入）；`node_path` 形如 `uia://<ControlType>/<depth>/<n>`；`expand` 为 TODO(S1) |
| `locator.py` | IF-P03 | `find_matches(root, query)`、`LocatorService.locate(query, task_id) -> LocatorResult` | 三级：UIA → vision → coordinate；多候选抛 `AmbiguousMatchError`（带 candidates） |
| `vision.py` | IF-P04 | `VisionAdapter.describe(image_path, prompt_template, options) -> VisionResult` | 标准库 `urllib` POST Ollama `/v1/chat/completions`；`_strip_code_fence` / `_parse_model_content`；超时 → `VISION_TIMEOUT`，预算 0 → `VISION_BUDGET_EXHAUSTED` |
| `state.py` | IF-P05 | `StateRecognizer.recognize_state(ctx) -> StateResult` | 由 `{tree, screenshot?}` 产出 `state_tags`（封闭枚举过滤）与 `dialog{title,buttons}` |
| `service.py` | 桥 | `PerceptionService.handle(method, params)`、`main()` stdio 循环 | 方法：`perception.ping / capture / get_tree / locate / describe / recognize_state`；响应带 `schema_version / id / trace_id / ok / result | error` |

### 3.3 Python 评测层（`eval/`）

| 模块 | 接口 | 内容 |
| --- | --- | --- |
| `judge.py` | 自动判定 | `judge(expect, test_dir, context)`、`judge_task(task, test_dir)`；op：`file_exists / dir_exists / dir_empty / file_count_ge / file_count_eq / text_contains / eq`；`$name` 占位符多轮展开；`$TEST_DIR` 指向隔离测试目录；`SUPPORTED_OPS` |
| `metrics.py` | IF-E02 | `compute_metrics(results)` → `task_success / long_horizon_completion(min_steps≥8) / recovery_success / locate_by_method{uia,vision,coordinate} / avg_steps / avg_elapsed_ms / vision_calls_per_task`，全部带 `num/den` 原始计数；CLI `python -m eval.metrics --input <results.json>` |
| `runner.py` | IF-E01 | `load_taskset(source)`、`make_run_id`、`run_eval(taskset, config, executor=None)`；CLI `python -m eval.runner --set default --round 1 [--dry-run] [--out]`；**S0 未注入 executor 时返回 `status="planned"` 的运行计划**，不写库 |
| `archive.py` | 失败样本 | `archive_failure(execution_id, task_id, category, screenshots=…, tree_snapshot=…, trace_path=…) -> dict`（与 `failure_samples` 表同构）+ `FAILURE_CATEGORIES`；写 `failure_samples/<sample_id>/manifest.json` |

### 3.4 部署（`deploy/`）

| 文件 | 内容 |
| --- | --- |
| `bootstrap.py` | `--check`（Python≥3.11 / SQLite / cargo / Ollama / 目录，不满足关键项 exit 2）、`--init-db`（执行 schema.sql，PRAGMA WAL + FK）、`--import-skills`（`validate_skill_lite` → 计算 SHA-256 → `INSERT` 进 `skill_versions`，冲突跳过；有非法技能 exit 3）、`--smoke`（技能计数）；无参数 = check + init-db + import-skills |
| `repro.ps1` | `pwsh deploy/repro.ps1 [-SkipEval]`：check → init-db → import-skills → `python -m eval.runner --dry-run` |
| `requirements.txt` | uiautomation / requests / pydantic / opentelemetry-sdk / opentelemetry-exporter-otlp / pytest / Pillow |
| `sql/schema.sql` | 14 表 + 3 视图 + 3 触发器 |

### 3.5 资产

| 位置 | 内容 |
| --- | --- |
| `skills/base/*.json` | `app.launch`、`ui.click`、`ui.type_text`、`fs.list_dir`、`fs.move_file`（验收必需 5 个）+ `fs.ensure_dir`、`fs.group_by_date`（适配算子） |
| `skills/file_management/file.archive_by_date.json` | 2-2 §3.1 样例（v1.2.0，4 节点 / 3 边 / 2 检查点） |
| `skills/CATALOG.md` | 基础技能索引 + 复合技能 10 个规划清单（C01 已提供，C02–C11 规划） |
| `prompts/locate_v1.txt` | 视觉定位提示词：只输出 `{"candidates":[{label,bbox,confidence}],"summary"}` |
| `tasksets/default.tasks.json` | 10 条任务（file_management 6 / office_doc 4），4 条 `min_steps ≥ 8`；`expect_json.assertions` |
| `schemas/*.schema.json` | `skill-node`（SkillNode 结构）、`event`（7 类事件 oneOf）、`error-envelope`（错误码枚举） |

## 4. 关键流程

### 4.1 任务主链路（《2-2》§11）

```
入口(CLI / MCP skill_run)
  └─▶ IF-O01 parse_task(text)                 runtime/task.rs         → Task | clarify
        └─▶ IF-S03 search(query, top_k)      runtime/skills/search.rs → SearchHit[]
              └─▶ IF-O02 plan(task, conn)    runtime/planner.rs       → TaskPlan{graph, checkpoint_plan}
                    └─▶ IF-S04 instantiate   skills/instantiator.rs    → ExecutionPlan（参数已校验）
                          └─▶ IF-O03 execute runtime/executor.rs         → ExecEvent 流（7 类）
                                 ├─ 循环：IF-P02 get_tree → IF-P03 locate → 动作 → IF-P05 recognize_state
                                 ├─ 偏离：IF-R01 decide_recovery → retry / fallback_locate / checkpoint_restore / abort
                                 └─ 检查点：IF-O04 save_checkpoint / restore（≤50MB，淘汰最旧）
                                       └─▶ IF-T01 追踪（span + JSONL；事件双写 SQLite 轨迹表）
                                             └─▶ 结束：judge(expect_json) → IF-E02 compute_metrics → archive_failure
```

事件双写：`node_events` / `locate_events` 表（`deploy/sql/schema.sql`）与 `observe::TraceRecorder`（JSONL），OTel span 为 `observe::init_otel` 占位（S1 接入 `tracing-opentelemetry`）。

### 4.2 偏差恢复（IF-R01，`runtime/recovery.rs::decide_recovery(tag, attempt)`）

| 偏离标签 | 首选动作 | 决策实现（attempt 从 1 计） | 终止 |
| --- | --- | --- | --- |
| `modal_dialog_open` | 关闭对话框后重试 | `attempt ≤ 3` → `Retry{max_retries:3}` → 否则 `CheckpointRestore` | 重试 3 次耗尽 |
| `element_missing` | 视觉兜底重新定位 | `attempt == 1` → `FallbackLocate{policy: vision, max_retries:1}` → 否则 `CheckpointRestore` | 替代定位失败 |
| `window_focus_lost` | 重新激活窗口重试 | `attempt ≤ 2` → `Retry{max_retries:2}` → 否则 `CheckpointRestore` | 重试 2 次耗尽 |
| `input_disabled` | 等待 ≤10s 再重试 | `attempt ≤ 2` → `Retry{wait_s:10, max_retries:2}` → 否则 `Abort` | 超时 |
| `task_window_closed` | 重启应用 | `attempt ≤ 1` → `Retry{relaunch:true, max_retries:1}` → 否则 `Abort`（留证） | 启动失败 |
| 其他/未知 | — | `Abort` | — |

状态机：`NodePhase{Pending, Running, Recovering, Done, Failed}`；`on_deviation()` 递增 attempt → `resume_after_recovery()` / `reset_to_pending()`（检查点回退）→ `finish_node(ok)` → `finish_task()`。

### 4.3 MCP 调用路径（IF-M01）

```
Client ──initialize──────────▶ McpServer  → {"capabilities":{"tools":{},"resources":{}},
                                              "serverInfo":{"name":"cuaskill-desktop","version":"0.1.0"}}
       ──notifications/initialized▶ (无响应)
       ──tools/list──────────▶ 8 tools（name/description/inputSchema）
       ──tools/call──────────▶ 校验工具名（未知 → JSON-RPC error 含 TOOL_NOT_FOUND）
                                → S0：已知工具返回 isError=true 的占位文本（尚未接线）
                                → S1：映射到 IF-O03（skill_run/organize_folder）或感知接口（click/type_text/…）
       ──resources/list──────▶ 4 个 cuaskill:// 资源
       ──resources/read──────▶ 占位 JSON（S1：skills / tasksets / eval/latest / failures/recent，只读脱敏）
```

> 注：《2-2》§6.3 的 `tools/call` 示例用 `{"tool": ...}`；MCP 标准与 JSON-RPC 实际字段为 `name`，`server.rs` 按标准**以 `name` 为准**（详见 §9 文档缺口）。

### 4.4 Rust ↔ Python 跨进程协议（stdio NDJSON）

请求（stdin，每行一条 UTF-8 JSON）：

```json
{"schema_version":"1.0","id":1,"trace_id":"...","method":"perception.get_tree","params":{"window":{"title":"文件资源管理器"},"max_depth":6}}
```

响应（stdout，每行一条）：

```json
{"schema_version":"1.0","id":1,"trace_id":"...","ok":true,"result":{"root":{...},"truncated":false,"fetched_at":"..."}}
{"schema_version":"1.0","id":1,"trace_id":"...","ok":false,"error":{"code":"WINDOW_NOT_FOUND","message":"...","retryable":true}}
```

- 方法名：`perception.ping / capture / get_tree / locate / describe / recognize_state`；
- 未归类异常兜底为 `INTERNAL_ERROR`（仅实现层）；
- Python 侧启动：`python -m perception.service`；
- Rust 侧客户端（`PerceptionClient`，调用 `perception_endpoint`）为 **TODO(S1)**。

## 5. 接口 → 代码符号映射（18 个内部接口）

| IF | 接口 | 代码位置（符号） | S0 状态 |
| --- | --- | --- | --- |
| IF-P01 | `capture(region)` | `perception/screenshot.py::ScreenshotService.capture`；桥 `perception.capture` | ✅ 已实现（Pillow 实测可用） |
| IF-P02 | `get_tree(window)` | `perception/uia.py::AccessibilityService.get_tree`；桥 `perception.get_tree` | ✅ 基本；`expand(node_path)` 为 TODO(S1) |
| IF-P03 | `locate(query)` | `perception/locator.py::LocatorService.locate`、`find_matches`；桥 `perception.locate` | ✅ 三级链；`container` 限定 TODO(S1) |
| IF-P04 | `describe(image, prompt)` | `perception/vision.py::VisionAdapter.describe`；桥 `perception.describe` | ✅ 已联调（Ollama 0.40.25 + `qwen2.5-vl-7b-int4`，实测返回 5 候选 + 摘要） |
| IF-P05 | `recognize_state(ctx)` | `perception/state.py::StateRecognizer.recognize_state`；桥 `perception.recognize_state` | ✅ 基于树；视觉复核 TODO(S1) |
| IF-S01 | `validate_skill(json)` | `runtime/src/skills/validator.rs::validate_skill`；CLI `cuaskill skill validate <file>` | ✅（已编译，单测通过） |
| IF-S02 | `register_skill(json)` | `runtime/src/skills/registry.rs::SkillRegistry::register_skill` | ✅（已编译，单测通过） |
| IF-S03 | `search(query, top_k)` | `runtime/src/skills/search.rs::search` | ✅ 关键词；向量分支预留（查询 `embeddings` 表） |
| IF-S04 | `instantiate(skill_id, version?, params)` | `runtime/src/skills/instantiator.rs::instantiate` | ✅（已编译，单测通过） |
| IF-O01 | `parse_task(text)` | `runtime/src/runtime/task.rs::parse_task` | ✅ 规则版（中文关键词表） |
| IF-O02 | `plan(task)` | `runtime/src/runtime/planner.rs::plan`、`candidate_for` | ✅（已编译，单测通过） |
| IF-O03 | `execute(graph, ctx)` | `runtime/src/runtime/executor.rs::Executor::execute`、`runtime/src/runtime/events.rs::ExecEvent` | ✅ 骨架（`DryRunDriver` + `NodeDriver` trait）；SQLite/OTel 双写 TODO(S1) |
| IF-O04 | `save_checkpoint / restore` | `runtime/src/checkpoint/mod.rs::CheckpointManager::save_checkpoint / restore` | ✅（已编译，单测通过） |
| IF-R01 | `decide_recovery(event)` | `runtime/src/runtime/recovery.rs::decide_recovery` | ✅（已编译，单测通过） |
| IF-E01 | `run_eval(taskset, config)` | `eval/runner.py::run_eval`；CLI `python -m eval.runner` | ✅ 计划输出 + executor 注入点；真实执行 TODO(S1) |
| IF-E02 | `compute_metrics(results)` | `eval/metrics.py::compute_metrics` | ✅（含原始计数） |
| IF-T01 | OTel span API | `runtime/src/observe/mod.rs::{SPAN_*, ATTR_*, TraceRecorder, init_otel}` | ⚠️ 常量 + JSONL 落盘；OTel 导出占位 |
| IF-M01 | MCP over stdio | `runtime/src/mcp/server.rs::McpServer::handle_request / serve_stdio` | ✅ 协议骨架（initialize / tools/list / resources/*）；工具接线 TODO(S1) |

## 6. MCP 映射（8 工具 / 4 资源）

| 工具 | 输入要点（`mcp/tools.rs`） | 预期下游（S1） |
| --- | --- | --- |
| `click` | `target{name/control_type/bbox}`, `strategy` | IF-P03 → 点击动作 |
| `type_text` | `target`, `text`, `replace` | IF-P03 → 输入动作 |
| `launch_app` | `app_name`, `wait_ready_s` | base 技能 `app.launch` |
| `read_tree` | `window`, `max_depth` | IF-P02 |
| `capture_screen` | `region` | IF-P01 |
| `organize_folder` | `source_dir`, `target_dir`, `date_field` | composite 技能 `file.archive_by_date`（IF-S04 → IF-O03） |
| `skill_list` | `scene?`, `kind?` | `SkillRegistry::list_skills` |
| `skill_run` | `skill_id`, `version?`, `params` | IF-S04 → IF-O03 |

资源：`cuaskill://skills`、`cuaskill://tasksets`、`cuaskill://eval/latest`、`cuaskill://failures/recent`（只读、脱敏）。

错误码约定：`INVALID_ARGUMENTS`、`TOOL_NOT_FOUND`、`BUDGET_EXHAUSTED`、`VISION_TIMEOUT`、`CHECKPOINT_CONFLICT`（§6.3 所写 `UIA_ERROR` 以 §10 的 `UIA_COM_ERROR` 为准）。

## 7. 数据模型（`deploy/sql/schema.sql`）

- **14 张表**：`skill_versions`、`taskset_versions`、`tasks`、`executions`、`node_events`、`locate_events`、`checkpoints`、`eval_runs`、`eval_results`、`metrics_snapshots`、`failure_samples`、`embeddings`、`budget_ledger`、`change_log`；
- **3 个视图**：`v_locate_stats`（按 method 分组的定位命中/耗时）、`v_skill_reuse`（跨 execution 去重的复用计数）、`v_eval_round`（各轮 ok/total）；
- **3 个触发器**：`trg_tasks_frozen_insert/update/delete` —— `taskset_versions.frozen_at` 非空后拒绝对该版本 `tasks` 的 INSERT/UPDATE/DELETE，`RAISE(ABORT, 'TASKSET_FROZEN: ...')`；
- **连接约定**：`PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;`（由连接层设置）；
- **校验和**：`skill_versions.checksum` = 技能 JSON 规范化（`sort_keys`、无空白）后的 SHA-256；Rust 侧 `sha256_hex`，Python 侧 `bootstrap._checksum`，两边算法一致。

## 8. 线程模型（《4_系统设计》）

| 约束 | 设计要求 | S0 现状 |
| --- | --- | --- |
| UIA COM 亲和 | UIA COM 调用限定在 **STA 单线程事件循环**，避免跨 apartment 异常 | ⚠️ `perception.service` 为单线程逐行处理（天然串行）；显式 STA 线程（`pythoncom.CoInitialize` + 队列）为 TODO(S1) |
| 截图 / 取树串行化 | 截图与树获取串行化，避免 COM 冲突 | ✅ 单线程顺序处理即串行 |
| 视觉调用异步 | 视觉 HTTP 调用不阻塞 UIA 线程，可合批（一次截图服务多候选） | ⚠️ 当前同步 `urllib` 调用（同线程内阻塞）；异步改造 TODO(S1) |
| SQLite | 单写连接串行化写，多读连接 | ⚠️ Rust `SkillRegistry` 持有单连接；连接池 TODO(S1) |

## 9. 文档缺口与澄清（需在 D2 接口冻结评审确认）

| # | 位置 | 原文表述 | 代码采用 | 建议 |
| --- | --- | --- | --- | --- |
| G1 | 《2-4》§2 vs §3 | §2 文字写"12 张表"，§3 实际给出 **14** 个 `CREATE TABLE` | 以 §3 DDL 为准（14 表），`schema.sql` 头部注释已标注 | 修订 2-4 §2 文字为 14 张表 |
| G2 | 《2-2》§6.3 | 错误码约定列出 `UIA_ERROR` | §10 冻结总表为 `UIA_COM_ERROR`（14 项中无 `UIA_ERROR`） | 以 §10 为准，修订 §6.3 的 `UIA_ERROR` |
| G3 | 《2-2》§6.3 | `tools/call` 请求示例为 `{"tool": "organize_folder", ...}` | MCP 标准字段为 `name`（`{"name":"organize_folder","arguments":{...}}`），`mcp/server.rs` 按标准实现 | 修订示例为 `name`；若需兼容 `tool` 别名可加适配（向后兼容，不改冻结表） |
| G4 | 《2-2》§8 | 数据接口列举了 `skills` 表 | 《2-4》DDL 无 `skills` 表，只有 `skill_versions` | 以 2-4 为准（技能主数据即 `skill_versions`） |
| G5 | 《2-2》§3.1 样例 | 节点参数含 `$date`、`$item.path`（未在 `params` 声明） | 视为循环局部变量，`LOOP_LOCALS=["item","date","group","index"]` 放行（`validator.rs` / `bootstrap.py` 一致） | 在 3.1 约定中补一句"循环局部变量无需声明" |
| G6 | 《5_技术规范》§7 / 《2-4》`tasks.expect_json` | 只写"自动判定规则"，未给格式 | `eval/judge.py` 定义 v1.0：`{"schema_version":"1.0","assertions":[{"op":"file_exists","path":"$target_dir/x"}]}`，op ∈ `SUPPORTED_OPS` | 把 judge.py 头部注释的格式补进 5_技术规范 §7 |
| G7 | 《2-2》§3.2 IF-S01 | 校验项列表未显式提"引用未声明参数" | `validator.rs` 额外校验 `$param` 引用（循环局部变量除外） | 作为 S1 校验项确认 |
| G8 | 《2-2》§4.3 事件 | 示例事件未带 `task_id`（仅 `node_started`/`task_finished` 带），未带 `schema_version` | 实现为**每个事件都带 `schema_version`、`task_id`、`ts`**（`events.rs` + `schemas/event.schema.json`），另加 `fail_reason`、`checkpoint_id`、`policy`、`evidence` 等补充字段 | 属向后兼容的字段补全，需在接口评审确认 |
| G9 | 《2-2》§2.1 vs MCP `capture_screen` | IF-P01 写 `region: "full" \| {x,y,w,h}`；`mcp/tools.rs` 的 inputSchema 用 `{x,y,width,height}` | `perception/screenshot.py` **两种键名都接受**（`width`/`w`、`height`/`h`）；MCP 工具对外仍用 `width/height` | 统一措辞：建议把 2-2 §2.1 改为 `{x,y,width,height}`，或在 tools schema 的 `region` 描述里注明两种写法 |

> 以上缺口均**不修改冻结错误码总表与 MCP 工具清单**；涉及 JSON 示例的修正记为 `change_log`（`kind=correction`）。

## 10. 依赖台账

### 10.1 Rust（`runtime/Cargo.toml`）

| crate | 版本/features | 用途 | 是否白名单 |
| --- | --- | --- | --- |
| `tokio` | 1，`rt-multi-thread, macros, sync, time, io-util, io-std` | MCP stdio 异步循环 | 白名单（《5_技术规范》§2.1） |
| `serde` | 1，`derive` | 序列化 | 白名单 |
| `serde_json` | 1 | JSON / `Value` | 白名单 |
| `rusqlite` | 0.32，`bundled` | SQLite（内置编译，免系统依赖） | 白名单 |
| `tracing` | 0.1 | 日志 | 白名单 |
| `thiserror` | 1（或 2） | `AppError` 派生 | 白名单 |
| `sha2` | 0.10 | **`skill_versions.checksum` 的 SHA-256（IF-S02）** | ⚠️ **白名单外新增**：理由——避免手写密码学原语；`checksum` 是《2-4》要求的列，Python 侧 `hashlib.sha256` 与之对齐；需在依赖台账登记并获架构师确认 |
| `tracing-opentelemetry` | 注释预留（feature `otel`） | OTel 桥（IF-T01） | 白名单 |
| `rmcp` | 注释预留（feature `rmcp-server`） | MCP SDK 替换手写协议（可选） | 白名单 |

> 说明：`rmcp` / `tracing-opentelemetry` 在 `Cargo.toml` 中以注释预留，S0 不引入——手写 JSON-RPC 协议层保证骨架零额外编译风险；S1 评估后切换。

### 10.2 Python（`deploy/requirements.txt`）

| 包 | 用途 | 是否白名单 |
| --- | --- | --- |
| `uiautomation` | IF-P02 UI Automation | 白名单 |
| `requests` | HTTP（预留；当前 `vision.py` 用标准库 `urllib`） | 白名单 |
| `pydantic` | 模型层（预留；当前 `dataclasses`） | 白名单 |
| `opentelemetry-sdk` | IF-T01 | 白名单 |
| `opentelemetry-exporter-otlp` | OTLP 导出（可选） | 白名单 |
| `pytest` | 测试（当前用标准库 `unittest` 也可跑） | 白名单 |
| `Pillow` | **IF-P01 截图 `ImageGrab`** | ⚠️ **白名单外新增**：`uiautomation` 不提供整屏截屏到 PNG；标准库无图像编码能力；当前环境实测可用（截图为 2560×1600 PNG） |

## 11. 参考项目调研与借鉴（GitHub）

| 项目 | 规模/栈 | 可借鉴点 | 本仓库落点 |
| --- | --- | --- | --- |
| `microsoft/UFO`（UFO²/UFO³） | Windows GUI Agent，~10k★，Python | HostAgent→AppAgent 分层；`automator/ui_control` UIA 动作层；UIA+视觉混合控制检测；hybrid GUI+API；RAG 知识底座；MCP 化；pytest+xdist+ruff 的 dev 依赖 | 技能库"技能检索（关键词+向量）"+ 定位"UIA 优先、视觉兜底"；`pyproject.toml` / `tests/` 布局 |
| `CursorTouch/Windows-MCP` | MCP over stdio for Windows，Python，MIT | `desktop/` 与 `tree/` 分层；`TreeState/Window/BoundingBox` 数据模型；树缓存 + `budget.py`；`thread_affinity.py` 处理 COM STA 亲和；`desktop/views.py` 用 pydantic 定义工具入参；`control_recovery.py` 输入拦截恢复 | `perception/uia.py` 的 `TreeNode/TreeResult` 模型；`mcp/tools.rs` 的 inputSchema；§8 线程模型 STA 约束；后续 S1 树缓存/预算参考 `tree/budget.py` |
| `microsoft/WindowsAgentArena` | 评测基准，Python | `src/winarena` 的 setup/postconfig 脚本；任务 JSON 带 `expect_json`；`a11y_backend`（uia/win32）可切换 | `tasksets/default.tasks.json` 的 `expect_json`；`eval/judge.py` 判定器；`eval/runner.py` 的 setup/评测分离 |
| `OpenAdaptAI/OpenAdapt` | 录制→编译→回放，MIT | 录制→编译→回放流程；self-healing；Ed25519 receipts 的可审计思想 | 任务事件流双写（JSONL trace）+ 检查点回放；失败样本归档 `eval/archive.py` |
| `bytedance/UI-TARS-desktop` | TypeScript，Apache-2.0，已 archived | GUI Agent 桌面壳 + MCP 化工具；端到端产品形态 | MCP 8 工具清单的形态参考（不采用其 TS 栈） |
| `simular-ai/Agent-S` | grounding / 规划 / 记忆分层 | 规划与 grounding 解耦、经验记忆 | `planner.rs`（规划）与 `locator.py`（grounding）解耦；`skill_reuse` 统计即"技能记忆"雏形 |

## 12. 完成度矩阵与 S1 待办

| 能力 | S0（本次骨架） | S1（下一步） |
| --- | --- | --- |
| 技能库（校验/注册/检索/实例化） | Rust 已编译，50 项单测通过；Python bootstrap 轻量校验 + 导入 8 条技能 | `search` 接入向量打分；补 9 个复合技能 |
| 编排（解析/规划/执行/检查点/恢复） | Rust 已编译，`DryRunDriver`，50 项单测通过 | `PerceptionClient`（Rust→Python NDJSON）；`tools/call` 接线；事件 SQLite 双写 + OTel |
| 感知（P01–P05） | Python 实现，`capture` / `get_tree` / `describe` 实测可用（Ollama 0.40.25 + `qwen2.5-vl-7b-int4`） | `expand(node_path)`；STA 线程与异步视觉 |
| 评测（E01/E02） | judge / metrics / runner（计划）/ archive | executor 接入真实执行；3 轮评测；失败注入；报告导出 |
| 部署 | bootstrap / repro.ps1 / requirements | 装依赖后纳入 repro；校验退出码 2/3/4/5 全链路 |
| 文档 | 本文件 + INTERFACES.md + 6 份原文 | 按 §9 修订上游文档并记 `change_log` |

## 13. 已验证 / 未验证清单（2026-12-23）

- ✅ `python -m compileall perception eval deploy tests runtime` 通过；
- ✅ `python -m unittest discover -s tests`：**27 项通过**（schema 14 表 3 视图、冻结触发器、技能文件校验、JSON Schema、错误码 14 项、judge、metrics、runner、taskset）；
- ✅ `python deploy/bootstrap.py --check / --init-db / --import-skills / --smoke` 全部 exit 0（14 表 3 视图；导入 8 条：base 7 + composite 1；复跑 skipped=8）；
- ✅ `python -m eval.runner --set default --round 1 --dry-run` 输出 10 条任务运行计划；
- ✅ `pwsh deploy/repro.ps1 -SkipEval` 通过；
- ✅ `perception.service.perception.ping` → `{"pong":true}`；`perception.capture` 实测截屏 2560×1600 → `screenshots/smoke/1.png`；
- ✅ **Rust 工具链**：rustup + rustc/cargo 1.100.1（`stable-x86_64-pc-windows-msvc`）；`cargo build` 通过；`cargo test` **50 项通过**（首次 `search::keyword_search_ranks_relevant_first` 失败 → `tokenize` 增加中文 2-gram 后通过；清掉 2 个未使用 import，`[lints.cargo] unused_dependencies = "allow"` 放行 S1 预留的 tokio/tracing）；`cargo run -- --version / skill list / skill validate skills/base/app.launch.json` 实测通过；
- ✅ **Python 依赖**：`pip install -r deploy/requirements.txt` 全部装好（uiautomation 2.0.29、requests 2.34.2、pydantic 2.14.4、opentelemetry-sdk 1.46.2、opentelemetry-exporter-otlp 1.46.2、pytest 9.2.0、Pillow 13.0.0）；
- ✅ **Ollama 0.40.25**（`%LOCALAPPDATA%\Programs\Ollama`，API `127.0.0.1:11434`）：`ollama pull qwen2.5vl:7b`（6.0 GB，Q4_K_M）→ `ollama cp qwen2.5vl:7b qwen2.5-vl-7b-int4` 对齐配置名；`VisionAdapter.describe(screenshots/smoke/1.png)` 实测成功：5 个候选 + 摘要，首载 16.6 s / 2740 tokens，`ollama ps` 显示 100% GPU（RTX 5060 Laptop，5.4 GB，ctx 4096）；⚠️ 首载耗时超过默认 `vision_timeout_s=15`，冷启动需预热或调大 `CUASKILL_VISION_TIMEOUT_S`；
- ✅ `uiautomation` 已装：`AccessibilityService.get_tree(max_depth=3)` 实测读到前台窗口（5 节点，无截断）。
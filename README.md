# CUA-Skill：桌面计算机使用智能体技能库

> 课程选题 06 · 3 人团队（架构师 / 算法工程师 / 后端工程师）· D1–D10 两周
> **当前状态：S0 骨架（2026-12-23，D2 接口冻结日）** — 目录、模块边界、接口签名、数据模式、部署脚本已就位；Rust 代码已编译并通过 50 项单测，Python 感知（`capture` / `get_tree` / `describe`）实测可用；真实桌面链路待 S1 接线。

## 一句话

把桌面操作沉淀成 **可检索、可组合、可回放、可评测** 的技能（base + composite）：
**Rust** 运行时（技能库 / 状态机 / 检查点 / MCP / 观测）+ **Python** 感知（截图 / UIA / 定位 / 视觉 / 状态）、评测、部署；对外经 **MCP over stdio** 暴露 8 个工具、4 个资源。

## 当前进度（S0）

| 层 | 状态 | 说明 |
| --- | --- | --- |
| Rust 运行时 `runtime/` | ✅ 已编译，50 项单测通过 | 25 个 `.rs` 源文件（5 个业务模块 + `lib/main/error/config`）：`skills / runtime / checkpoint / mcp / observe`；rustc / cargo 1.100.1 |
| Python 感知 `perception/` | ✅ 可导入；`capture` / `get_tree` / `describe` 实测可用 | IF-P01–P05 + stdio 桥 `perception.service`；`requirements.txt` 依赖已装；Ollama 0.40.25 + `qwen2.5-vl-7b-int4` 已就绪 |
| Python 评测 `eval/` | ✅ judge / metrics / runner(计划) / archive | 真实执行与入库待 S1 |
| 部署 `deploy/` | ✅ bootstrap / repro.ps1 / schema.sql | 14 表 + 3 视图 + 3 冻结触发器 |
| 技能 / 任务集 | ✅ 8 个技能 + 10 条任务 | 必需基础 5 + 适配算子 2 + 复合样例 1（`file.archive_by_date` v1.2.0） |
| 契约测试 `tests/` | ✅ 27 项通过 | 标准库 `unittest`，无三方依赖 |
| 文档 `docs/` | ✅ ARCHITECTURE / INTERFACES / 6 份原文 | 见下方「文档」 |

## 快速开始（在 `cuaskill/` 目录下，PowerShell）

```powershell
# 1) 环境检查（缺 cargo / Ollama 只告警，不阻断）
python deploy/bootstrap.py --check

# 2) 初始化数据库 data/cuaskill.db（14 表 + 3 视图 + 3 触发器）
python deploy/bootstrap.py --init-db

# 3) 导入技能 skills/**/*.json → skill_versions（SHA-256 校验和）
python deploy/bootstrap.py --import-skills

# 4) 冒烟
python deploy/bootstrap.py --smoke

# 5) 评测运行计划（S0：只输出运行计划，不写库）
python -m eval.runner --set default --round 1 --dry-run

# 6) 契约测试
python -m unittest discover -s tests -v

# 一键：check → init-db → import-skills → 评测计划
pwsh deploy/repro.ps1
```

Rust 侧（rustc / cargo 1.100.1，`stable-x86_64-pc-windows-msvc`）：

```powershell
cargo build --manifest-path runtime/Cargo.toml
cargo test  --manifest-path runtime/Cargo.toml
cargo run   --manifest-path runtime/Cargo.toml -- --version
cargo run   --manifest-path runtime/Cargo.toml -- skill list
cargo run   --manifest-path runtime/Cargo.toml -- skill validate ..\skills\base\app.launch.json
cargo run   --manifest-path runtime/Cargo.toml -- mcp serve
```

Python 依赖与本地视觉模型（`deploy/requirements.txt` 已装；Ollama 模型为 Q4 量化，约 6.0 GB，显存 ≥ 6 GB 可全量跑 GPU）：

```powershell
pip install -r deploy/requirements.txt
python -m perception.service     # 感知层 stdio 桥（NDJSON）

# Ollama 模型：文档中的 qwen2.5-vl-7b-int4 在官方库里的名称是 qwen2.5vl:7b（Q4_K_M），拉取后建别名对齐配置
ollama pull qwen2.5vl:7b
ollama cp qwen2.5vl:7b qwen2.5-vl-7b-int4
```

## 目录结构

```
cuaskill/
├── runtime/      Rust 运行时（skills / runtime / checkpoint / mcp / observe）
├── perception/   Python 感知层（IF-P01–P05 + stdio 桥）
├── eval/         Python 评测（judge / metrics / runner / archive）
├── deploy/       部署（bootstrap.py / repro.ps1 / sql/schema.sql / requirements.txt）
├── skills/       技能定义（base/、file_management/、office_doc/）+ CATALOG.md
├── prompts/      locate_v1.txt（视觉定位提示词）
├── tasksets/     default.tasks.json（10 条任务）
├── schemas/      skill-node / event / error-envelope（JSON Schema）
├── tests/        test_contracts.py（27 项）
├── docs/         ARCHITECTURE.md / INTERFACES.md / spec/（6 份原文 + 提取文本）
└── data/  screenshots/  checkpoints/  backups/  failure_samples/   （运行期目录，.gitkeep 占位）
```

## 关键约束（冻结基线）

- **错误码**：14 项冻结总表（`schemas/error-envelope.schema.json`；`INTERNAL_ERROR` 仅实现层兜底）。
- **可靠性预算**：单节点超时 60s；视觉 ≤ 4 次/任务、单次 15s；检查点 ≤ 50MB/任务（超限淘汰最旧）；MCP 会话 vision 15 / steps 20。
- **定位顺序**：`uia_first` → `vision` → `coordinate`；`confidence < 0.6` 存疑。
- **任务集冻结**：`taskset_versions.frozen_at` 非空后，触发器拒绝对该版本 `tasks` 的 INSERT/UPDATE/DELETE。
- **退出码**（bootstrap / repro）：0 成功 / 2 环境缺项 / 3 数据校验失败 / 4 预算耗尽 / 5 评测中断（可续跑）。

## 文档

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — 架构、流程、接口→代码映射、依赖台账、**文档缺口 G1–G9**、GitHub 调研借鉴、S1 待办
- [`docs/INTERFACES.md`](docs/INTERFACES.md) — 18 个内部接口 + 7 类事件 + 8 个 MCP 工具 + 4 个资源 + 14 项错误码
- [`docs/README.md`](docs/README.md) — 文档索引与阅读顺序
- [`skills/CATALOG.md`](skills/CATALOG.md) — 技能清单与 10 个复合技能规划（C01 已提供，C02–C11 规划）
- `docs/spec/` — 飞书知识库「CUA-skil」6 份原文（docx）及提取文本（`extracted/*.txt`）

## 已知限制（S0）

- ⚠️ 视觉模型冷启动：首次调用需把 6 GB 权重载入显存，实测 `VisionAdapter.describe` 首次耗时约 16.6 s，而 `PerceptionConfig.vision_timeout_s` 默认 15 s —— 冷启动前先预热模型，或设 `CUASKILL_VISION_TIMEOUT_S=60`（已加载后单次推理远低于 15 s）。
- ⚠️ MCP `tools/call` 为占位（返回 `isError=true` 的 "SKELETON" 文本），S1 接线到 IF-O03 / 感知接口。
- ⚠️ `eval.runner` 目前只产出运行计划（`status="planned"`）；向量检索、OTel 导出、STA 线程模型为 S1 待办（详见 `ARCHITECTURE.md` §12）。

## S1 下一步

1. 写 Rust→Python `PerceptionClient`（NDJSON），MCP `tools/call` 接线到 IF-O03 / 感知接口；
2. `eval.runner` 注入 executor 跑 3 轮评测 + 失败注入；补齐复合技能 C02–C11；
3. 按 `ARCHITECTURE.md` §9 的 G1–G9 与架构师确认后修订上游文档并记 `change_log`。
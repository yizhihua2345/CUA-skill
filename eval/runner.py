"""IF-E01 评测运行接口：``run_eval(taskset, config)`` + CLI。

用法::

    python -m eval.runner --set default --round 1 --dry-run
    python -m eval.runner --set default --round 1

约定（《2-4》§3.5 / 《2-2》§4）：
- 评测轮次独立入库：``eval_runs`` 的 ``(set_id, set_version, round_no)`` 唯一；
- 逐任务执行 → 自动判定（expect_json）→ 写 eval_results → 汇总写 metrics_snapshots；
- 同一任务集版本至少跑 3 轮（Challenge 线）。

骨架阶段（S0）：
- 已实现：任务集 JSON 加载与结构校验、run_id 生成、轮次计划输出、指标汇总；
- TODO(S1)：``executor`` 接入 Rust 运行时（MCP ``skill_run`` / 本地进程）执行任务，
  并写入 executions / node_events / locate_events / eval_results 等表。
"""
from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any, Callable, Optional

from .metrics import SCHEMA_VERSION, compute_metrics

DEFAULT_TASKSETS_DIR = Path("tasksets")


def load_taskset(source: str | Path | dict) -> dict:
    """加载任务集：路径（.json）或已解析 dict。"""
    if isinstance(source, dict):
        data = source
    else:
        path = Path(source)
        if not path.exists() and path.parent == Path("."):
            candidate = DEFAULT_TASKSETS_DIR / path
            if candidate.exists():
                path = candidate
        with open(path, "r", encoding="utf-8") as f:
            data = json.load(f)

    if not isinstance(data, dict):
        raise ValueError("任务集必须是 JSON 对象")
    for key in ("set_id", "version", "tasks"):
        if key not in data:
            raise ValueError(f"任务集缺少必需字段: {key}")
    if not isinstance(data["tasks"], list):
        raise ValueError("taskset.tasks 必须是数组")
    return data


def make_run_id(set_id: str, round_no: int) -> str:
    return f"eval-{set_id}-r{round_no}-{int(time.time())}"


def run_eval(
    taskset: str | Path | dict,
    config: Optional[dict] = None,
    executor: Optional[Callable[[dict], dict]] = None,
) -> dict:
    """IF-E01 评测运行接口。

    Args:
        taskset: 任务集路径或 dict（``set_id`` / ``version`` / ``tasks``）。
        config: 运行配置：
            - ``round_no`` (int，默认 1)
            - ``run_id`` (str，可选)
            - ``test_dir`` (str，隔离测试目录，供判定)
            - ``max_tasks`` (int，可选，抽样上限)
        executor: 可选的逐任务执行回调 —— 入参 task dict，返回结果 dict
            （至少含 ``ok``；可含 steps / elapsed_ms / locate / vision_calls /
            recovery_injected / recovery_succeeded）。

    Returns:
        dict：运行计划 + 指标（若 executor 已注入）。
    """
    config = dict(config or {})
    data = load_taskset(taskset)

    set_id = str(data["set_id"])
    set_version = str(data["version"])
    round_no = int(config.get("round_no", 1))
    run_id = str(config.get("run_id") or make_run_id(set_id, round_no))

    tasks = list(data["tasks"])
    max_tasks = config.get("max_tasks")
    if max_tasks:
        tasks = tasks[: int(max_tasks)]

    plan = [
        {
            "task_id": t.get("task_id"),
            "scene": t.get("scene"),
            "min_steps": t.get("min_steps"),
            "description": t.get("description"),
        }
        for t in tasks
    ]

    envelope: dict[str, Any] = {
        "schema_version": SCHEMA_VERSION,
        "run_id": run_id,
        "set_id": set_id,
        "set_version": set_version,
        "round_no": round_no,
        "task_count": len(tasks),
        "plan": plan,
        "status": "planned",
    }

    if executor is None:
        envelope["note"] = (
            "SKELETON: 未注入 executor（S1 里程碑接入 Rust 运行时执行任务）；"
            "本次仅产出运行计划，不写入 eval_runs / eval_results。"
        )
        return envelope

    results: list[dict] = []
    for task in tasks:
        outcome = executor(task) or {}
        row = {
            "task_id": task.get("task_id"),
            "ok": bool(outcome.get("ok")),
            "min_steps": task.get("min_steps") or 0,
            "steps": outcome.get("steps", 0),
            "elapsed_ms": outcome.get("elapsed_ms", 0),
            "vision_calls": outcome.get("vision_calls", 0),
            "locate": outcome.get("locate", []),
            "recovery_injected": outcome.get("recovery_injected", 0),
            "recovery_succeeded": outcome.get("recovery_succeeded", 0),
        }
        results.append(row)

    envelope["results"] = results
    envelope["metrics"] = compute_metrics(results)
    envelope["status"] = "finished"
    return envelope


def main(argv: Optional[list[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="IF-E01 评测运行（骨架）")
    parser.add_argument("--set", dest="set_name", default="default", help="任务集名称（tasksets/<name>.tasks.json）")
    parser.add_argument("--round", type=int, default=1, help="评测轮次号")
    parser.add_argument("--tasksets-dir", default=str(DEFAULT_TASKSETS_DIR))
    parser.add_argument("--dry-run", action="store_true", help="只输出运行计划，不执行")
    parser.add_argument("--out", help="把运行计划/结果 JSON 写到文件")
    args = parser.parse_args(argv)

    # 骨架阶段（S0）无论是否 --dry-run 都只产出运行计划；
    # S1 接入执行器后，未带 --dry-run 时走真实评测执行。
    taskset_path = Path(args.tasksets_dir) / f"{args.set_name}.tasks.json"
    try:
        result = run_eval(taskset_path, {"round_no": args.round})
    except FileNotFoundError:
        print(f"任务集不存在: {taskset_path}", file=sys.stderr)
        return 3
    except ValueError as exc:
        print(f"任务集校验失败: {exc}", file=sys.stderr)
        return 3

    text = json.dumps(result, ensure_ascii=False, indent=2)
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
    print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
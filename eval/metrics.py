"""IF-E02 统计接口：``compute_metrics(results) -> 指标字典``。

口径（《5_技术规范》§统计口径 / 《2-1》§14）：
- 任务成功率 = ok 任务数 / 总任务数；
- 长时序完成率 = min_steps ≥ 8 子集中的 ok 任务数 / 该子集任务数；
- 失败恢复成功率 = 恢复后继续并完成的注入失败事件数 / 注入失败事件总数；
- 定位统计按 method（uia / vision / coordinate）分组：total / succeeded / rate；
- 平均步数、平均耗时、视觉调用/任务（附分子/分母原始计数，便于复核）。

CLI: ``python -m eval.metrics --run <run_id>``（从 SQLite 读取后计算，TODO(S1)）。
"""
from __future__ import annotations

import json
import sys
from typing import Iterable, Optional

SCHEMA_VERSION = "1.0"

LONG_HORIZON_MIN_STEPS = 8


def _rate(num: int, den: int) -> Optional[float]:
    return round(num / den, 4) if den else None


def compute_metrics(results: Iterable[dict]) -> dict:
    """输入逐任务结果，输出指标快照（含分子/分母原始计数）。

    ``results`` 每项可含字段（缺省按 0/空处理）::

        {
          "task_id": "...", "ok": true/false, "min_steps": 8,
          "steps": 12, "elapsed_ms": 41200, "vision_calls": 2,
          "locate": [{"method": "uia", "success": true}, ...],
          "recovery_injected": 1, "recovery_succeeded": 1
        }
    """
    rows = list(results)
    total = len(rows)
    ok_count = sum(1 for r in rows if r.get("ok"))

    long_rows = [r for r in rows if int(r.get("min_steps") or 0) >= LONG_HORIZON_MIN_STEPS]
    long_ok = sum(1 for r in long_rows if r.get("ok"))

    injected = sum(int(r.get("recovery_injected") or 0) for r in rows)
    recovered = sum(int(r.get("recovery_succeeded") or 0) for r in rows)

    by_method: dict[str, dict] = {}
    for method in ("uia", "vision", "coordinate"):
        m_total = 0
        m_ok = 0
        for r in rows:
            for e in r.get("locate") or []:
                if e.get("method") == method:
                    m_total += 1
                    if e.get("success"):
                        m_ok += 1
        by_method[method] = {
            "total": m_total,
            "succeeded": m_ok,
            "rate": _rate(m_ok, m_total),
        }

    steps_total = sum(int(r.get("steps") or 0) for r in rows)
    elapsed_total = sum(int(r.get("elapsed_ms") or 0) for r in rows)
    vision_total = sum(int(r.get("vision_calls") or 0) for r in rows)

    return {
        "schema_version": SCHEMA_VERSION,
        "task_success": {"num": ok_count, "den": total, "rate": _rate(ok_count, total)},
        "long_horizon_completion": {
            "num": long_ok,
            "den": len(long_rows),
            "rate": _rate(long_ok, len(long_rows)),
            "definition": f"min_steps >= {LONG_HORIZON_MIN_STEPS}",
        },
        "recovery_success": {"num": recovered, "den": injected, "rate": _rate(recovered, injected)},
        "locate_by_method": by_method,
        "avg_steps": {
            "num": steps_total,
            "den": total,
            "value": round(steps_total / total, 2) if total else None,
        },
        "avg_elapsed_ms": {
            "num": elapsed_total,
            "den": total,
            "value": round(elapsed_total / total, 1) if total else None,
        },
        "vision_calls_per_task": {
            "num": vision_total,
            "den": total,
            "value": round(vision_total / total, 2) if total else None,
        },
    }


def main(argv: Optional[list[str]] = None) -> int:
    import argparse

    parser = argparse.ArgumentParser(description="IF-E02 统计：计算评测指标")
    parser.add_argument("--run", help="run_id（TODO(S1): 从 SQLite 读取对应轮的 eval_results 后计算）")
    parser.add_argument("--input", help="离线输入：逐任务结果 JSON 文件路径")
    args = parser.parse_args(argv)

    if args.input:
        with open(args.input, "r", encoding="utf-8") as f:
            rows = json.load(f)
        print(json.dumps(compute_metrics(rows), ensure_ascii=False, indent=2))
        return 0

    print("TODO(S1): --run 模式待接入 SQLite（eval_results / node_events / locate_events）；"
          "可先用 --input <results.json> 离线计算。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
"""失败样本归档：把一次失败执行打成标准样本包（failure_samples 表 + 目录）。

样本包目录结构::

    failure_samples/<sample_id>/
        manifest.json        # 本记录（与 failure_samples 表一行同构）
        tree_snapshot.json   # UIA 树快照（可选）
        <screenshots...>     # 失败时刻截图（可选）

失败分类 ``category`` 建议取值（与偏差标签 / 错误码对齐）：
``dialog`` / ``element_missing`` / ``timeout`` / ``locate_fail`` /
``vision_timeout`` / ``budget_exhausted`` / ``checkpoint_conflict`` / ``other``。
"""
from __future__ import annotations

import json
import shutil
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Optional

SCHEMA_VERSION = "1.0"

FAILURE_CATEGORIES = (
    "dialog",
    "element_missing",
    "timeout",
    "locate_fail",
    "vision_timeout",
    "budget_exhausted",
    "checkpoint_conflict",
    "other",
)


def _now_iso8601() -> str:
    tz = timezone(timedelta(hours=8))
    return datetime.now(tz).isoformat(timespec="seconds")


def archive_failure(
    execution_id: str,
    task_id: str,
    category: str,
    *,
    screenshots: Optional[list[str]] = None,
    tree_snapshot: Optional[dict] = None,
    trace_path: str = "",
    root_dir: str | Path = "failure_samples",
) -> dict:
    """归档失败样本；返回与 ``failure_samples`` 表同构的 dict（含 ``sample_dir``）。"""
    millis = int(time.time() * 1000)
    sample_id = f"{task_id}__{category}__{millis}"
    sample_dir = Path(root_dir) / sample_id
    sample_dir.mkdir(parents=True, exist_ok=True)

    copied: list[str] = []
    for shot in screenshots or []:
        src = Path(shot)
        if src.is_file():
            dst = sample_dir / src.name
            try:
                shutil.copy2(src, dst)
                copied.append(str(dst))
            except OSError:
                pass

    tree_path: Optional[str] = None
    if tree_snapshot is not None:
        tree_path = str(sample_dir / "tree_snapshot.json")
        (sample_dir / "tree_snapshot.json").write_text(
            json.dumps(tree_snapshot, ensure_ascii=False, indent=2), encoding="utf-8"
        )

    record = {
        "schema_version": SCHEMA_VERSION,
        "sample_id": sample_id,
        "execution_id": execution_id,
        "task_id": task_id,
        "category": category,
        "screenshot": copied[0] if copied else "",
        "tree_snapshot": tree_path,
        "trace_path": trace_path,
        "created_at": _now_iso8601(),
        "sample_dir": str(sample_dir),
    }
    (sample_dir / "manifest.json").write_text(
        json.dumps(record, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    return record
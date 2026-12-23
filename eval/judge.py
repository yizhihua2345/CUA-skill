"""自动判定（expect_json 规则）：对任务执行结果做可复算的通过/不通过判定。

说明：需求只约定 ``tasks.expect_json`` 是"自动判定规则"，未细化格式。
本模块定义 v1.0 判定规则（写入 docs/ARCHITECTURE.md 的「文档缺口」一节留档）::

    {
      "schema_version": "1.0",
      "assertions": [
        {"op": "file_exists", "path": "$target_dir/2026-09/report.docx"},
        {"op": "dir_empty",   "path": "$source_dir"},
        {"op": "file_count_ge", "path": "$target_dir", "value": 3},
        {"op": "text_contains", "path": "$target_dir/log.txt", "value": "done"}
      ]
    }

- ``path`` 中 ``$name`` 占位符由 ``context`` 代入（如 source_dir / target_dir）；
- ``op`` 取值：file_exists / dir_exists / dir_empty / file_count_ge / file_count_eq /
  text_contains / eq；
- 返回 ``{"ok": bool, "assertions": [{"op", "passed", "message"}, ...]}``。
"""
from __future__ import annotations

import re
from pathlib import Path
from typing import Any, Optional

SCHEMA_VERSION = "1.0"

SUPPORTED_OPS = (
    "file_exists",
    "dir_exists",
    "dir_empty",
    "file_count_ge",
    "file_count_eq",
    "text_contains",
    "eq",
)

_REF = re.compile(r"\$([A-Za-z_][A-Za-z0-9_]*)")


def _substitute(text: str, context: dict) -> str:
    def repl(m: re.Match) -> str:
        key = m.group(1)
        return str(context.get(key, m.group(0)))

    return _REF.sub(repl, text)


def _expand(text: str, context: dict, max_rounds: int = 3) -> str:
    """多轮代入占位符，支持嵌套（如 output → $TEST_DIR/output → 绝对路径）。"""
    for _ in range(max_rounds):
        new = _substitute(text, context)
        if new == text:
            break
        text = new
    return text


def _check(assertion: dict, base: Path, context: dict) -> tuple[bool, str]:
    op = assertion.get("op", "")
    raw_path = assertion.get("path")
    path = base / _expand(str(raw_path), context) if raw_path is not None else None

    if op == "file_exists":
        ok = bool(path and path.is_file())
        return ok, f"{path} {'存在' if ok else '不存在（或不是文件）'}"
    if op == "dir_exists":
        ok = bool(path and path.is_dir())
        return ok, f"{path} {'存在' if ok else '不存在（或不是目录）'}"
    if op == "dir_empty":
        ok = bool(path and path.is_dir() and not any(path.iterdir()))
        return ok, f"{path} {'为空' if ok else '非空或不存在'}"
    if op in ("file_count_ge", "file_count_eq"):
        value = int(assertion.get("value", 0))
        count = sum(1 for p in path.rglob("*") if p.is_file()) if (path and path.is_dir()) else 0
        ok = count >= value if op == "file_count_ge" else count == value
        return ok, f"{path} 文件数={count}，期望 {'≥' if op == 'file_count_ge' else '='} {value}"
    if op == "text_contains":
        value = str(assertion.get("value", ""))
        try:
            text = path.read_text(encoding="utf-8", errors="ignore") if path else ""
        except OSError:
            text = ""
        ok = value in text
        return ok, f"{path} {'包含' if ok else '不包含'} {value!r}"
    if op == "eq":
        ok = assertion.get("actual") == assertion.get("expected")
        return ok, f"actual={assertion.get('actual')!r} expected={assertion.get('expected')!r}"
    return False, f"未知断言 op: {op}（支持 {', '.join(SUPPORTED_OPS)}）"


def judge(
    expect: dict,
    test_dir: Optional[str | Path] = None,
    context: Optional[dict] = None,
) -> dict:
    """按 ``expect_json``（已解析为 dict）对隔离测试目录做判定。"""
    base = Path(test_dir) if test_dir is not None else Path(".")
    context = context or {}
    assertions: list[dict] = list(expect.get("assertions") or [])
    outcomes = []
    all_ok = True
    for a in assertions:
        passed, message = _check(a, base, context)
        outcomes.append({"op": a.get("op"), "passed": passed, "message": message})
        all_ok = all_ok and passed
    return {"ok": all_ok, "assertions": outcomes}


def judge_task(task: dict, test_dir: Optional[str | Path] = None) -> dict:
    """对任务字典（含 expect_json）做判定。

    上下文 = ``{"TEST_DIR": <测试目录>}`` 与 ``task["params"]`` 的合并；
    断言里的 ``$TEST_DIR`` 指向隔离测试目录根，其余 ``$name`` 取任务参数。
    """
    raw = task.get("expect_json")
    if isinstance(raw, str):
        import json

        expect = json.loads(raw) if raw.strip() else {}
    else:
        expect = raw or {}
    base = Path(test_dir) if test_dir is not None else Path(".")
    context = {"TEST_DIR": str(base), **(task.get("params") or {})}
    return judge(expect, test_dir=test_dir, context=context)
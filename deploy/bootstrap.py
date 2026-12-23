#!/usr/bin/env python
"""CUA-Skill 一键部署脚本（FR-D01）。

用法（在仓库根目录执行）::

    python deploy/bootstrap.py                  # 默认：check + init-db + import-skills
    python deploy/bootstrap.py --check          # 环境检查（Python / SQLite / Cargo / Ollama / 目录）
    python deploy/bootstrap.py --init-db        # 初始化 data/cuaskill.db（deploy/sql/schema.sql）
    python deploy/bootstrap.py --import-skills  # 导入 skills/**/*.json 到 skill_versions
    python deploy/bootstrap.py --smoke          # 冒烟：技能库计数与清单

退出码约定：0 成功；2 环境缺项；3 数据校验失败。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import sqlite3
import sys
import urllib.request
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_DB = ROOT / "data" / "cuaskill.db"
SCHEMA_SQL = ROOT / "deploy" / "sql" / "schema.sql"
SKILLS_DIR = ROOT / "skills"

PARAM_TYPES = {"path", "int", "enum", "string", "bool"}
# 循环/分组上下文里的隐式局部变量（与 runtime/src/skills/validator.rs 的 LOOP_LOCALS 对齐）
LOOP_LOCALS = {"item", "date", "group", "index"}
_REF = re.compile(r"\$([A-Za-z_][A-Za-z0-9_]*)")


# ---------------------------------------------------------------------------
# 检查
# ---------------------------------------------------------------------------
def cmd_check() -> int:
    print("== 环境检查 ==")
    critical_ok = True

    py = sys.version_info
    if py >= (3, 11):
        print(f"[OK]   Python {py.major}.{py.minor}.{py.micro}（要求 3.11+）")
    else:
        print(f"[FAIL] Python {py.major}.{py.minor}.{py.micro}（要求 3.11+）")
        critical_ok = False

    print(f"[OK]   SQLite {sqlite3.sqlite_version}")

    if shutil.which("cargo"):
        print("[OK]   cargo 已安装（Rust 运行时可用）")
    else:
        print("[WARN] 未找到 cargo：Rust 运行时暂不可构建（安装：https://rustup.rs）")

    if shutil.which("wsl"):
        pass  # 仅提示性检查，不输出噪音

    try:
        req = urllib.request.Request("http://127.0.0.1:11434/api/tags", method="GET")
        with urllib.request.urlopen(req, timeout=1.5) as resp:
            if resp.status == 200:
                print("[OK]   Ollama 可达（127.0.0.1:11434）")
            else:
                print(f"[WARN] Ollama 返回 {resp.status}：视觉兜底不可用")
    except Exception:
        print("[WARN] Ollama 不可达（127.0.0.1:11434）：视觉兜底不可用，仅影响视觉链路")

    for rel in ("skills", "prompts", "deploy/sql/schema.sql", "tasksets"):
        p = ROOT / rel
        if p.exists():
            print(f"[OK]   存在 {rel}")
        else:
            print(f"[WARN] 缺少 {rel}")
    return 0 if critical_ok else 2


# ---------------------------------------------------------------------------
# 数据库初始化
# ---------------------------------------------------------------------------
def init_db(db_path: Path) -> int:
    db_path.parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(str(db_path))
    try:
        conn.execute("PRAGMA journal_mode = WAL;")
        conn.execute("PRAGMA foreign_keys = ON;")
        conn.executescript(SCHEMA_SQL.read_text(encoding="utf-8"))
        conn.commit()
        tables = [
            r[0]
            for r in conn.execute(
                "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
            )
        ]
        views = [r[0] for r in conn.execute("SELECT name FROM sqlite_master WHERE type='view' ORDER BY name")]
        print(f"[OK]   初始化数据库 {db_path}：{len(tables)} 张表，{len(views)} 个视图")
        print("       表: " + ", ".join(tables))
        return 0
    finally:
        conn.close()


# ---------------------------------------------------------------------------
# 技能校验（与 Rust skills::validator 的子集对齐；完整校验以 Rust IF-S01 为准）
# ---------------------------------------------------------------------------
def _is_semver(v: str) -> bool:
    parts = str(v).split(".")
    return len(parts) == 3 and all(p.isdigit() for p in parts)


def validate_skill_lite(data: Any) -> list[str]:
    errors: list[str] = []
    if not isinstance(data, dict):
        return ["技能定义必须是 JSON 对象"]

    for key in ("schema_version", "skill_id", "name", "version", "kind"):
        if not data.get(key):
            errors.append(f"缺少必填字段: {key}")
    if errors:
        return errors

    kind = data.get("kind")
    if kind not in ("base", "composite"):
        errors.append(f"kind 非法: {kind}")
    if not _is_semver(data.get("version", "")):
        errors.append(f"version 非语义化版本: {data.get('version')}")

    params = data.get("params") or []
    names: set[str] = set()
    if not isinstance(params, list):
        errors.append("params 必须是数组")
        params = []
    for i, p in enumerate(params):
        if not isinstance(p, dict):
            errors.append(f"params[{i}] 必须是对象")
            continue
        pname = p.get("name", "")
        if not pname:
            errors.append(f"params[{i}].name 为空")
        elif pname in names:
            errors.append(f"params[{i}].name 重复: {pname}")
        names.add(pname)
        ptype = p.get("type")
        if ptype not in PARAM_TYPES:
            errors.append(f"params[{i}].type 非法: {ptype}")
        if ptype == "enum" and not p.get("options"):
            errors.append(f"params[{i}] 枚举缺少 options")

    if kind == "base":
        actions = data.get("actions")
        if not isinstance(actions, list) or not actions:
            errors.append("base 技能必须提供非空 actions")
        else:
            for i, a in enumerate(actions):
                if not isinstance(a, dict) or not a.get("type"):
                    errors.append(f"actions[{i}] 必须为带 type 的对象")
    elif kind == "composite":
        graph = data.get("graph") or {}
        nodes = graph.get("nodes") or []
        if len(nodes) < 2:
            errors.append("composite 技能至少 2 个节点")
        ids = {n.get("id") for n in nodes if isinstance(n, dict)}
        for i, n in enumerate(nodes):
            if not isinstance(n, dict) or not n.get("id") or not n.get("skill"):
                errors.append(f"graph.nodes[{i}] 缺少 id 或 skill")
        for i, e in enumerate(graph.get("edges") or []):
            if e.get("from") not in ids or e.get("to") not in ids:
                errors.append(f"graph.edges[{i}] 端点不存在")
        cps = graph.get("checkpoints") or []
        if len(cps) < 2:
            errors.append("composite 技能至少 2 个检查点（before:<node_id>）")
        for cp in cps:
            if not str(cp).startswith("before:") or str(cp)[7:] not in ids:
                errors.append(f"检查点声明非法: {cp}")

    # $param 引用校验
    def scan(value: Any) -> list[str]:
        found: list[str] = []
        if isinstance(value, str):
            found.extend(_REF.findall(value))
        elif isinstance(value, list):
            for v in value:
                found.extend(scan(v))
        elif isinstance(value, dict):
            for v in value.values():
                found.extend(scan(v))
        return found

    refs: list[str] = []
    if kind == "composite":
        for n in (data.get("graph") or {}).get("nodes") or []:
            if isinstance(n, dict):
                refs.extend(scan(n.get("params") or {}))
    if kind == "base":
        refs.extend(scan(data.get("actions") or []))
    for ref in sorted(set(refs)):
        if ref not in names and ref not in LOOP_LOCALS:
            errors.append(f"引用了未声明的参数: ${ref}")

    return errors


def _checksum(data: dict) -> str:
    canonical = json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


def cmd_import_skills(db_path: Path, skills_dir: Path = SKILLS_DIR) -> int:
    if not db_path.exists():
        print(f"[FAIL] 数据库不存在: {db_path}（先执行 --init-db）")
        return 2
    conn = sqlite3.connect(str(db_path))
    conn.execute("PRAGMA foreign_keys = ON;")
    imported = skipped = invalid = 0
    try:
        for path in sorted(Path(skills_dir).rglob("*.json")):
            rel = path.relative_to(ROOT)
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
            except Exception as exc:
                print(f"[INVALID] {rel}: JSON 解析失败: {exc}")
                invalid += 1
                continue

            errors = validate_skill_lite(data)
            if errors:
                print(f"[INVALID] {rel}: " + "; ".join(errors))
                invalid += 1
                continue

            skill_id, version = data["skill_id"], data["version"]
            exists = conn.execute(
                "SELECT 1 FROM skill_versions WHERE skill_id=? AND version=?",
                (skill_id, version),
            ).fetchone()
            if exists:
                skipped += 1
                continue

            meta = data.get("meta") or {}
            from datetime import datetime, timedelta, timezone

            registered_at = datetime.now(timezone(timedelta(hours=8))).isoformat(timespec="seconds")
            conn.execute(
                """INSERT INTO skill_versions
                   (skill_id, version, kind, name, scenes, tags, definition, checksum, registered_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                (
                    skill_id,
                    version,
                    data["kind"],
                    data["name"],
                    json.dumps(meta.get("scenes") or [], ensure_ascii=False),
                    json.dumps(meta.get("tags") or [], ensure_ascii=False),
                    json.dumps(data, ensure_ascii=False),
                    _checksum(data),
                    registered_at,
                ),
            )
            imported += 1
            print(f"[OK]   {skill_id}@{version} ({data['kind']}) <- {rel}")

        conn.commit()
        print(f"== 导入完成：imported={imported} skipped={skipped} invalid={invalid} ==")
        return 3 if invalid else 0
    finally:
        conn.close()


def cmd_smoke(db_path: Path) -> int:
    if not db_path.exists():
        print(f"[FAIL] 数据库不存在: {db_path}")
        return 2
    conn = sqlite3.connect(str(db_path))
    try:
        rows = conn.execute(
            "SELECT kind, COUNT(*) FROM skill_versions GROUP BY kind ORDER BY kind"
        ).fetchall()
        total = conn.execute("SELECT COUNT(*) FROM skill_versions").fetchone()[0]
        print(f"== 技能库冒烟：共 {total} 条 ==")
        for kind, cnt in rows:
            print(f"   {kind}: {cnt}")
        for (sid, ver) in conn.execute(
            "SELECT skill_id, version FROM skill_versions ORDER BY skill_id LIMIT 20"
        ):
            print(f"   - {sid}@{ver}")
        return 0 if total > 0 else 3
    finally:
        conn.close()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="CUA-Skill 一键部署脚本")
    parser.add_argument("--check", action="store_true", help="环境检查")
    parser.add_argument("--init-db", action="store_true", help="初始化 SQLite 数据库")
    parser.add_argument("--import-skills", action="store_true", help="导入技能到 skill_versions")
    parser.add_argument("--smoke", action="store_true", help="冒烟检查")
    parser.add_argument("--db", default=str(DEFAULT_DB), help="数据库路径（默认 data/cuaskill.db）")
    args = parser.parse_args(argv)

    db_path = Path(args.db)
    run_all = not (args.check or args.init_db or args.import_skills or args.smoke)

    if args.check or run_all:
        rc = cmd_check()
        if rc != 0:
            return rc
    if args.init_db or run_all:
        rc = init_db(db_path)
        if rc != 0:
            return rc
    if args.import_skills or run_all:
        rc = cmd_import_skills(db_path)
        if rc != 0:
            return rc
    if args.smoke:
        return cmd_smoke(db_path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
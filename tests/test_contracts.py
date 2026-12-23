"""契约测试（标准库 unittest，无第三方依赖）。

覆盖：
- deploy/sql/schema.sql：14 张表 / 3 视图 / 任务集冻结触发器；
- skills/**/*.json：轻量校验通过，必需基础技能与复合技能样例齐全；
- schemas/*.schema.json：可解析、错误码枚举与冻结总表一致；
- perception：错误码总表、错误信封、模型、状态标签封闭枚举、UIA 树匹配；
- eval：expect_json 判定、指标口径、评测运行（计划 / executor 注入）；
- tasksets/default.tasks.json：结构合法性。

运行：python -m unittest discover -s tests -v
"""
from __future__ import annotations

import importlib.util
import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from eval.judge import SUPPORTED_OPS, judge, judge_task  # noqa: E402
from eval.metrics import compute_metrics  # noqa: E402
from eval.runner import load_taskset, run_eval  # noqa: E402
from perception import (  # noqa: E402
    AmbiguousMatchError,
    CaptureFailedError,
    ElementNotFoundError,
    ErrorCode,
    LocateQuery,
    STATE_TAGS,
    TreeNode,
    WindowNotFoundError,
    bbox_center,
    now_iso8601,
)
from perception.errors import FROZEN_CODES, RETRYABLE  # noqa: E402
from perception.locator import find_matches  # noqa: E402

EXPECTED_TABLES = {
    "skill_versions",
    "taskset_versions",
    "tasks",
    "executions",
    "node_events",
    "locate_events",
    "checkpoints",
    "eval_runs",
    "eval_results",
    "metrics_snapshots",
    "failure_samples",
    "embeddings",
    "budget_ledger",
    "change_log",
}
EXPECTED_VIEWS = {"v_locate_stats", "v_skill_reuse", "v_eval_round"}


def _load_bootstrap():
    spec = importlib.util.spec_from_file_location(
        "cuaskill_bootstrap", ROOT / "deploy" / "bootstrap.py"
    )
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)
    return mod


class DbSchemaTests(unittest.TestCase):
    def _conn(self):
        conn = sqlite3.connect(":memory:")
        conn.executescript((ROOT / "deploy" / "sql" / "schema.sql").read_text(encoding="utf-8"))
        return conn

    def test_schema_creates_14_tables_and_3_views(self):
        conn = self._conn()
        tables = {
            r[0]
            for r in conn.execute(
                "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"
            )
        }
        views = {
            r[0]
            for r in conn.execute("SELECT name FROM sqlite_master WHERE type='view'")
        }
        self.assertEqual(tables, EXPECTED_TABLES)
        self.assertEqual(views, EXPECTED_VIEWS)

    def test_taskset_freeze_triggers_block_dml(self):
        conn = self._conn()
        conn.execute(
            "INSERT INTO taskset_versions(set_id, version, source) VALUES ('default','1.0.0','self_made')"
        )
        conn.execute(
            "INSERT INTO tasks(set_id,set_version,task_id,scene,min_steps,description,expect_json) "
            "VALUES ('default','1.0.0','t1','file_management',8,'d','{}')"
        )
        conn.execute(
            "UPDATE taskset_versions SET frozen_at='2026-12-30T00:00:00+08:00' "
            "WHERE set_id='default' AND version='1.0.0'"
        )
        with self.assertRaises(sqlite3.IntegrityError) as ctx:
            conn.execute("UPDATE tasks SET description='x' WHERE task_id='t1'")
        self.assertIn("TASKSET_FROZEN", str(ctx.exception))
        with self.assertRaises(sqlite3.IntegrityError):
            conn.execute("DELETE FROM tasks WHERE task_id='t1'")
        with self.assertRaises(sqlite3.IntegrityError):
            conn.execute(
                "INSERT INTO tasks(set_id,set_version,task_id,scene,min_steps,description,expect_json) "
                "VALUES ('default','1.0.0','t2','file_management',8,'d','{}')"
            )

    def test_unfrozen_taskset_allows_dml(self):
        conn = self._conn()
        conn.execute(
            "INSERT INTO taskset_versions(set_id, version, source) VALUES ('s','1.0.0','self_made')"
        )
        conn.execute(
            "INSERT INTO tasks(set_id,set_version,task_id,scene,min_steps,description,expect_json) "
            "VALUES ('s','1.0.0','t1','file_management',2,'d','{}')"
        )
        conn.execute("UPDATE tasks SET description='d2' WHERE task_id='t1'")
        conn.execute("DELETE FROM tasks WHERE task_id='t1'")
        self.assertEqual(conn.execute("SELECT COUNT(*) FROM tasks").fetchone()[0], 0)


class SkillFilesTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.validate = staticmethod(_load_bootstrap().validate_skill_lite)

    def _all_skill_defs(self):
        return [
            json.loads(f.read_text(encoding="utf-8"))
            for f in sorted((ROOT / "skills").rglob("*.json"))
        ]

    def test_all_skill_files_pass_lite_validation(self):
        files = sorted((ROOT / "skills").rglob("*.json"))
        self.assertGreaterEqual(len(files), 7)
        for f in files:
            with self.subTest(file=f.name):
                data = json.loads(f.read_text(encoding="utf-8"))
                self.assertEqual(self.validate(data), [])

    def test_required_base_skills_present(self):
        defs = self._all_skill_defs()
        base_ids = {d["skill_id"] for d in defs if d["kind"] == "base"}
        for required in ("app.launch", "ui.click", "ui.type_text", "fs.list_dir", "fs.move_file"):
            self.assertIn(required, base_ids)

    def test_archive_by_date_matches_spec_sample(self):
        data = json.loads(
            (ROOT / "skills" / "file_management" / "file.archive_by_date.json").read_text(
                encoding="utf-8"
            )
        )
        self.assertEqual(data["skill_id"], "file.archive_by_date")
        self.assertEqual(data["version"], "1.2.0")
        self.assertEqual([p["name"] for p in data["params"]], ["source_dir", "target_dir", "date_field", "max_files"])
        graph = data["graph"]
        self.assertEqual([n["id"] for n in graph["nodes"]], ["n1", "n2", "n3", "n4"])
        self.assertEqual([n["skill"] for n in graph["nodes"]], ["fs.list_dir", "fs.group_by_date", "fs.ensure_dir", "fs.move_file"])
        self.assertEqual(graph["checkpoints"], ["before:n3", "before:n4"])
        loop_edges = [e for e in graph["edges"] if e.get("loop")]
        self.assertEqual(len(loop_edges), 1)
        self.assertEqual(loop_edges[0]["to"], "n4")

    def test_validation_rejects_bad_skill(self):
        bad = {
            "schema_version": "1.0",
            "skill_id": "file.bad",
            "name": "坏技能",
            "version": "1.0",
            "kind": "composite",
            "params": [{"name": "a", "type": "path"}],
            "graph": {
                "nodes": [{"id": "n1", "skill": "fs.list_dir", "params": {"dir": "$nope"}}],
                "edges": [],
                "checkpoints": [],
            },
        }
        errs = self.validate(bad)
        self.assertTrue(any("version" in e for e in errs))
        self.assertTrue(any("至少 2 个节点" in e for e in errs))
        self.assertTrue(any("$nope" in e for e in errs))


class SchemaFileTests(unittest.TestCase):
    SCHEMAS = ("skill-node.schema.json", "event.schema.json", "error-envelope.schema.json")

    def test_schemas_parse(self):
        for name in self.SCHEMAS:
            data = json.loads((ROOT / "schemas" / name).read_text(encoding="utf-8"))
            self.assertEqual(data["$schema"], "http://json-schema.org/draft-07/schema#", name)

    def test_error_envelope_enum_matches_frozen_table(self):
        data = json.loads(
            (ROOT / "schemas" / "error-envelope.schema.json").read_text(encoding="utf-8")
        )
        codes = set(data["properties"]["error"]["properties"]["code"]["enum"])
        self.assertEqual(codes - {"INTERNAL_ERROR"}, set(FROZEN_CODES))

    def test_event_schema_has_seven_event_types(self):
        data = json.loads((ROOT / "schemas" / "event.schema.json").read_text(encoding="utf-8"))
        self.assertEqual(len(data["oneOf"]), 7)
        tags = [variant["properties"]["event"]["const"] for variant in data["oneOf"]]
        self.assertEqual(
            tags,
            [
                "node_started",
                "locate",
                "deviation",
                "recovery",
                "checkpoint_saved",
                "node_finished",
                "task_finished",
            ],
        )


class ErrorContractTests(unittest.TestCase):
    def test_frozen_table_has_14_unique_codes(self):
        self.assertEqual(len(FROZEN_CODES), 14)
        self.assertEqual(len(set(FROZEN_CODES)), 14)
        self.assertNotIn(ErrorCode.INTERNAL_ERROR, FROZEN_CODES)

    def test_retryable_matches_spec(self):
        self.assertEqual(
            set(RETRYABLE),
            {
                "CAPTURE_FAILED",
                "WINDOW_NOT_FOUND",
                "UIA_COM_ERROR",
                "ELEMENT_NOT_FOUND",
                "VISION_TIMEOUT",
                "NODE_TIMEOUT",
            },
        )

    def test_envelope_shape(self):
        env = ElementNotFoundError("未找到元素", detail={"node_id": "n3"}).to_envelope()
        self.assertEqual(set(env), {"error"})
        self.assertEqual(env["error"]["code"], "ELEMENT_NOT_FOUND")
        self.assertTrue(env["error"]["retryable"])
        self.assertEqual(env["error"]["detail"], {"node_id": "n3"})

    def test_error_subclasses(self):
        self.assertTrue(issubclass(CaptureFailedError, Exception))
        self.assertEqual(CaptureFailedError("x").code, "CAPTURE_FAILED")
        self.assertEqual(WindowNotFoundError("x").code, "WINDOW_NOT_FOUND")
        self.assertEqual(AmbiguousMatchError("x").code, "AMBIGUOUS_MATCH")
        self.assertFalse(AmbiguousMatchError("x").retryable)


class PerceptionModelTests(unittest.TestCase):
    def test_now_iso8601_is_shanghai(self):
        self.assertTrue(now_iso8601().endswith("+08:00"))

    def test_bbox_center(self):
        self.assertEqual(bbox_center([10, 20, 30, 40]), [20, 30])

    def test_state_tags_closed_enum(self):
        self.assertEqual(len(STATE_TAGS), 8)
        for tag in (
            "modal_dialog_open",
            "window_focus_lost",
            "element_missing",
            "element_appeared",
            "input_enabled",
            "input_disabled",
            "task_window_closed",
            "target_window_focused",
        ):
            self.assertIn(tag, STATE_TAGS)

    def test_find_matches_by_name_and_control_type(self):
        root = TreeNode(
            name="窗口",
            control_type="Window",
            bbox=[0, 0, 100, 100],
            children=[
                TreeNode(name="确定", control_type="Button", bbox=[10, 10, 30, 20]),
                TreeNode(name="取消", control_type="Button", bbox=[40, 10, 60, 20]),
                TreeNode(name="确定", control_type="Text", bbox=[10, 30, 30, 40]),
            ],
        )
        hits = find_matches(root, LocateQuery(name="确定", control_type="Button"))
        self.assertEqual(len(hits), 1)
        self.assertEqual(hits[0].bbox, [10, 10, 30, 20])

        hits2 = find_matches(root, LocateQuery(name="确定"))
        self.assertEqual(len(hits2), 2)

        self.assertEqual(find_matches(root, LocateQuery()), [])
        self.assertEqual(find_matches(None, LocateQuery(name="确定")), [])


class JudgeTests(unittest.TestCase):
    def test_judge_pass_and_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            (base / "source").mkdir()
            (base / "target" / "2026-09").mkdir(parents=True)
            (base / "target" / "2026-09" / "a.txt").write_text("会议纪要\n", encoding="utf-8")
            ctx = {"source_dir": str(base / "source"), "target_dir": str(base / "target")}
            expect = {
                "schema_version": "1.0",
                "assertions": [
                    {"op": "dir_exists", "path": "$target_dir"},
                    {"op": "file_count_ge", "path": "$target_dir", "value": 1},
                    {"op": "dir_empty", "path": "$source_dir"},
                    {"op": "text_contains", "path": "$target_dir/2026-09/a.txt", "value": "会议纪要"},
                ],
            }
            res = judge(expect, test_dir=base, context=ctx)
            self.assertTrue(res["ok"], res)
            self.assertEqual(len(res["assertions"]), 4)

            res2 = judge(
                {"assertions": [{"op": "file_exists", "path": "$source_dir/missing.txt"}]},
                test_dir=base,
                context=ctx,
            )
            self.assertFalse(res2["ok"])

    def test_judge_task_expands_test_dir_placeholder(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            (base / "output").mkdir()
            (base / "output" / "meeting_notes.txt").write_text("会议纪要", encoding="utf-8")
            task = {
                "params": {"output": "$TEST_DIR/output"},
                "expect_json": {
                    "schema_version": "1.0",
                    "assertions": [
                        {"op": "file_exists", "path": "$output/meeting_notes.txt"},
                        {"op": "text_contains", "path": "$output/meeting_notes.txt", "value": "会议纪要"},
                    ],
                },
            }
            self.assertTrue(judge_task(task, test_dir=base)["ok"])

    def test_unknown_op_is_failure(self):
        res = judge({"assertions": [{"op": "nope"}]})
        self.assertFalse(res["ok"])
        self.assertIn("未知断言", res["assertions"][0]["message"])


class MetricsTests(unittest.TestCase):
    def test_compute_metrics_rates(self):
        rows = [
            {
                "ok": True,
                "min_steps": 8,
                "steps": 10,
                "elapsed_ms": 1000,
                "vision_calls": 1,
                "locate": [{"method": "uia", "success": True}, {"method": "uia", "success": False}],
                "recovery_injected": 1,
                "recovery_succeeded": 1,
            },
            {
                "ok": False,
                "min_steps": 3,
                "steps": 4,
                "elapsed_ms": 500,
                "vision_calls": 0,
                "locate": [{"method": "vision", "success": True}],
                "recovery_injected": 1,
                "recovery_succeeded": 0,
            },
        ]
        m = compute_metrics(rows)
        self.assertEqual(m["task_success"], {"num": 1, "den": 2, "rate": 0.5})
        self.assertEqual(m["long_horizon_completion"]["num"], 1)
        self.assertEqual(m["long_horizon_completion"]["den"], 1)
        self.assertEqual(m["long_horizon_completion"]["rate"], 1.0)
        self.assertEqual(m["recovery_success"]["rate"], 0.5)
        self.assertEqual(m["locate_by_method"]["uia"]["rate"], 0.5)
        self.assertEqual(m["locate_by_method"]["vision"]["rate"], 1.0)
        self.assertIsNone(m["locate_by_method"]["coordinate"]["rate"])
        self.assertEqual(m["avg_steps"]["value"], 7.0)
        self.assertEqual(m["avg_elapsed_ms"]["value"], 750.0)
        self.assertEqual(m["vision_calls_per_task"]["value"], 0.5)

    def test_empty_results(self):
        m = compute_metrics([])
        self.assertIsNone(m["task_success"]["rate"])
        self.assertEqual(m["task_success"]["den"], 0)


class RunnerTests(unittest.TestCase):
    def test_run_eval_plan_only_without_executor(self):
        ts = load_taskset(ROOT / "tasksets" / "default.tasks.json")
        res = run_eval(ts, {"round_no": 1})
        self.assertEqual(res["status"], "planned")
        self.assertEqual(res["task_count"], len(ts["tasks"]))
        self.assertEqual(res["round_no"], 1)
        self.assertTrue(res["run_id"].startswith("eval-default-r1-"))
        self.assertIn("note", res)

    def test_run_eval_with_executor(self):
        ts = {
            "set_id": "mini",
            "version": "1.0.0",
            "tasks": [
                {"task_id": "a", "scene": "file_management", "min_steps": 2},
                {"task_id": "b", "scene": "file_management", "min_steps": 8},
            ],
        }
        res = run_eval(
            ts,
            {"round_no": 2},
            executor=lambda t: {"ok": t["task_id"] == "a", "steps": 3, "elapsed_ms": 100},
        )
        self.assertEqual(res["status"], "finished")
        self.assertEqual(res["metrics"]["task_success"]["rate"], 0.5)
        self.assertEqual(len(res["results"]), 2)

    def test_load_taskset_rejects_missing_fields(self):
        with self.assertRaises(ValueError):
            load_taskset({"set_id": "x", "tasks": []})


class TaskSetTests(unittest.TestCase):
    def test_default_taskset_structure(self):
        data = json.loads(
            (ROOT / "tasksets" / "default.tasks.json").read_text(encoding="utf-8")
        )
        self.assertEqual(data["set_id"], "default")
        self.assertTrue(data["tasks"])
        seen: set[str] = set()
        long_count = 0
        for t in data["tasks"]:
            for key in ("task_id", "scene", "min_steps", "description", "expect_json"):
                self.assertIn(key, t, t.get("task_id"))
            self.assertIn(t["scene"], ("file_management", "office_doc"))
            self.assertNotIn(t["task_id"], seen)
            seen.add(t["task_id"])
            self.assertIsInstance(t["min_steps"], int)
            if t["min_steps"] >= 8:
                long_count += 1
            for a in t["expect_json"]["assertions"]:
                self.assertIn(a["op"], SUPPORTED_OPS)
        self.assertGreaterEqual(long_count, 1)


if __name__ == "__main__":
    unittest.main()
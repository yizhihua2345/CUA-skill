-- =============================================================================
-- CUA-Skill SQLite 数据库模式
-- 依据：《2-4 数据库说明书》V1.0 §3（DDL）、§5（视图）、§6（触发器/冻结规则）
-- 目标库：data/cuaskill.db（单文件，随交付物打包）
--
-- 连接约定（由连接层在打开连接后设置，不写在模式文件里）：
--   PRAGMA journal_mode = WAL;   -- 单写连接 + 多读连接
--   PRAGMA foreign_keys = ON;
--
-- 说明：2-4 §2 文字写“12 张表”，但其 §3 实际给出 14 个 CREATE TABLE，
--       本模式以 §3 的表结构为准（见 docs/ARCHITECTURE.md “文档缺口”一节）。
-- =============================================================================

-- ---------------------------------------------------------------------------
-- 3.1 技能表
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS skill_versions (
    skill_id      TEXT NOT NULL,
    version       TEXT NOT NULL,            -- 语义化版本 1.2.0
    kind          TEXT NOT NULL CHECK (kind IN ('base', 'composite')),
    name          TEXT NOT NULL,
    scenes        TEXT NOT NULL,            -- JSON 数组
    tags          TEXT NOT NULL,            -- JSON 数组
    definition    TEXT NOT NULL,            -- SkillNode JSON 全文
    checksum      TEXT NOT NULL,            -- SHA-256，复现时校验技能未被篡改
    registered_at TEXT NOT NULL,            -- ISO 8601 + Asia/Shanghai
    PRIMARY KEY (skill_id, version)
);
CREATE INDEX IF NOT EXISTS idx_skill_kind ON skill_versions(kind);
CREATE INDEX IF NOT EXISTS idx_skill_registered ON skill_versions(registered_at);

-- ---------------------------------------------------------------------------
-- 3.2 任务集与任务表
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS taskset_versions (
    set_id      TEXT NOT NULL,
    version     TEXT NOT NULL,
    source      TEXT NOT NULL,              -- waa_subset | self_made
    frozen_at   TEXT,                       -- D7 冻结时间，NULL 表示未冻结
    PRIMARY KEY (set_id, version)
);

CREATE TABLE IF NOT EXISTS tasks (
    task_id      TEXT PRIMARY KEY,
    set_id       TEXT NOT NULL,
    set_version  TEXT NOT NULL,
    scene        TEXT NOT NULL,             -- file_management | office_doc
    min_steps    INTEGER NOT NULL,          -- 长时序判定用（>=8）
    description  TEXT NOT NULL,
    expect_json  TEXT NOT NULL,             -- 自动判定规则（见 5_技术规范 §7）
    FOREIGN KEY (set_id, set_version) REFERENCES taskset_versions(set_id, set_version)
);
CREATE INDEX IF NOT EXISTS idx_tasks_scene ON tasks(scene);

-- 冻结规则（§3.2）：frozen_at 非空后，应用层拒绝对该版本任务的
-- INSERT / UPDATE / DELETE（由下列触发器强制）。
CREATE TRIGGER IF NOT EXISTS trg_tasks_frozen_insert
BEFORE INSERT ON tasks
BEGIN
    SELECT CASE
        WHEN (SELECT frozen_at FROM taskset_versions
              WHERE set_id = NEW.set_id AND version = NEW.set_version) IS NOT NULL
        THEN RAISE(ABORT, 'TASKSET_FROZEN: task set version is frozen (read-only)')
    END;
END;

CREATE TRIGGER IF NOT EXISTS trg_tasks_frozen_update
BEFORE UPDATE ON tasks
BEGIN
    SELECT CASE
        WHEN (SELECT frozen_at FROM taskset_versions
              WHERE set_id = OLD.set_id AND version = OLD.set_version) IS NOT NULL
        THEN RAISE(ABORT, 'TASKSET_FROZEN: task set version is frozen (read-only)')
    END;
END;

CREATE TRIGGER IF NOT EXISTS trg_tasks_frozen_delete
BEFORE DELETE ON tasks
BEGIN
    SELECT CASE
        WHEN (SELECT frozen_at FROM taskset_versions
              WHERE set_id = OLD.set_id AND version = OLD.set_version) IS NOT NULL
        THEN RAISE(ABORT, 'TASKSET_FROZEN: task set version is frozen (read-only)')
    END;
END;

-- ---------------------------------------------------------------------------
-- 3.3 执行与事件表
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS executions (
    execution_id    TEXT PRIMARY KEY,
    task_id         TEXT NOT NULL,
    taskset_version TEXT NOT NULL,
    started_at      TEXT NOT NULL,
    finished_at     TEXT,
    ok              INTEGER,                -- 0/1/NULL(进行中)
    total_ms        INTEGER,
    fail_reason     TEXT,                   -- 失败原因分类
    trace_id        TEXT NOT NULL,
    UNIQUE (task_id, taskset_version, started_at)
);

CREATE TABLE IF NOT EXISTS node_events (
    event_id      INTEGER PRIMARY KEY AUTOINCREMENT,
    execution_id  TEXT NOT NULL,
    node_id       TEXT NOT NULL,
    skill_id      TEXT NOT NULL,
    skill_version TEXT NOT NULL,
    event_type    TEXT NOT NULL,            -- node_started|node_finished|deviation|recovery|checkpoint_saved|...
    attempt       INTEGER NOT NULL DEFAULT 1,
    ok            INTEGER,
    elapsed_ms    INTEGER,
    ts            TEXT NOT NULL,
    payload       TEXT                      -- JSON 附加信息
);
CREATE INDEX IF NOT EXISTS idx_events_exec ON node_events(execution_id, ts);

CREATE TABLE IF NOT EXISTS locate_events (
    event_id      INTEGER PRIMARY KEY AUTOINCREMENT,
    execution_id  TEXT NOT NULL,
    node_id       TEXT NOT NULL,
    method        TEXT NOT NULL CHECK (method IN ('uia', 'vision', 'coordinate')),
    confidence    REAL,
    elapsed_ms    INTEGER,
    success       INTEGER,
    ts            TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_locate_method ON locate_events(method, success);

-- ---------------------------------------------------------------------------
-- 3.4 检查点表
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS checkpoints (
    checkpoint_id TEXT PRIMARY KEY,
    execution_id  TEXT NOT NULL,
    node_id       TEXT NOT NULL,
    payload_path  TEXT NOT NULL,            -- 大载荷落文件，库存路径
    size_mb       REAL NOT NULL,
    created_at    TEXT NOT NULL,
    restored_at   TEXT
);
CREATE INDEX IF NOT EXISTS idx_ckpt_exec ON checkpoints(execution_id);

-- ---------------------------------------------------------------------------
-- 3.5 评测表
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS eval_runs (
    run_id       TEXT PRIMARY KEY,
    set_id       TEXT NOT NULL,
    set_version  TEXT NOT NULL,
    round_no     INTEGER NOT NULL,          -- 第几轮（>=3）
    started_at   TEXT NOT NULL,
    finished_at  TEXT,
    vm_snapshot  TEXT NOT NULL,             -- 镜像标识
    UNIQUE (set_id, set_version, round_no)
);

CREATE TABLE IF NOT EXISTS eval_results (
    run_id        TEXT NOT NULL,
    task_id       TEXT NOT NULL,
    execution_id  TEXT NOT NULL,
    ok            INTEGER NOT NULL,
    fail_reason   TEXT,
    PRIMARY KEY (run_id, task_id)
);

CREATE TABLE IF NOT EXISTS metrics_snapshots (
    run_id       TEXT PRIMARY KEY,
    metric_json  TEXT NOT NULL,             -- 含分子/分母原始计数，如 {"task_success":{"num":33,"den":60}}
    generated_at TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- 3.6 失败样本、向量与预算表
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS failure_samples (
    sample_id     TEXT PRIMARY KEY,
    execution_id  TEXT NOT NULL,
    task_id       TEXT NOT NULL,
    category      TEXT NOT NULL,            -- dialog|element_missing|timeout|locate_fail|...
    screenshot    TEXT NOT NULL,
    tree_snapshot TEXT,
    trace_path    TEXT NOT NULL,
    created_at    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_fail_cat ON failure_samples(category);

CREATE TABLE IF NOT EXISTS embeddings (
    owner_id    TEXT NOT NULL,              -- skill_id 或 task_id
    owner_type  TEXT NOT NULL CHECK (owner_type IN ('skill', 'task')),
    model       TEXT NOT NULL,
    vector      BLOB NOT NULL,              -- float32 数组
    updated_at  TEXT NOT NULL,
    PRIMARY KEY (owner_id, owner_type, model)
);

CREATE TABLE IF NOT EXISTS budget_ledger (
    entry_id     INTEGER PRIMARY KEY AUTOINCREMENT,
    execution_id TEXT,
    kind         TEXT NOT NULL CHECK (kind IN ('vision_local', 'vision_cloud', 'tokens')),
    count        INTEGER NOT NULL,
    cost_cny     REAL NOT NULL DEFAULT 0,
    ts           TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_budget_kind ON budget_ledger(kind, ts);

CREATE TABLE IF NOT EXISTS change_log (
    change_id   TEXT PRIMARY KEY,
    artifact    TEXT NOT NULL,              -- 2-1 / 2-2 / 项目计划...
    summary     TEXT NOT NULL,
    kind        TEXT NOT NULL,              -- addition|reduction|correction
    decided_at  TEXT NOT NULL,
    decided_by  TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- §5 视图与报表支撑
-- ---------------------------------------------------------------------------
CREATE VIEW IF NOT EXISTS v_locate_stats AS
SELECT method,
       COUNT(*)                         AS total,
       SUM(success)                     AS succeeded,
       ROUND(1.0 * SUM(success) / COUNT(*), 4) AS rate,
       AVG(elapsed_ms)                  AS avg_ms
FROM locate_events
GROUP BY method;

-- 跨任务上下文去重口径：同一任务内重复调用不计入复用次数（评审意见 6）
CREATE VIEW IF NOT EXISTS v_skill_reuse AS
SELECT skill_id,
       COUNT(DISTINCT execution_id) AS cross_task_reuse
FROM node_events
WHERE event_type = 'node_finished' AND ok = 1
GROUP BY skill_id;

CREATE VIEW IF NOT EXISTS v_eval_round AS
SELECT r.round_no, r.set_version,
       SUM(e.ok) AS succeeded, COUNT(*) AS total
FROM eval_runs r
JOIN eval_results e ON e.run_id = r.run_id
GROUP BY r.round_no, r.set_version;
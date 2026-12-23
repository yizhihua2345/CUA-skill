//! IF-O02 `plan`：任务 → 技能图绑定（《2-2》§4.2）。
//!
//! 入参：结构化 Task（来自 IF-O01）；
//! 出参：`{"task_id": "...", "skill_id": "...", "graph": {...}, "estimated_steps": 4, "checkpoint_plan": [...]}`；
//! 失败返回 PLAN_FAILED（无可用技能 / 参数不足）。
//!
//! 策略（骨架版）：
//! 1. `intent` → 候选技能 id 的直连映射（精确命中）；
//! 2. 直连未命中 → 技能检索（IF-S03）取 top1；
//! 3. 复合技能直接使用其 graph；基础技能包装成单节点图。

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Map;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::skills::registry::get_skill_with_conn;
use crate::skills::schema::{GraphNode, SkillGraph, SkillKind};
use crate::skills::search::search;
use crate::runtime::task::Task;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskPlan {
    pub task_id: String,
    pub skill_id: String,
    pub skill_version: String,
    pub graph: SkillGraph,
    pub estimated_steps: usize,
    pub checkpoint_plan: Vec<String>,
}

/// 意图 → 候选技能 id（直连映射）。
pub fn candidate_for(intent: &str) -> Option<&'static str> {
    match intent {
        "archive_by_date" => Some("file.archive_by_date"),
        "list_directory" => Some("fs.list_dir"),
        _ => None,
    }
}

/// 规划入口。
pub fn plan(task: &Task, conn: &Connection) -> AppResult<TaskPlan> {
    // 1) 意图直连
    let mut skill_id = candidate_for(&task.intent).map(str::to_string);

    // 2) 检索兜底
    if skill_id.is_none() {
        let hits = search(conn, &format!("{} {}", task.intent, task.scene), 3)?;
        skill_id = hits.into_iter().next().map(|h| h.skill_id);
    }

    let skill_id = skill_id.ok_or_else(|| {
        AppError::new(
            ErrorCode::PlanFailed,
            format!("没有可用技能能完成意图 `{}`（scene={}）", task.intent, task.scene),
        )
    })?;

    // 3) 取技能定义
    let node = get_skill_with_conn(conn, &skill_id, None)?.ok_or_else(|| {
        AppError::new(ErrorCode::PlanFailed, format!("技能未注册: {skill_id}"))
    })?;

    // 4) 组装任务图
    let graph = match node.kind {
        SkillKind::Composite => node.graph.clone().ok_or_else(|| {
            AppError::new(ErrorCode::PlanFailed, format!("复合技能缺少 graph: {skill_id}"))
        })?,
        SkillKind::Base => SkillGraph {
            nodes: vec![GraphNode {
                id: "n1".to_string(),
                skill: node.skill_id.clone(),
                params: task_params_to_node_params(task),
            }],
            edges: Vec::new(),
            checkpoints: vec!["before:n1".to_string()],
        },
    };

    let estimated_steps = graph.nodes.len();
    let checkpoint_plan = graph.checkpoints.clone();

    Ok(TaskPlan {
        task_id: task.task_id.clone(),
        skill_id: node.skill_id,
        skill_version: node.version,
        graph,
        estimated_steps,
        checkpoint_plan,
    })
}

fn task_params_to_node_params(task: &Task) -> Map<String, serde_json::Value> {
    task.params
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}
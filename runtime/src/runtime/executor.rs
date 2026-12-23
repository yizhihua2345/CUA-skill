//! IF-O03 `execute`：按技能图执行（超时、事件流、恢复决策、断点）。
//!
//! 说明（骨架版）：
//! - 节点的真实动作由 [`NodeDriver`] 承担（生产实现 = Rust↔Python 感知桥 + 动作执行；
//!   测试/联调可用 [`DryRunDriver`] 干跑）；
//! - 本执行器负责：按节点声明顺序调度、逐节点超时判定（默认 60s）、
//!   失败时产出 deviation 事件并调用 [`decide_recovery`]，按决策重试或中止，
//!   输出与《2-2》§8 一致的事件流；
//! - TODO(S1)：向量时钟/并行分支、loop 节点、checkpoint_restore 实际回滚、事件落库。

use std::time::Instant;

use serde_json::{Map, Value};

use crate::error::{AppResult, ErrorCode};
use crate::observe::now_iso8601;
use crate::runtime::events::ExecEvent;
use crate::runtime::recovery::{decide_recovery, RecoveryAction};
use crate::runtime::state_machine::StateMachine;
use crate::skills::schema::{GraphNode, SkillGraph};
use crate::SCHEMA_VERSION;

#[derive(Debug, Clone)]
pub struct NodeOutcome {
    pub ok: bool,
    pub elapsed_ms: u64,
    pub evidence: Option<String>,
}

/// 节点执行驱动（依赖倒置：执行器不直接依赖感知/动作实现）。
pub trait NodeDriver {
    fn run_node(&self, node: &GraphNode, resolved: &Map<String, Value>) -> AppResult<NodeOutcome>;
}

/// 干跑驱动：不触碰真实桌面，节点一律成功（链路自测用）。
pub struct DryRunDriver;

impl NodeDriver for DryRunDriver {
    fn run_node(&self, _node: &GraphNode, _resolved: &Map<String, Value>) -> AppResult<NodeOutcome> {
        Ok(NodeOutcome {
            ok: true,
            elapsed_ms: 0,
            evidence: None,
        })
    }
}

pub struct Executor<'a> {
    pub task_id: String,
    pub node_timeout_s: u64,
    pub driver: &'a dyn NodeDriver,
}

impl<'a> Executor<'a> {
    pub fn new(task_id: impl Into<String>, node_timeout_s: u64, driver: &'a dyn NodeDriver) -> Self {
        Self {
            task_id: task_id.into(),
            node_timeout_s,
            driver,
        }
    }

    /// 执行技能图，返回完整事件流（调用方负责落库 / 上报）。
    pub fn execute(&self, graph: &SkillGraph, resolved: &Map<String, Value>) -> Vec<ExecEvent> {
        let mut events: Vec<ExecEvent> = Vec::new();
        let mut sm = StateMachine::new(self.task_id.clone());
        let task_start = Instant::now();
        let mut fail_reason: Option<String> = None;

        'nodes: for node in &graph.nodes {
            sm.start_node(&node.id);

            loop {
                let attempt = sm.attempt;
                events.push(ExecEvent::NodeStarted {
                    schema_version: SCHEMA_VERSION.to_string(),
                    task_id: self.task_id.clone(),
                    node_id: node.id.clone(),
                    attempt,
                    ts: now_iso8601(),
                });

                let node_start = Instant::now();
                let result = self.driver.run_node(node, resolved);
                let elapsed_ms = node_start.elapsed().as_millis() as u64;
                let timed_out = elapsed_ms > self.node_timeout_s.saturating_mul(1000);

                match result {
                    Ok(outcome) if outcome.ok && !timed_out => {
                        sm.finish_node(true);
                        events.push(ExecEvent::NodeFinished {
                            schema_version: SCHEMA_VERSION.to_string(),
                            task_id: self.task_id.clone(),
                            node_id: node.id.clone(),
                            ok: true,
                            elapsed_ms,
                            fail_reason: None,
                            ts: now_iso8601(),
                        });
                        break;
                    }
                    other => {
                        let (tag, reason) = deviation_from(&other, timed_out);
                        events.push(ExecEvent::Deviation {
                            schema_version: SCHEMA_VERSION.to_string(),
                            task_id: self.task_id.clone(),
                            node_id: node.id.clone(),
                            tag: tag.clone(),
                            evidence: Some(reason.clone()),
                            ts: now_iso8601(),
                        });

                        let decision = decide_recovery(&tag, attempt);
                        let action_str = serde_json::to_value(decision.action)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_string))
                            .unwrap_or_else(|| "abort".to_string());
                        events.push(ExecEvent::Recovery {
                            schema_version: SCHEMA_VERSION.to_string(),
                            task_id: self.task_id.clone(),
                            node_id: node.id.clone(),
                            action: action_str,
                            attempt,
                            reason: decision.reason.clone(),
                            ts: now_iso8601(),
                        });

                        let max_retries = decision
                            .policy
                            .get("max_retries")
                            .and_then(Value::as_u64)
                            .unwrap_or(0) as u32;
                        let can_retry = attempt <= max_retries;

                        match decision.action {
                            RecoveryAction::Retry | RecoveryAction::FallbackLocate if can_retry => {
                                sm.on_deviation();
                                sm.resume_after_recovery();
                                continue;
                            }
                            _ => {
                                sm.finish_node(false);
                                events.push(ExecEvent::NodeFinished {
                                    schema_version: SCHEMA_VERSION.to_string(),
                                    task_id: self.task_id.clone(),
                                    node_id: node.id.clone(),
                                    ok: false,
                                    elapsed_ms,
                                    fail_reason: Some(reason.clone()),
                                    ts: now_iso8601(),
                                });
                                fail_reason = Some(reason);
                                break 'nodes;
                            }
                        }
                    }
                }
            }
        }

        let ok = fail_reason.is_none();
        let total_ms = task_start.elapsed().as_millis() as u64;
        sm.finish_task();
        events.push(ExecEvent::TaskFinished {
            schema_version: SCHEMA_VERSION.to_string(),
            task_id: self.task_id.clone(),
            ok,
            total_ms,
            fail_reason,
            evidence: None,
            ts: now_iso8601(),
        });
        events
    }
}

/// 从节点执行结果推导偏差标签与证据说明。
///
/// 注：真实实现中偏差标签由感知层（Python）上报（2-1 §6 的 5 类）；
/// 这里按错误码做保守映射，未知情况交给 decide_recovery 的 abort 分支。
fn deviation_from(result: &AppResult<NodeOutcome>, timed_out: bool) -> (String, String) {
    if timed_out {
        return ("node_timeout".to_string(), "节点执行超时".to_string());
    }
    match result {
        Ok(outcome) => (
            "element_missing".to_string(),
            outcome
                .evidence
                .clone()
                .unwrap_or_else(|| "节点返回失败".to_string()),
        ),
        Err(err) => {
            let tag = match err.code {
                ErrorCode::ElementNotFound => "element_missing",
                ErrorCode::WindowNotFound => "task_window_closed",
                ErrorCode::NodeTimeout => "node_timeout",
                _ => "element_missing",
            };
            (tag.to_string(), err.message.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use crate::skills::schema::GraphNode;
    use serde_json::json;

    struct FailOnceDriver;

    impl NodeDriver for FailOnceDriver {
        fn run_node(&self, node: &GraphNode, _resolved: &Map<String, Value>) -> AppResult<NodeOutcome> {
            if node.id == "n2" {
                return Err(AppError::new(ErrorCode::ElementNotFound, "按钮未找到"));
            }
            Ok(NodeOutcome { ok: true, elapsed_ms: 1, evidence: None })
        }
    }

    fn graph() -> SkillGraph {
        let mut n1_params = Map::new();
        n1_params.insert("dir".into(), json!("sandbox/downloads"));
        SkillGraph {
            nodes: vec![
                GraphNode { id: "n1".into(), skill: "fs.list_dir".into(), params: n1_params },
                GraphNode { id: "n2".into(), skill: "fs.move_file".into(), params: Map::new() },
            ],
            edges: vec![],
            checkpoints: vec!["before:n1".into()],
        }
    }

    #[test]
    fn dry_run_emits_start_and_finish_events() {
        let exec = Executor::new("t1", 60, &DryRunDriver);
        let events = exec.execute(&graph(), &Map::new());
        let kinds: Vec<&str> = events
            .iter()
            .map(|e| match e {
                ExecEvent::NodeStarted { .. } => "node_started",
                ExecEvent::NodeFinished { .. } => "node_finished",
                ExecEvent::TaskFinished { .. } => "task_finished",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, vec!["node_started", "node_finished", "node_started", "node_finished", "task_finished"]);
    }

    #[test]
    fn element_missing_goes_fallback_locate_then_checkpoint_then_stops() {
        let exec = Executor::new("t1", 60, &FailOnceDriver);
        let events = exec.execute(&graph(), &Map::new());
        // n1 成功；n2 第一次偏差 → fallback_locate，第二次 → checkpoint_restore → 返回中止
        let finished_flags: Vec<bool> = events
            .iter()
            .filter_map(|e| match e {
                ExecEvent::NodeFinished { ok, .. } => Some(*ok),
                _ => None,
            })
            .collect();
        assert_eq!(finished_flags, vec![true, false]);
        let last = events.last().unwrap();
        match last {
            ExecEvent::TaskFinished { ok, .. } => assert!(!ok),
            _ => panic!("last event must be task_finished"),
        }
    }
}
//! 状态机（《2-2》§7“状态机消费事件流”）：当前节点、尝试次数、恢复分支。
//!
//! 状态迁移（节点粒度）：
//! `Pending → Running → Done | Failed`
//! `Running --deviation--> Recovering --(retry/fallback)--> Running`
//! `Recovering --(checkpoint_restore)--> Pending`（由 Executor 重新从检查点节点开始）
//!
//! 设计约定：状态机本身不做 IO、不执行动作——只维护运行态并给 Executor 决策依据。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodePhase {
    Pending,
    Running,
    Recovering,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateMachine {
    pub task_id: String,
    pub current_node: Option<String>,
    /// 当前节点已尝试次数（从 1 起）。
    pub attempt: u32,
    pub phase: NodePhase,
    /// 本任务累计重试次数（用于预算与审计）。
    pub total_retries: u32,
    pub finished: bool,
}

impl StateMachine {
    pub fn new(task_id: impl Into<String>) -> Self {
        Self {
            task_id: task_id.into(),
            current_node: None,
            attempt: 0,
            phase: NodePhase::Pending,
            total_retries: 0,
            finished: false,
        }
    }

    /// 开始执行某个节点（首次进入 attempt=1）。
    pub fn start_node(&mut self, node_id: &str) {
        self.current_node = Some(node_id.to_string());
        self.attempt = 1;
        self.phase = NodePhase::Running;
    }

    /// 记录一次偏差，进入恢复阶段；返回恢复后下一次尝试的 attempt 值。
    pub fn on_deviation(&mut self) -> u32 {
        self.attempt += 1;
        self.total_retries += 1;
        self.phase = NodePhase::Recovering;
        self.attempt
    }

    /// 恢复决策为 retry / fallback_locate：回到 Running 继续同节点。
    pub fn resume_after_recovery(&mut self) {
        if self.phase == NodePhase::Recovering {
            self.phase = NodePhase::Running;
        }
    }

    /// 恢复决策为 checkpoint_restore：当前节点回到 Pending（由 Executor 重定起点）。
    pub fn reset_to_pending(&mut self) {
        self.phase = NodePhase::Pending;
        self.current_node = None;
        self.attempt = 0;
    }

    /// 节点结束。
    pub fn finish_node(&mut self, ok: bool) {
        self.phase = if ok { NodePhase::Done } else { NodePhase::Failed };
    }

    /// 任务结束。
    pub fn finish_task(&mut self) {
        self.finished = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_transitions() {
        let mut sm = StateMachine::new("t1");
        sm.start_node("n1");
        assert_eq!(sm.phase, NodePhase::Running);
        assert_eq!(sm.attempt, 1);
        sm.finish_node(true);
        assert_eq!(sm.phase, NodePhase::Done);
        sm.finish_task();
        assert!(sm.finished);
    }

    #[test]
    fn deviation_increments_attempt_and_retry_counter() {
        let mut sm = StateMachine::new("t1");
        sm.start_node("n1");
        let next = sm.on_deviation();
        assert_eq!(next, 2);
        assert_eq!(sm.phase, NodePhase::Recovering);
        assert_eq!(sm.total_retries, 1);
        sm.resume_after_recovery();
        assert_eq!(sm.phase, NodePhase::Running);
    }

    #[test]
    fn checkpoint_restore_resets_node() {
        let mut sm = StateMachine::new("t1");
        sm.start_node("n2");
        sm.on_deviation();
        sm.reset_to_pending();
        assert_eq!(sm.phase, NodePhase::Pending);
        assert!(sm.current_node.is_none());
        assert_eq!(sm.attempt, 0);
    }
}
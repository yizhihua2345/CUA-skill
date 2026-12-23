//! IF-R01 `decide_recovery`：偏差标签 → 恢复决策（纯函数，不执行动作）。
//!
//! 依据《2-2》§7 恢复决策表：
//!
//! | 偏差标签           | 第一处置                             | 耗尽 / 失败后        | 上限        |
//! |--------------------|--------------------------------------|----------------------|-------------|
//! | modal_dialog_open  | close_dialog_then_retry              | checkpoint_restore   | retry 3     |
//! | element_missing    | fallback_locate（vision）            | checkpoint_restore   | 替代定位失败 |
//! | window_focus_lost  | reactivate_window_then_retry         | checkpoint_restore   | retry 2     |
//! | input_disabled     | wait_recover ≤10s                    | retry → timeout      | timeout     |
//! | task_window_closed | relaunch_app                         | abort_and_evidence   | launch 失败 |
//!
//! action 取值固定为 `retry | fallback_locate | checkpoint_restore | abort`；
//! 具体处置提示放在 `policy.hint`，`reason` 为人类可读理由。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryAction {
    Retry,
    FallbackLocate,
    CheckpointRestore,
    Abort,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryDecision {
    pub action: RecoveryAction,
    pub policy: Value,
    pub reason: String,
}

/// 五个已知偏差标签（2-1 §6）。
pub const DEVIATION_TAGS: [&str; 5] = [
    "modal_dialog_open",
    "element_missing",
    "window_focus_lost",
    "input_disabled",
    "task_window_closed",
];

/// 恢复决策入口。
///
/// `tag`：偏差标签（未知标签 → 直接 abort）；
/// `attempt`：当前节点第几次尝试（从 1 起）。
pub fn decide_recovery(tag: &str, attempt: u32) -> RecoveryDecision {
    let attempt = attempt.max(1);
    match tag {
        "modal_dialog_open" => {
            if attempt <= 3 {
                retry("close_dialog_then_retry", 3, 1.0, "检测到模态对话框遮挡，先关闭对话框再重试")
            } else {
                checkpoint_restore("模态对话框重试 3 次仍失败，回退到最近检查点")
            }
        }
        "element_missing" => {
            if attempt == 1 {
                RecoveryDecision {
                    action: RecoveryAction::FallbackLocate,
                    policy: json!({ "hint": "fallback_locate", "fallback": ["vision", "coordinate"], "max_retries": 1 }),
                    reason: "UIA 定位失败，降级为视觉定位（必要时坐标兜底）".to_string(),
                }
            } else {
                checkpoint_restore("替代定位失败，回退到最近检查点")
            }
        }
        "window_focus_lost" => {
            if attempt <= 2 {
                retry("reactivate_window_then_retry", 2, 1.0, "窗口失焦，重新激活目标窗口后重试")
            } else {
                checkpoint_restore("窗口失焦重试 2 次仍失败，回退到最近检查点")
            }
        }
        "input_disabled" => {
            if attempt <= 2 {
                RecoveryDecision {
                    action: RecoveryAction::Retry,
                    policy: json!({ "hint": "wait_recover", "wait_s": 10, "max_retries": 2 }),
                    reason: "输入控件暂不可用，等待恢复后重试（≤10s）".to_string(),
                }
            } else {
                checkpoint_restore("等待输入控件恢复超时，回退到最近检查点")
            }
        }
        "task_window_closed" => {
            if attempt == 1 {
                retry("relaunch_app", 1, 2.0, "任务窗口被关闭，重新启动应用后重试")
            } else {
                RecoveryDecision {
                    action: RecoveryAction::Abort,
                    policy: json!({ "hint": "abort_and_evidence", "collect_evidence": true }),
                    reason: "重启应用失败，中止任务并留存失败证据".to_string(),
                }
            }
        }
        _ => RecoveryDecision {
            action: RecoveryAction::Abort,
            policy: json!({ "hint": "abort_and_evidence", "collect_evidence": true }),
            reason: format!("未知偏差标签 `{tag}`，保守中止并收集证据"),
        },
    }
}

fn retry(hint: &str, max_retries: u32, backoff_s: f64, reason: &str) -> RecoveryDecision {
    RecoveryDecision {
        action: RecoveryAction::Retry,
        policy: json!({
            "hint": hint,
            "max_retries": max_retries,
            "backoff_s": backoff_s
        }),
        reason: reason.to_string(),
    }
}

fn checkpoint_restore(reason: &str) -> RecoveryDecision {
    RecoveryDecision {
        action: RecoveryAction::CheckpointRestore,
        policy: json!({ "hint": "restore_latest_checkpoint", "action": "checkpoint_restore" }),
        reason: reason.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_dialog_retries_then_restores() {
        let d1 = decide_recovery("modal_dialog_open", 1);
        assert_eq!(d1.action, RecoveryAction::Retry);
        assert_eq!(d1.policy["hint"], "close_dialog_then_retry");

        let d4 = decide_recovery("modal_dialog_open", 4);
        assert_eq!(d4.action, RecoveryAction::CheckpointRestore);
    }

    #[test]
    fn element_missing_falls_back_to_locate_then_restore() {
        let d1 = decide_recovery("element_missing", 1);
        assert_eq!(d1.action, RecoveryAction::FallbackLocate);
        let d2 = decide_recovery("element_missing", 2);
        assert_eq!(d2.action, RecoveryAction::CheckpointRestore);
    }

    #[test]
    fn task_window_closed_relaunches_once_then_aborts() {
        assert_eq!(decide_recovery("task_window_closed", 1).action, RecoveryAction::Retry);
        assert_eq!(decide_recovery("task_window_closed", 2).action, RecoveryAction::Abort);
    }

    #[test]
    fn unknown_tag_aborts() {
        assert_eq!(decide_recovery("something_new", 1).action, RecoveryAction::Abort);
    }

    #[test]
    fn decision_is_deterministic() {
        let a = serde_json::to_value(decide_recovery("window_focus_lost", 1)).unwrap();
        let b = serde_json::to_value(decide_recovery("window_focus_lost", 1)).unwrap();
        assert_eq!(a, b);
    }
}
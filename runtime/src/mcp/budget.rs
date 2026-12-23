//! 会话预算（《2-1》§13 / 《2-2》§8.2）：
//! - 视觉调用默认 ≤ 15 次/会话（`VISION_BUDGET_EXHAUSTED`）；
//! - 单任务步数 ≤ 20 步（`BUDGET_EXHAUSTED`）；
//! - 单任务视觉调用默认 ≤ 4 次（`RuntimeConfig::vision_budget_per_task`）。
//!
//! 预算耗尽时返回错误并提示用户（不静默继续）。

use serde::{Deserialize, Serialize};

pub const DEFAULT_VISION_BUDGET: u32 = 15;
pub const DEFAULT_STEP_BUDGET: u32 = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionBudget {
    pub vision_limit: u32,
    pub step_limit: u32,
    pub vision_used: u32,
    pub steps_used: u32,
}

impl SessionBudget {
    pub fn new() -> Self {
        Self {
            vision_limit: DEFAULT_VISION_BUDGET,
            step_limit: DEFAULT_STEP_BUDGET,
            vision_used: 0,
            steps_used: 0,
        }
    }

    pub fn with_limits(vision_limit: u32, step_limit: u32) -> Self {
        Self {
            vision_limit,
            step_limit,
            vision_used: 0,
            steps_used: 0,
        }
    }

    /// 消耗一次视觉调用；超限返回 false。
    pub fn consume_vision(&mut self) -> bool {
        if self.vision_used >= self.vision_limit {
            return false;
        }
        self.vision_used += 1;
        true
    }

    /// 消耗一步任务步数；超限返回 false。
    pub fn consume_step(&mut self) -> bool {
        if self.steps_used >= self.step_limit {
            return false;
        }
        self.steps_used += 1;
        true
    }

    pub fn vision_remaining(&self) -> u32 {
        self.vision_limit.saturating_sub(self.vision_used)
    }

    pub fn steps_remaining(&self) -> u32 {
        self.step_limit.saturating_sub(self.steps_used)
    }
}

impl Default for SessionBudget {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vision_consumption_stops_at_limit() {
        let mut b = SessionBudget::with_limits(2, 20);
        assert!(b.consume_vision());
        assert!(b.consume_vision());
        assert!(!b.consume_vision());
        assert_eq!(b.vision_remaining(), 0);
    }

    #[test]
    fn default_limits_match_spec() {
        let b = SessionBudget::new();
        assert_eq!(b.vision_limit, 15);
        assert_eq!(b.step_limit, 20);
    }
}
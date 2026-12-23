//! 任务编排运行时（`runtime/`）：任务解析、规划、状态机与执行。
//!
//! - [`task`]          —— IF-O01 `parse_task`（自然语言 → 任务结构化）
//! - [`planner`]       —— IF-O02 `plan`（任务 → 技能图绑定）
//! - [`events`]        —— 事件流类型（node_started / locate / deviation / …）
//! - [`state_machine`] —— 状态机：当前节点、尝试次数、恢复分支
//! - [`recovery`]      —— IF-R01 `decide_recovery`（偏差标签 → 恢复决策，纯函数）
//! - [`executor`]      —— IF-O03 `execute`（按图执行 + 超时 + 事件流）

pub mod events;
pub mod executor;
pub mod planner;
pub mod recovery;
pub mod state_machine;
pub mod task;

pub use events::{ExecEvent, LocateMethod};
pub use executor::{DryRunDriver, Executor, NodeDriver, NodeOutcome};
pub use planner::{plan, TaskPlan};
pub use recovery::{decide_recovery, RecoveryAction, RecoveryDecision};
pub use state_machine::{NodePhase, StateMachine};
pub use task::{parse_task, ParseOutcome, Task};
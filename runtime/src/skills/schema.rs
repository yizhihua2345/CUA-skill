//! SkillNode 1.0 模式（《2-2 接口设计说明书》§3.1；JSON Schema 见 schemas/skill-node.schema.json）。
//!
//! 两种形态：
//! - `base`      —— 基础技能：`actions` 为动作序列（直接可执行）；
//! - `composite` —— 复合技能：`graph` 为技能图（nodes / edges / checkpoints），
//!                  节点引用基础技能或下层复合技能。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

fn default_schema_version() -> String {
    "1.0".to_string()
}

/// 技能节点根结构。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillNode {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub skill_id: String,
    pub name: String,
    pub version: String,
    pub kind: SkillKind,
    #[serde(default)]
    pub params: Vec<ParamSpec>,
    #[serde(default)]
    pub preconditions: Vec<Condition>,
    #[serde(default)]
    pub graph: Option<SkillGraph>,
    #[serde(default)]
    pub actions: Vec<Value>,
    #[serde(default)]
    pub postconditions: Vec<Condition>,
    #[serde(default)]
    pub recovery: Recovery,
    #[serde(default)]
    pub meta: SkillMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillKind {
    Base,
    Composite,
}

/// 参数声明：type ∈ path | int | enum | string | bool。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamSpec {
    pub name: String,
    #[serde(rename = "type")]
    pub param_type: ParamType,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamType {
    Path,
    Int,
    Enum,
    String,
    Bool,
}

/// 前置/后置条件：例如 `{"type": "folder_exists", "param": "target_dir"}`、
/// `{"type": "file_moved", "param": "source"}`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Condition {
    #[serde(rename = "type")]
    pub cond_type: String,
    #[serde(default)]
    pub param: Option<String>,
}

/// 复合技能图。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillGraph {
    #[serde(default)]
    pub nodes: Vec<GraphNode>,
    #[serde(default)]
    pub edges: Vec<GraphEdge>,
    /// 检查点声明，形如 `before:n1`（首节点前、关键写操作前各至少一个）。
    #[serde(default)]
    pub checkpoints: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    /// 被引用的技能（基础技能或下层复合技能）。
    pub skill: String,
    /// 节点参数：支持字面量或 `$param` 占位引用。
    #[serde(default)]
    pub params: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub label: Option<String>,
    /// 循环边（loop 节点逐项处理）。
    #[serde(rename = "loop", default)]
    pub is_loop: bool,
}

/// 恢复策略（节点级）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recovery {
    #[serde(default)]
    pub retry: RetryPolicy,
    /// 替代定位等回退手段（如 ["vision", "coordinate"]）。
    #[serde(default)]
    pub fallback: Vec<String>,
    /// 重试耗尽后是否允许回滚到最近检查点。
    #[serde(default)]
    pub checkpoint_restore: bool,
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            retry: RetryPolicy::default(),
            fallback: Vec::new(),
            checkpoint_restore: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryPolicy {
    #[serde(default = "default_retry_max")]
    pub max: u32,
    #[serde(default = "default_backoff_s")]
    pub backoff_s: f64,
}

fn default_retry_max() -> u32 {
    2
}
fn default_backoff_s() -> f64 {
    1.0
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max: default_retry_max(),
            backoff_s: default_backoff_s(),
        }
    }
}

/// 技能元信息。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillMeta {
    #[serde(default)]
    pub scenes: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}
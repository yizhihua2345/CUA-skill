//! 技能库（`skills/`）：模式与注册。
//!
//! - [`schema`]       —— SkillNode 1.0 结构定义（与 schemas/skill-node.schema.json 对齐）
//! - [`validator`]    —— IF-S01 `validate_skill`
//! - [`registry`]     —— IF-S02 `register_skill` / 技能查询（skill_versions 表）
//! - [`search`]       —— IF-S03 `search`（关键词 + 向量混合）
//! - [`instantiator`] —— IF-S04 `instantiate`（参数绑定 → 可执行计划）

pub mod instantiator;
pub mod registry;
pub mod schema;
pub mod search;
pub mod validator;

pub use registry::SkillRegistry;
pub use schema::{SkillKind, SkillNode};
pub use validator::{validate_skill, FieldError};
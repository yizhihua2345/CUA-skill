//! CUA-Skill 运行时（Rust 侧）。
//!
//! 模块划分对应《5_技术规范文档》§2.1 与《2-2 接口设计说明书》§2：
//! - [`skills`]     —— 技能模式校验、注册、检索、实例化（IF-S01 ~ IF-S04）
//! - [`runtime`]    —— 任务解析、规划、状态机、执行器、恢复决策（IF-O01 ~ O03, IF-R01）
//! - [`checkpoint`] —— 检查点保存/恢复/淘汰（IF-O04）
//! - [`mcp`]        —— MCP Server（stdio JSON-RPC，8 工具 / 4 资源，IF-M01 ~ M03）
//! - [`observe`]    —— 追踪与观测（IF-T01，双写 SQLite 与 OTel span）
//!
//! 所有 JSON 消息共享的 schema 版本号见 [`SCHEMA_VERSION`]。

pub mod checkpoint;
pub mod config;
pub mod error;
pub mod mcp;
pub mod observe;
pub mod runtime;
pub mod skills;

/// 所有 JSON 消息（事件、错误信封、IPC、MCP 扩展字段）共享的 schema_version。
pub const SCHEMA_VERSION: &str = "1.0";

/// MCP serverInfo.name（《2-2》§8：`cuaskill-desktop`）。
pub const SERVER_NAME: &str = "cuaskill-desktop";

/// MCP serverInfo.version（与 Cargo 包版本一致）。
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
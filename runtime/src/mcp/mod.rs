//! MCP 服务器（`mcp/`）：stdio JSON-RPC 2.0，8 工具 / 4 资源（《2-2》§8，IF-M01 ~ M03）。
//!
//! - [`protocol`]  —— JSON-RPC 2.0 消息类型与错误码
//! - [`tools`]     —— 8 个 MCP 工具定义与 inputSchema
//! - [`resources`] —— 4 个 MCP 资源 URI
//! - [`budget`]    —— 会话预算（视觉 ≤15 次/会话；步数 ≤20 步/任务）
//! - [`server`]    —— 请求分发与 stdio 循环

pub mod budget;
pub mod protocol;
pub mod resources;
pub mod server;
pub mod tools;

pub use budget::SessionBudget;
pub use server::McpServer;
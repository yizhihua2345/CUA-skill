//! MCP Server：请求分发 + stdio 循环（IF-M01 ~ M03）。
//!
//! 协议：MCP over stdio，逐行 JSON（每行一条 JSON-RPC 2.0 消息，UTF-8 无 BOM）。
//! 处理的方法：`initialize`、`notifications/initialized`、`ping`、`tools/list`、
//! `tools/call`、`resources/list`、`resources/read`；其余方法返回 METHOD_NOT_FOUND。
//!
//! 骨架说明：
//! - `initialize` / `tools/list` / `resources/list` 已按契约完整返回；
//! - `tools/call` / `resources/read` 已接入路由骨架，具体执行（点击、UIA 树、技能运行）
//!   待 S1 里程碑接入 runtime / perception；当前返回 `isError: true` 的占位文本，避免假成功。

use std::io::{BufRead, Write};

use serde_json::{json, Value};

use crate::error::ErrorCode;
use crate::mcp::budget::SessionBudget;
use crate::mcp::protocol::{rpc_err, JsonRpcRequest, JsonRpcResponse};
use crate::mcp::resources::resource_defs;
use crate::mcp::tools::tool_defs;
use crate::SCHEMA_VERSION;
use crate::SERVER_NAME;
use crate::SERVER_VERSION;

pub struct McpServer {
    pub budget: SessionBudget,
    pub initialized: bool,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            budget: SessionBudget::new(),
            initialized: false,
        }
    }

    /// 处理单条 JSON-RPC 请求。通知类消息（无 id）返回 None。
    pub fn handle_request(&mut self, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        let id = req.id.clone();

        match req.method.as_str() {
            // 通知：不返回响应
            "notifications/initialized" | "notifications/cancelled" => None,

            "initialize" => {
                self.initialized = true;
                respond(
                    id,
                    json!({
                        "protocolVersion": "2025-06-18",
                        "capabilities": { "tools": {}, "resources": {} },
                        "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
                        "cuaskill": { "schema_version": SCHEMA_VERSION }
                    }),
                )
            }

            "ping" => respond(id, json!({})),

            "tools/list" => {
                let tools: Vec<Value> = tool_defs()
                    .iter()
                    .filter_map(|t| serde_json::to_value(t).ok())
                    .collect();
                respond(id, json!({ "tools": tools }))
            }

            "tools/call" => {
                let id = id.unwrap_or(Value::Null);
                Some(self.handle_tool_call(id, &req.params))
            }

            "resources/list" => {
                let resources: Vec<Value> = resource_defs()
                    .iter()
                    .filter_map(|r| serde_json::to_value(r).ok())
                    .collect();
                respond(id, json!({ "resources": resources }))
            }

            "resources/read" => {
                let id = id.unwrap_or(Value::Null);
                Some(self.handle_resource_read(id, &req.params))
            }

            other => match id {
                Some(id) => Some(JsonRpcResponse::err(
                    id,
                    rpc_err::METHOD_NOT_FOUND,
                    format!("未知方法: {other}"),
                )),
                None => None,
            },
        }
    }

    fn handle_tool_call(&mut self, id: Value, params: &Value) -> JsonRpcResponse {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        let known = tool_defs().iter().any(|t| t.name == name);
        if !known {
            // 按《2-2》§8：工具不存在 → TOOL_NOT_FOUND（封装为 JSON-RPC error）
            return JsonRpcResponse::err(
                id,
                rpc_err::INVALID_PARAMS,
                format!("{}: {name}", ErrorCode::ToolNotFound.as_str()),
            );
        }

        // TODO(S1)：按工具名路由到具体实现：
        //   click / type_text / launch_app / read_tree / capture_screen
        //     → Rust↔Python 感知桥（perception.service 的 capture / get_tree / locate / ...）
        //   organize_folder → planner + executor（file.archive_by_date）
        //   skill_list      → skills::registry::list_skills
        //   skill_run       → skills::instantiator + runtime::executor
        JsonRpcResponse::ok(
            id,
            json!({
                "content": [{
                    "type": "text",
                    "text": format!("SKELETON: 工具 `{name}` 已注册但尚未接线（args={args}）")
                }],
                "isError": true,
                "cuaskill": { "schema_version": SCHEMA_VERSION }
            }),
        )
    }

    fn handle_resource_read(&self, id: Value, params: &Value) -> JsonRpcResponse {
        let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
        let known = resource_defs().iter().any(|r| r.uri == uri);
        if !known {
            return JsonRpcResponse::err(
                id,
                rpc_err::INVALID_PARAMS,
                format!("未知资源 URI: {uri}"),
            );
        }

        // TODO(S1)：从 SQLite（skill_versions / taskset_versions / eval_runs / failure_samples）
        // 读取真实数据后序列化为 text。
        let placeholder = json!({
            "schema_version": SCHEMA_VERSION,
            "uri": uri,
            "note": "骨架占位：待接入 SQLite 数据源"
        });
        JsonRpcResponse::ok(
            id,
            json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": placeholder.to_string()
                }]
            }),
        )
    }

    /// stdio 主循环：逐行读入 JSON-RPC 消息，逐行写出响应。
    pub fn serve_stdio(&mut self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let mut out = stdout.lock();

        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }

            let req: JsonRpcRequest = match serde_json::from_str(&line) {
                Ok(r) => r,
                Err(e) => {
                    let resp = JsonRpcResponse::err(
                        Value::Null,
                        rpc_err::PARSE_ERROR,
                        format!("JSON 解析失败: {e}"),
                    );
                    writeln!(out, "{}", serde_json::to_string(&resp).unwrap_or_default())?;
                    out.flush()?;
                    continue;
                }
            };

            if let Some(resp) = self.handle_request(req) {
                writeln!(out, "{}", serde_json::to_string(&resp).unwrap_or_default())?;
                out.flush()?;
            }
        }
        Ok(())
    }
}

fn respond(id: Option<Value>, result: Value) -> Option<JsonRpcResponse> {
    id.map(|i| JsonRpcResponse::ok(i, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(method: &str, params: Value) -> JsonRpcRequest {
        serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        }))
        .unwrap()
    }

    #[test]
    fn initialize_reports_server_info() {
        let mut s = McpServer::new();
        let resp = s.handle_request(request("initialize", json!({}))).unwrap();
        let v = serde_json::to_value(resp).unwrap();
        assert_eq!(v["result"]["serverInfo"]["name"], "cuaskill-desktop");
        assert!(s.initialized);
    }

    #[test]
    fn tools_list_returns_eight() {
        let mut s = McpServer::new();
        let resp = s.handle_request(request("tools/list", json!({}))).unwrap();
        let v = serde_json::to_value(resp).unwrap();
        assert_eq!(v["result"]["tools"].as_array().unwrap().len(), 8);
    }

    #[test]
    fn unknown_tool_reports_tool_not_found() {
        let mut s = McpServer::new();
        let resp = s
            .handle_request(request("tools/call", json!({"name": "nope", "arguments": {}})))
            .unwrap();
        let v = serde_json::to_value(resp).unwrap();
        assert!(v["error"]["message"].as_str().unwrap().contains("TOOL_NOT_FOUND"));
    }

    #[test]
    fn initialized_notification_has_no_response() {
        let mut s = McpServer::new();
        let req: JsonRpcRequest = serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .unwrap();
        assert!(s.handle_request(req).is_none());
    }
}
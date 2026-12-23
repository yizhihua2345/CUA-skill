//! cuaskill CLI 入口（骨架）。
//!
//! 用法：
//!   cuaskill mcp serve              # 启动 MCP stdio 服务器（供 DSH/Host 接入）
//!   cuaskill skill validate <file>  # 校验一个技能 JSON（维度：SkillNode 1.0）
//!   cuaskill skill list             # 列出已注册技能（读取 data/cuaskill.db）
//!   cuaskill --version
//!
//! 退出码（与《3_项目计划》FR-D01 约定一致）：
//!   0 成功；2 环境缺项 / 无法打开数据源；3 数据校验失败。

use std::path::Path;

use cuaskill_runtime::config::RuntimeConfig;
use cuaskill_runtime::mcp::McpServer;
use cuaskill_runtime::skills::registry::SkillRegistry;
use cuaskill_runtime::skills::validate_skill;
use cuaskill_runtime::SERVER_VERSION;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd: Vec<&str> = args.iter().map(String::as_str).collect();

    match cmd.as_slice() {
        ["mcp", "serve"] => {
            let mut server = McpServer::new();
            if let Err(e) = server.serve_stdio() {
                eprintln!("mcp serve 失败: {e}");
                std::process::exit(1);
            }
        }
        ["skill", "validate", path] => match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(v) => match validate_skill(&v) {
                    Ok(node) => {
                        println!(
                            "{}",
                            serde_json::json!({
                                "ok": true,
                                "skill_id": node.skill_id,
                                "version": node.version
                            })
                        );
                    }
                    Err(errors) => {
                        println!(
                            "{}",
                            serde_json::json!({ "ok": false, "errors": errors })
                        );
                        std::process::exit(3);
                    }
                },
                Err(e) => {
                    eprintln!("JSON 解析失败: {e}");
                    std::process::exit(3);
                }
            },
            Err(e) => {
                eprintln!("读取文件失败: {e}");
                std::process::exit(2);
            }
        },
        ["skill", "list"] => {
            let cfg = RuntimeConfig::from_env();
            match SkillRegistry::open(Path::new(&cfg.db_path)) {
                Ok(reg) => {
                    if let Err(e) = reg.init_schema() {
                        eprintln!("{}", serde_json::to_string(&e.to_envelope()).unwrap_or_default());
                        std::process::exit(2);
                    }
                    match reg.list_skills(None, None) {
                        Ok(list) => println!("{}", serde_json::to_string(&list).unwrap_or_default()),
                        Err(e) => {
                            eprintln!("{}", serde_json::to_string(&e.to_envelope()).unwrap_or_default());
                            std::process::exit(2);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("{}", serde_json::to_string(&e.to_envelope()).unwrap_or_default());
                    std::process::exit(2);
                }
            }
        }
        ["--version"] | ["-V"] => println!("cuaskill {SERVER_VERSION}"),
        _ => {
            eprintln!("用法:");
            eprintln!("  cuaskill mcp serve");
            eprintln!("  cuaskill skill validate <file>");
            eprintln!("  cuaskill skill list");
            eprintln!("  cuaskill --version");
        }
    }
}
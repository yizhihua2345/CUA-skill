//! IF-O01 `parse_task`：自然语言任务 → 结构化任务（《2-2》§4.1）。
//!
//! 入参：`{"text": "把下载目录里九月的文件按日期归档到 2026-09"}` 或任务 JSON；
//! 出参：`{"task": {"task_id": "...", "scene": "file_management", "intent": "archive_by_date",
//!        "params": {...}}, "clarify": null}`；
//! 无法解析时返回澄清请求（`clarify` 非空、`task` 为空）。
//!
//! 骨架实现：
//! - 输入为 JSON 时按其字段原样透传（校验 scene / intent 存在）；
//! - 输入为中文自然语言时按关键词规则做意图识别（覆盖 4 个内置意图），
//!   路径/日期等槽位由后续 Planner 阶段（或澄清问答）补齐。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::AppResult;
use crate::observe::now_iso8601;

/// 结构化任务。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub task_id: String,
    pub scene: String,
    pub intent: String,
    #[serde(default)]
    pub params: Map<String, Value>,
    #[serde(default)]
    pub raw_input: String,
}

/// IF-O01 回执：二选一（task 或 clarify）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ParseOutcome {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<Task>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clarify: Option<String>,
}

/// 内置意图关键词表（骨架版；后续由技能检索 + 小模型意图分类替换）。
const INTENT_KEYWORDS: &[(&str, &str, &[&str])] = &[
    ("file_management", "archive_by_date", &["归档", "按日期", "整理下载", "分类整理"]),
    ("office_doc", "batch_entry", &["录入", "批量填", "填表", "登记"]),
    ("office_doc", "report_summary", &["汇总", "周报", "报表", "统计并生成"]),
    ("file_management", "list_directory", &["列出", "查看目录", "文件列表"]),
];

pub fn parse_task(input: &str) -> AppResult<ParseOutcome> {
    let text = input.trim();
    if text.is_empty() {
        return Ok(ParseOutcome {
            task: None,
            clarify: Some("任务描述为空，请补充要完成的操作。".to_string()),
        });
    }

    // 1) JSON 任务请求透传
    if text.starts_with('{') {
        let v: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                return Ok(ParseOutcome {
                    task: None,
                    clarify: Some(format!("任务 JSON 解析失败：{e}")),
                })
            }
        };
        return Ok(parse_task_json(&v));
    }

    // 2) 自然语言关键词匹配
    for (scene, intent, keywords) in INTENT_KEYWORDS {
        if keywords.iter().any(|kw| text.contains(kw)) {
            return Ok(ParseOutcome {
                task: Some(Task {
                    task_id: new_task_id(),
                    scene: (*scene).to_string(),
                    intent: (*intent).to_string(),
                    params: Map::new(),
                    raw_input: text.to_string(),
                }),
                clarify: None,
            });
        }
    }

    Ok(ParseOutcome {
        task: None,
        clarify: Some(format!("无法从描述中识别任务意图：{text}。请说明场景（file_management / office_doc）与目标。")),
    })
}

fn parse_task_json(v: &Value) -> ParseOutcome {
    let scene = v.get("scene").and_then(Value::as_str).unwrap_or("").to_string();
    let intent = v.get("intent").and_then(Value::as_str).unwrap_or("").to_string();
    if scene.is_empty() || intent.is_empty() {
        return ParseOutcome {
            task: None,
            clarify: Some("任务 JSON 缺少 scene 或 intent 字段。".to_string()),
        };
    }
    let task_id = v
        .get("task_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(new_task_id);
    let params = v
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    ParseOutcome {
        task: Some(Task {
            task_id,
            scene,
            intent,
            params,
            raw_input: v.to_string(),
        }),
        clarify: None,
    }
}

/// 生成任务 id（本地唯一：ts 毫秒 + 进程 pid）。
pub fn new_task_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("task-{millis}-{}", std::process::id())
}

/// 提示：时间戳工具统一走 observe::now_iso8601（此处 re-export 方便调用）。
pub fn timestamp_now() -> String {
    now_iso8601()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chinese_archive_intent() {
        let out = parse_task("把下载目录里九月的文件按日期归档").unwrap();
        let t = out.task.unwrap();
        assert_eq!(t.scene, "file_management");
        assert_eq!(t.intent, "archive_by_date");
    }

    #[test]
    fn unknown_text_returns_clarify() {
        let out = parse_task("帮我做点事情").unwrap();
        assert!(out.task.is_none());
        assert!(out.clarify.is_some());
    }

    #[test]
    fn json_task_passthrough() {
        let out = parse_task(r#"{"scene":"file_management","intent":"archive_by_date","params":{"source_dir":"sandbox/downloads"}}"#).unwrap();
        let t = out.task.unwrap();
        assert_eq!(t.params["source_dir"], "sandbox/downloads");
    }
}
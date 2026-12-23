//! 事件流类型（《2-2》§8 事件、§4 执行过程事件；schema 见 schemas/event.schema.json）。
//!
//! 七类事件：`node_started` / `locate` / `deviation` / `recovery` /
//! `checkpoint_saved` / `node_finished` / `task_finished`。
//! 每个事件带 `schema_version`、`task_id` 与 ISO 8601 时间戳。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::SCHEMA_VERSION;

/// 定位方式：UIA 语义优先 → 视觉兜底 → 坐标兜底。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocateMethod {
    Uia,
    Vision,
    Coordinate,
}

/// 执行事件（`event` 字段为内部标签，序列化为 `{"event": "node_started", ...}`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ExecEvent {
    /// 节点开始执行（重试时 attempt 递增）。
    NodeStarted {
        #[serde(default = "default_schema_version")]
        schema_version: String,
        task_id: String,
        node_id: String,
        attempt: u32,
        ts: String,
    },
    /// 元素定位结果（记录方法与置信度，用于 locate 命中率/误点率）。
    Locate {
        #[serde(default = "default_schema_version")]
        schema_version: String,
        task_id: String,
        node_id: String,
        method: LocateMethod,
        confidence: f64,
        elapsed_ms: u64,
        ts: String,
    },
    /// 过程偏离（偏差标签见 2-1 §6：modal_dialog_open / element_missing / …）。
    Deviation {
        #[serde(default = "default_schema_version")]
        schema_version: String,
        task_id: String,
        node_id: String,
        tag: String,
        #[serde(default)]
        evidence: Option<String>,
        ts: String,
    },
    /// 恢复决策已作出。
    Recovery {
        #[serde(default = "default_schema_version")]
        schema_version: String,
        task_id: String,
        node_id: String,
        action: String,
        attempt: u32,
        reason: String,
        ts: String,
    },
    /// 检查点已保存。
    CheckpointSaved {
        #[serde(default = "default_schema_version")]
        schema_version: String,
        task_id: String,
        node_id: String,
        checkpoint_id: String,
        size_mb: f64,
        ts: String,
    },
    /// 节点结束（ok=false 时带失败原因分类）。
    NodeFinished {
        #[serde(default = "default_schema_version")]
        schema_version: String,
        task_id: String,
        node_id: String,
        ok: bool,
        elapsed_ms: u64,
        #[serde(default)]
        fail_reason: Option<String>,
        ts: String,
    },
    /// 任务结束（ok=false 时附失败证据包位置）。
    TaskFinished {
        #[serde(default = "default_schema_version")]
        schema_version: String,
        task_id: String,
        ok: bool,
        total_ms: u64,
        #[serde(default)]
        fail_reason: Option<String>,
        #[serde(default)]
        evidence: Option<Value>,
        ts: String,
    },
}

fn default_schema_version() -> String {
    SCHEMA_VERSION.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_started_serializes_with_event_tag_and_schema_version() {
        let ev = ExecEvent::NodeStarted {
            schema_version: SCHEMA_VERSION.to_string(),
            task_id: "t1".into(),
            node_id: "n1".into(),
            attempt: 1,
            ts: "2026-12-23T10:00:00+08:00".into(),
        };
        let v = serde_json::to_value(&ev).unwrap();
        assert_eq!(v["event"], "node_started");
        assert_eq!(v["schema_version"], "1.0");
        assert_eq!(v["node_id"], "n1");
    }

    #[test]
    fn locate_method_lowercase() {
        let ev = ExecEvent::Locate {
            schema_version: SCHEMA_VERSION.to_string(),
            task_id: "t1".into(),
            node_id: "n2".into(),
            method: LocateMethod::Uia,
            confidence: 0.95,
            elapsed_ms: 42,
            ts: "2026-12-23T10:00:01+08:00".into(),
        };
        let v = serde_json::to_value(&ev).unwrap();
        assert_eq!(v["event"], "locate");
        assert_eq!(v["method"], "uia");
    }
}
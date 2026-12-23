//! 观测组件（IF-T01）：Span 命名规范、标准属性键与本地追踪记录器。
//!
//! 依据《2-2 接口设计说明书》§9：
//! - Span 命名：`task.parse` / `task.plan` / `node.execute` / `locate.uia` /
//!   `locate.vision` / `locate.coordinate` / `recovery.decide` /
//!   `checkpoint.save` / `checkpoint.restore` / `eval.run`；
//! - 标准属性：`task_id`、`node_id`、`skill_id`、`method`、`confidence`、
//!   `elapsed_ms`、`attempt`、`error.code`；
//! - 双写：SQLite（node_events / locate_events）+ OTel span（export 属性 `cuaskill.trace_id`）；
//! - 本地 JSON 导出为主、OTLP 可选（FR-T03）。
//!
//! 骨架实现：进程内 `TraceRecorder`（JSON Lines 落盘）；`tracing-opentelemetry`
//! 接入点预留在 [`init_otel`]，待 Cargo feature `otel` 打开后填充。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Span 名称常量（《2-2》§9 命名表，逐字一致）。
pub mod span {
    pub const TASK_PARSE: &str = "task.parse";
    pub const TASK_PLAN: &str = "task.plan";
    pub const NODE_EXECUTE: &str = "node.execute";
    pub const LOCATE_UIA: &str = "locate.uia";
    pub const LOCATE_VISION: &str = "locate.vision";
    pub const LOCATE_COORDINATE: &str = "locate.coordinate";
    pub const RECOVERY_DECIDE: &str = "recovery.decide";
    pub const CHECKPOINT_SAVE: &str = "checkpoint.save";
    pub const CHECKPOINT_RESTORE: &str = "checkpoint.restore";
    pub const EVAL_RUN: &str = "eval.run";
}

/// Span 标准属性键（逐字一致）。
pub mod attr {
    pub const TASK_ID: &str = "task_id";
    pub const NODE_ID: &str = "node_id";
    pub const SKILL_ID: &str = "skill_id";
    pub const METHOD: &str = "method";
    pub const CONFIDENCE: &str = "confidence";
    pub const ELAPSED_MS: &str = "elapsed_ms";
    pub const ATTEMPT: &str = "attempt";
    pub const ERROR_CODE: &str = "error.code";
}

/// 一条追踪记录（JSON Line），写入 `traces/<trace_id>.jsonl`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpanRecord {
    pub trace_id: String,
    pub span: String,
    pub ts: String,
    pub elapsed_ms: Option<u64>,
    #[serde(default)]
    pub attributes: serde_json::Map<String, serde_json::Value>,
}

/// 进程内追踪记录器：内存缓冲 + 可选 JSON Lines 落盘。
pub struct TraceRecorder {
    path: Option<PathBuf>,
    buffer: Mutex<Vec<SpanRecord>>,
}

impl TraceRecorder {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            buffer: Mutex::new(Vec::new()),
        }
    }

    /// 记录一条 span（内存 + 追加写文件）。
    pub fn record(&self, rec: SpanRecord) {
        if let Some(path) = &self.path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                if let Ok(line) = serde_json::to_string(&rec) {
                    let _ = writeln!(f, "{line}");
                }
            }
        }
        if let Ok(mut buf) = self.buffer.lock() {
            buf.push(rec);
        }
    }

    /// 已缓存记录的快照。
    pub fn snapshot(&self) -> Vec<SpanRecord> {
        self.buffer.lock().map(|b| b.clone()).unwrap_or_default()
    }
}

/// OTel 初始化占位（feature `otel` 打开后接 tracing-opentelemetry）。
///
/// 约定：服务名 `cuaskill`；exporter OTLP endpoint 从环境变量
/// `OTEL_EXPORTER_OTLP_ENDPOINT` 读取；本地 JSON 导出始终开启（FR-T03）。
pub fn init_otel(_service_name: &str) {
    // TODO(M4): tracing_subscriber::registry().with(tracing_opentelemetry::layer())
    //           + opentelemetry_otlp exporter（可选）。
}

/// 当前时间：ISO 8601，Asia/Shanghai（+08:00），精确到秒。
///
/// 不引入 chrono/time（白名单外依赖），按民用历算法自算 UTC+8。
pub fn now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    iso8601_from_unix_secs(secs)
}

/// 将 Unix 秒转换为 `YYYY-MM-DDTHH:MM:SS+08:00`。
pub fn iso8601_from_unix_secs(secs: i64) -> String {
    let local = secs + 8 * 3600;
    let days = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}+08:00")
}

/// Howard Hinnant `civil_from_days`：自 1970-01-01 起的天数 → (年, 月, 日)。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_formats_as_shanghai_time() {
        // 1970-01-01T00:00:00Z == 1970-01-01T08:00:00+08:00
        assert_eq!(iso8601_from_unix_secs(0), "1970-01-01T08:00:00+08:00");
    }

    #[test]
    fn known_timestamp() {
        // 2026-12-23T00:00:00Z == 2026-12-23T08:00:00+08:00
        assert_eq!(iso8601_from_unix_secs(1_797_984_000), "2026-12-23T08:00:00+08:00");
    }
}
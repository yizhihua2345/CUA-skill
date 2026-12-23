//! IF-O04 `save_checkpoint` / `restore`：检查点管理（《2-1》FR-O04、《2-2》§4.4）。
//!
//! - 载荷：UI 状态（窗口/焦点元素）+ 隔离测试目录内文件快照（路径与时间戳）；
//! - 大载荷落文件：`checkpoints/<execution_id>/<checkpoint_id>.json`，库表只存元数据；
//! - 预算：检查点总量 ≤ 50MB（可配），超出返回 BUDGET_EXHAUSTED；
//! - 恢复：按 checkpoint_id 定位载荷并校验可解析；损坏/缺失返回 CHECKPOINT_CONFLICT。
//!
//! TODO(S1)：超预算时按时间顺序淘汰最旧检查点（此处先保守拒绝）；
//!           与 SQLite `checkpoints` 表联动（记录 payload_path / size_mb / restored_at）。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::observe::now_iso8601;

/// 检查点载荷。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CheckpointPayload {
    #[serde(default)]
    pub ui_state: Option<Value>,
    #[serde(default)]
    pub file_snapshot: Option<Value>,
}

/// 检查点元数据（对应 checkpoints 表一行）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointRecord {
    pub checkpoint_id: String,
    pub execution_id: String,
    pub node_id: String,
    pub payload_path: String,
    pub size_mb: f64,
    pub created_at: String,
}

/// 恢复回执。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreReport {
    pub ok: bool,
    pub checkpoint_id: String,
    pub restored_at: String,
}

pub struct CheckpointManager {
    root: PathBuf,
    budget_mb: f64,
}

impl CheckpointManager {
    pub fn new(root: impl Into<PathBuf>, budget_mb: f64) -> Self {
        Self {
            root: root.into(),
            budget_mb,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn budget_mb(&self) -> f64 {
        self.budget_mb
    }

    /// 保存检查点（JSON 载荷落盘 + 预算校验）。
    pub fn save_checkpoint(
        &self,
        execution_id: &str,
        node_id: &str,
        payload: &CheckpointPayload,
    ) -> AppResult<CheckpointRecord> {
        let dir = self.root.join(execution_id);
        fs::create_dir_all(&dir).map_err(|e| AppError::internal("create checkpoint dir", e))?;

        let bytes = serde_json::to_vec(payload)
            .map_err(|e| AppError::internal("serialize checkpoint payload", e))?;
        let size_mb = bytes.len() as f64 / (1024.0 * 1024.0);

        if self.total_size_mb() + size_mb > self.budget_mb {
            return Err(AppError::new(
                ErrorCode::BudgetExhausted,
                format!(
                    "检查点总量将超过预算 {:.1} MB（当前 {:.3} MB）",
                    self.budget_mb,
                    self.total_size_mb()
                ),
            ));
        }

        let created_at = now_iso8601();
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let checkpoint_id = format!("{execution_id}__{node_id}__{millis}");
        let path = dir.join(format!("{checkpoint_id}.json"));
        fs::write(&path, &bytes).map_err(|e| AppError::internal("write checkpoint file", e))?;

        Ok(CheckpointRecord {
            checkpoint_id,
            execution_id: execution_id.to_string(),
            node_id: node_id.to_string(),
            payload_path: path.to_string_lossy().to_string(),
            size_mb,
            created_at,
        })
    }

    /// 恢复检查点：按 checkpoint_id 扫描定位载荷文件并校验可解析。
    pub fn restore(&self, checkpoint_id: &str) -> AppResult<RestoreReport> {
        let path = self.find_payload(checkpoint_id).ok_or_else(|| {
            AppError::new(
                ErrorCode::CheckpointConflict,
                format!("检查点不存在: {checkpoint_id}"),
            )
        })?;
        let bytes = fs::read(&path).map_err(|e| AppError::internal("read checkpoint file", e))?;
        let _: CheckpointPayload = serde_json::from_slice(&bytes).map_err(|e| {
            AppError::new(
                ErrorCode::CheckpointConflict,
                format!("检查点载荷损坏: {e}"),
            )
        })?;
        Ok(RestoreReport {
            ok: true,
            checkpoint_id: checkpoint_id.to_string(),
            restored_at: now_iso8601(),
        })
    }

    /// 当前根目录下检查点总大小（MB）。
    pub fn total_size_mb(&self) -> f64 {
        let mut total = 0u64;
        collect_size(&self.root, &mut total);
        total as f64 / (1024.0 * 1024.0)
    }

    fn find_payload(&self, checkpoint_id: &str) -> Option<PathBuf> {
        let file_name = format!("{checkpoint_id}.json");
        let mut found = None;
        find_file(&self.root, &file_name, &mut found);
        found
    }
}

fn collect_size(dir: &Path, total: &mut u64) {
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_size(&p, total);
            } else if let Ok(md) = e.metadata() {
                *total += md.len();
            }
        }
    }
}

fn find_file(dir: &Path, name: &str, out: &mut Option<PathBuf>) {
    if out.is_some() {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                find_file(&p, name, out);
                if out.is_some() {
                    return;
                }
            } else if p.file_name().and_then(|n| n.to_str()) == Some(name) {
                *out = Some(p);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("cuaskill-ckpt-{tag}-{}", std::process::id()))
    }

    #[test]
    fn save_and_restore_roundtrip() {
        let root = temp_root("roundtrip");
        let _ = fs::remove_dir_all(&root);
        let mgr = CheckpointManager::new(&root, 50.0);

        let payload = CheckpointPayload {
            ui_state: Some(json!({"window": "记事本", "focus": "编辑框"})),
            file_snapshot: None,
        };
        let rec = mgr.save_checkpoint("exec-1", "n1", &payload).unwrap();
        assert!(rec.checkpoint_id.starts_with("exec-1__n1__"));

        let report = mgr.restore(&rec.checkpoint_id).unwrap();
        assert!(report.ok);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_checkpoint_is_conflict() {
        let root = temp_root("missing");
        let _ = fs::remove_dir_all(&root);
        let mgr = CheckpointManager::new(&root, 50.0);
        let err = mgr.restore("does-not-exist").unwrap_err();
        assert_eq!(err.code, ErrorCode::CheckpointConflict);
    }

    #[test]
    fn budget_exceeded_rejected() {
        let root = temp_root("budget");
        let _ = fs::remove_dir_all(&root);
        let mgr = CheckpointManager::new(&root, 0.000001);
        let payload = CheckpointPayload {
            ui_state: Some(json!({"window": "记事本"})),
            file_snapshot: None,
        };
        let err = mgr.save_checkpoint("exec-1", "n1", &payload).unwrap_err();
        assert_eq!(err.code, ErrorCode::BudgetExhausted);
        let _ = fs::remove_dir_all(&root);
    }
}
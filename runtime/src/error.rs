//! 统一错误模型与错误码总表（《2-2 接口设计说明书》§10）。
//!
//! 所有模块、MCP 工具与内部接口的错误统一包装为：
//! `{"error": {"code": "...", "message": "...", "retryable": true, "detail": {...}}}`

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 《2-2》§10 错误码总表（14 项，冻结）。
///
/// 任何新增错误码须同步更新总表与 docs/INTERFACES.md 的映射，
/// 否则联调测试拒绝合并。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ErrorCode {
    CaptureFailed,
    WindowNotFound,
    UiaComError,
    ElementNotFound,
    AmbiguousMatch,
    VisionTimeout,
    VisionBudgetExhausted,
    InvalidArguments,
    DuplicateVersion,
    PlanFailed,
    NodeTimeout,
    CheckpointConflict,
    BudgetExhausted,
    ToolNotFound,
    /// 实现层兜底码：仅用于未归类的内部/存储错误，**不属于** §10 冻结总表。
    /// 对外统一为 isError=true，不允许业务代码依赖其语义。
    Internal,
}

impl ErrorCode {
    /// 冻结总表的条数（不含兜底码 Internal）。
    pub const FROZEN_TOTAL: usize = 14;

    /// 冻结总表的 14 项（不含 Internal）。
    pub const FROZEN: [ErrorCode; 14] = [
        ErrorCode::CaptureFailed,
        ErrorCode::WindowNotFound,
        ErrorCode::UiaComError,
        ErrorCode::ElementNotFound,
        ErrorCode::AmbiguousMatch,
        ErrorCode::VisionTimeout,
        ErrorCode::VisionBudgetExhausted,
        ErrorCode::InvalidArguments,
        ErrorCode::DuplicateVersion,
        ErrorCode::PlanFailed,
        ErrorCode::NodeTimeout,
        ErrorCode::CheckpointConflict,
        ErrorCode::BudgetExhausted,
        ErrorCode::ToolNotFound,
    ];

    /// 与 2-2 §10 总表逐字一致的大写蛇形字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::CaptureFailed => "CAPTURE_FAILED",
            ErrorCode::WindowNotFound => "WINDOW_NOT_FOUND",
            ErrorCode::UiaComError => "UIA_COM_ERROR",
            ErrorCode::ElementNotFound => "ELEMENT_NOT_FOUND",
            ErrorCode::AmbiguousMatch => "AMBIGUOUS_MATCH",
            ErrorCode::VisionTimeout => "VISION_TIMEOUT",
            ErrorCode::VisionBudgetExhausted => "VISION_BUDGET_EXHAUSTED",
            ErrorCode::InvalidArguments => "INVALID_ARGUMENTS",
            ErrorCode::DuplicateVersion => "DUPLICATE_VERSION",
            ErrorCode::PlanFailed => "PLAN_FAILED",
            ErrorCode::NodeTimeout => "NODE_TIMEOUT",
            ErrorCode::CheckpointConflict => "CHECKPOINT_CONFLICT",
            ErrorCode::BudgetExhausted => "BUDGET_EXHAUSTED",
            ErrorCode::ToolNotFound => "TOOL_NOT_FOUND",
            ErrorCode::Internal => "INTERNAL_ERROR",
        }
    }

    /// 与 2-2 §10 总表“可重试”列一致。
    pub fn retryable(self) -> bool {
        matches!(
            self,
            ErrorCode::CaptureFailed
                | ErrorCode::WindowNotFound
                | ErrorCode::UiaComError
                | ErrorCode::ElementNotFound
                | ErrorCode::VisionTimeout
                | ErrorCode::NodeTimeout
        )
    }

    /// 从字符串反查错误码（MCP 边界 / 反序列化用）。
    pub fn from_code_str(s: &str) -> Option<ErrorCode> {
        ErrorCode::FROZEN
            .iter()
            .copied()
            .find(|c| c.as_str() == s)
    }
}

/// 统一错误信封体。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
}

/// 统一错误信封：`{"error": {...}}`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

/// 运行期统一错误类型（thiserror）。
#[derive(Debug, Clone, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub detail: Option<Value>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: Value) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn is_retryable(&self) -> bool {
        self.code.retryable()
    }

    /// 转成对外统一错误信封（MCP `isError: true` 的 content 亦使用该结构）。
    pub fn to_envelope(&self) -> ErrorEnvelope {
        ErrorEnvelope {
            error: ErrorBody {
                code: self.code.as_str().to_string(),
                message: self.message.clone(),
                retryable: self.code.retryable(),
                detail: self.detail.clone(),
            },
        }
    }

    /// 内部存储/IO 错误的统一兜底（仅限实现层，见 [`ErrorCode::Internal`]）。
    pub fn internal(context: impl Into<String>, err: impl std::fmt::Display) -> Self {
        AppError::new(
            ErrorCode::Internal,
            format!("{}: {}", context.into(), err),
        )
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_table_has_14_unique_codes() {
        assert_eq!(ErrorCode::FROZEN.len(), ErrorCode::FROZEN_TOTAL);
        let mut names: Vec<&str> = ErrorCode::FROZEN.iter().map(|c| c.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 14);
    }

    #[test]
    fn retryable_matches_spec() {
        assert!(ErrorCode::CaptureFailed.retryable());
        assert!(ErrorCode::NodeTimeout.retryable());
        assert!(!ErrorCode::AmbiguousMatch.retryable());
        assert!(!ErrorCode::BudgetExhausted.retryable());
    }

    #[test]
    fn envelope_shape() {
        let e = AppError::new(ErrorCode::ElementNotFound, "未找到元素").with_detail(serde_json::json!({"node_id": "n3"}));
        let v = serde_json::to_value(e.to_envelope()).unwrap();
        assert_eq!(v["error"]["code"], "ELEMENT_NOT_FOUND");
        assert_eq!(v["error"]["retryable"], true);
        assert_eq!(v["error"]["detail"]["node_id"], "n3");
    }
}
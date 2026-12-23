"""感知层错误模型（错误码与《2-2 接口设计说明书》§10 总表一致）。

统一错误信封形态（与 Rust 侧 ``AppError::to_envelope`` 一致）::

    {"error": {"code": "CAPTURE_FAILED", "message": "...", "retryable": true, "detail": {...}}}

约定：感知层失败抛 :class:`PerceptionError` 子类，不中断执行器；
由调用方（执行器 / stdio 桥）捕获并转为错误信封。
"""
from __future__ import annotations

from typing import Any, Optional


class ErrorCode:
    """《2-2》§10 冻结总表（14 项）+ 实现层兜底 INTERNAL_ERROR。"""

    CAPTURE_FAILED = "CAPTURE_FAILED"
    WINDOW_NOT_FOUND = "WINDOW_NOT_FOUND"
    UIA_COM_ERROR = "UIA_COM_ERROR"
    ELEMENT_NOT_FOUND = "ELEMENT_NOT_FOUND"
    AMBIGUOUS_MATCH = "AMBIGUOUS_MATCH"
    VISION_TIMEOUT = "VISION_TIMEOUT"
    VISION_BUDGET_EXHAUSTED = "VISION_BUDGET_EXHAUSTED"
    INVALID_ARGUMENTS = "INVALID_ARGUMENTS"
    DUPLICATE_VERSION = "DUPLICATE_VERSION"
    PLAN_FAILED = "PLAN_FAILED"
    NODE_TIMEOUT = "NODE_TIMEOUT"
    CHECKPOINT_CONFLICT = "CHECKPOINT_CONFLICT"
    BUDGET_EXHAUSTED = "BUDGET_EXHAUSTED"
    TOOL_NOT_FOUND = "TOOL_NOT_FOUND"
    INTERNAL_ERROR = "INTERNAL_ERROR"  # 实现层兜底（不属于冻结总表）


FROZEN_CODES = tuple(
    v
    for k, v in vars(ErrorCode).items()
    if k.isupper() and isinstance(v, str) and k != "INTERNAL_ERROR"
)

RETRYABLE = frozenset(
    {
        ErrorCode.CAPTURE_FAILED,
        ErrorCode.WINDOW_NOT_FOUND,
        ErrorCode.UIA_COM_ERROR,
        ErrorCode.ELEMENT_NOT_FOUND,
        ErrorCode.VISION_TIMEOUT,
        ErrorCode.NODE_TIMEOUT,
    }
)


class PerceptionError(Exception):
    """感知层统一异常基类。"""

    code: str = ErrorCode.INTERNAL_ERROR

    def __init__(self, message: str = "", detail: Any = None):
        super().__init__(message)
        self.message = message
        self.detail = detail

    @property
    def retryable(self) -> bool:
        return self.code in RETRYABLE

    def to_envelope(self) -> dict:
        body: dict = {
            "code": self.code,
            "message": self.message,
            "retryable": self.retryable,
        }
        if self.detail is not None:
            body["detail"] = self.detail
        return {"error": body}

    def to_error(self) -> dict:
        """错误信封里的 error 体（stdio 桥用）。"""
        return self.to_envelope()["error"]


class CaptureFailedError(PerceptionError):
    code = ErrorCode.CAPTURE_FAILED


class WindowNotFoundError(PerceptionError):
    code = ErrorCode.WINDOW_NOT_FOUND


class UiaComError(PerceptionError):
    code = ErrorCode.UIA_COM_ERROR


class ElementNotFoundError(PerceptionError):
    code = ErrorCode.ELEMENT_NOT_FOUND


class AmbiguousMatchError(PerceptionError):
    code = ErrorCode.AMBIGUOUS_MATCH


class VisionTimeoutError(PerceptionError):
    code = ErrorCode.VISION_TIMEOUT


class VisionBudgetExhaustedError(PerceptionError):
    code = ErrorCode.VISION_BUDGET_EXHAUSTED


class InvalidArgumentsError(PerceptionError):
    code = ErrorCode.INVALID_ARGUMENTS
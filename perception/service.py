"""感知服务 stdio JSON 桥（Rust 运行时 ↔ Python 感知层）。

跨进程协议（《2-2》§1.2 / 《5_技术规范》§2.1：stdio/JSON 消息 + schema_version + trace_id）：

请求（stdin，每行一条）::

    {"schema_version": "1.0", "id": 1, "trace_id": "...",
     "method": "perception.capture", "params": {"region": "full", "task_id": "t1"}}

响应（stdout，每行一条）::

    {"schema_version": "1.0", "id": 1, "trace_id": "...", "ok": true, "result": {...}}
    {"schema_version": "1.0", "id": 1, "trace_id": "...", "ok": false,
     "error": {"code": "CAPTURE_FAILED", "message": "...", "retryable": true}}

方法：``perception.ping`` / ``perception.capture`` / ``perception.get_tree`` /
``perception.locate`` / ``perception.describe`` / ``perception.recognize_state``。

启动：``python -m perception.service``
"""
from __future__ import annotations

import json
import sys
from typing import Any, Optional

from .config import PerceptionConfig
from .errors import ErrorCode, PerceptionError
from .locator import LocatorService
from .models import SCHEMA_VERSION
from .screenshot import ScreenshotService
from .state import StateRecognizer
from .uia import AccessibilityService
from .vision import VisionAdapter


class PerceptionService:
    """方法分发器（不关心传输层：stdio 循环或测试直接调用 ``handle``）。"""

    def __init__(self, config: Optional[PerceptionConfig] = None):
        self.config = config or PerceptionConfig.from_env()
        self.screenshots = ScreenshotService(self.config)
        self.uia = AccessibilityService(self.config)
        self.vision = VisionAdapter(self.config)
        self.locator = LocatorService(self.config, self.uia, self.screenshots, self.vision)
        self.state = StateRecognizer()

    def handle(self, method: str, params: Optional[dict]) -> Any:
        params = params or {}
        if method == "perception.ping":
            return {"pong": True, "schema_version": SCHEMA_VERSION}
        if method == "perception.capture":
            return self.screenshots.capture(
                region=params.get("region", "full"),
                task_id=params.get("task_id", "default"),
            ).to_dict()
        if method == "perception.get_tree":
            return self.uia.get_tree(
                window=params.get("window"),
                max_depth=params.get("max_depth"),
            ).to_dict()
        if method == "perception.locate":
            query = params.get("query", params)
            return self.locator.locate(
                query, task_id=params.get("task_id", "default")
            ).to_dict()
        if method == "perception.describe":
            return self.vision.describe(
                params.get("image_path", ""),
                params.get("prompt_template", "locate_v1.txt"),
                params.get("options"),
            ).to_dict()
        if method == "perception.recognize_state":
            return self.state.recognize_state(params).to_dict()

        err = PerceptionError(f"未知方法: {method}")
        err.code = ErrorCode.INVALID_ARGUMENTS
        raise err


def _error_resp(msg_id: Any, trace_id: Any, *, code: str, message: str, retryable: bool = False, detail: Any = None) -> dict:
    error: dict = {"code": code, "message": message, "retryable": retryable}
    if detail is not None:
        error["detail"] = detail
    return {
        "schema_version": SCHEMA_VERSION,
        "id": msg_id,
        "trace_id": trace_id,
        "ok": False,
        "error": error,
    }


def main(argv: Optional[list[str]] = None) -> int:
    """stdio 主循环：逐行读请求 → 逐行写响应。"""
    service = PerceptionService()
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        msg_id = None
        trace_id = None
        try:
            req = json.loads(line)
            msg_id = req.get("id")
            trace_id = req.get("trace_id")
            method = req.get("method", "")
            params = req.get("params") or {}
            result = service.handle(method, params)
            resp = {
                "schema_version": SCHEMA_VERSION,
                "id": msg_id,
                "trace_id": trace_id,
                "ok": True,
                "result": result,
            }
        except PerceptionError as exc:
            resp = _error_resp(
                msg_id,
                trace_id,
                code=exc.code,
                message=exc.message,
                retryable=exc.retryable,
                detail=exc.detail,
            )
        except Exception as exc:  # 兜底：未归类异常
            resp = _error_resp(
                msg_id, trace_id, code=ErrorCode.INTERNAL_ERROR, message=str(exc)
            )
        sys.stdout.write(json.dumps(resp, ensure_ascii=False) + "\n")
        sys.stdout.flush()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
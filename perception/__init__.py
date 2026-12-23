"""CUA-Skill 感知层（Python 侧）。

模块与《2-2 接口设计说明书》§2 的对应关系：

==============  ==============================  ==========================
模块             接口                             函数
==============  ==============================  ==========================
screenshot      IF-P01 截图采集                  ``capture(region)``
uia             IF-P02 可访问性树                ``get_tree(window)``
locator         IF-P03 元素定位                  ``locate(query)``
vision          IF-P04 视觉理解                  ``describe(image, prompt)``
state           IF-P05 状态识别                  ``recognize_state(ctx)``
service         Rust↔Python stdio JSON 桥         ``PerceptionService.handle``
==============  ==============================  ==========================

第三方依赖（uiautomation / Pillow）只在函数内按需导入，
因此本包在未安装依赖的开发机上也可以被导入与单测。
"""
from .config import PerceptionConfig
from .errors import (
    AmbiguousMatchError,
    CaptureFailedError,
    ElementNotFoundError,
    ErrorCode,
    InvalidArgumentsError,
    PerceptionError,
    UiaComError,
    VisionBudgetExhaustedError,
    VisionTimeoutError,
    WindowNotFoundError,
)
from .locator import LocatorService, find_matches
from .models import (
    SCHEMA_VERSION,
    STATE_TAGS,
    CaptureResult,
    LocateQuery,
    LocatorResult,
    StateResult,
    TreeNode,
    TreeResult,
    VisionResult,
    bbox_center,
    now_iso8601,
)
from .screenshot import ScreenshotService
from .state import StateRecognizer
from .uia import AccessibilityService
from .vision import VisionAdapter

__all__ = [
    "SCHEMA_VERSION",
    "STATE_TAGS",
    "PerceptionConfig",
    "PerceptionError",
    "ErrorCode",
    "CaptureFailedError",
    "WindowNotFoundError",
    "UiaComError",
    "ElementNotFoundError",
    "AmbiguousMatchError",
    "VisionTimeoutError",
    "VisionBudgetExhaustedError",
    "InvalidArgumentsError",
    "CaptureResult",
    "TreeNode",
    "TreeResult",
    "LocateQuery",
    "LocatorResult",
    "VisionResult",
    "StateResult",
    "now_iso8601",
    "bbox_center",
    "ScreenshotService",
    "AccessibilityService",
    "VisionAdapter",
    "StateRecognizer",
    "LocatorService",
    "find_matches",
]
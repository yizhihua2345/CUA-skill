"""感知层数据模型（与《2-2 接口设计说明书》§2 的 5 个接口一一对应）。

约定：
- ``bbox = [left, top, right, bottom]``（屏幕像素坐标，闭区间顶点）；
- 每个 ``to_dict()`` 输出都带 ``schema_version = "1.0"``；
- 使用标准库 dataclasses（当前阶段不引入 pydantic 运行时依赖）。
"""
from __future__ import annotations

from dataclasses import asdict, dataclass, field
from datetime import datetime, timedelta, timezone
from typing import Any, Optional

SCHEMA_VERSION = "1.0"

SHANGHAI_TZ = timezone(timedelta(hours=8))


def now_iso8601() -> str:
    """当前时间：ISO 8601，Asia/Shanghai（+08:00）。"""
    return datetime.now(SHANGHAI_TZ).isoformat(timespec="seconds")


# ---------------------------------------------------------------------------
# IF-P01 截图采集
# ---------------------------------------------------------------------------
@dataclass
class CaptureResult:
    path: str
    timestamp: str
    resolution: list[int]
    seq: int
    schema_version: str = SCHEMA_VERSION

    def to_dict(self) -> dict:
        return asdict(self)


# ---------------------------------------------------------------------------
# IF-P02 可访问性树
# ---------------------------------------------------------------------------
@dataclass
class TreeNode:
    name: str
    control_type: str
    bbox: list[int] = field(default_factory=list)
    enabled: bool = True
    node_path: str = ""
    children: list["TreeNode"] = field(default_factory=list)

    def to_dict(self) -> dict:
        return asdict(self)


@dataclass
class TreeResult:
    root: Optional[TreeNode] = None
    truncated: bool = False
    fetched_at: str = ""
    schema_version: str = SCHEMA_VERSION

    def to_dict(self) -> dict:
        return asdict(self)


# ---------------------------------------------------------------------------
# IF-P03 元素定位
# ---------------------------------------------------------------------------
@dataclass
class LocateQuery:
    name: Optional[str] = None
    control_type: Optional[str] = None
    container: Optional[str] = None
    description: Optional[str] = None
    bbox: Optional[list[int]] = None
    strategy: str = "uia_first"  # uia_first | vision | coordinate
    timeout_s: float = 5.0

    @classmethod
    def from_dict(cls, d: dict) -> "LocateQuery":
        return cls(
            name=d.get("name"),
            control_type=d.get("control_type"),
            container=d.get("container"),
            description=d.get("description"),
            bbox=d.get("bbox"),
            strategy=d.get("strategy") or "uia_first",
            timeout_s=float(d.get("timeout_s", 5.0)),
        )


@dataclass
class LocatorResult:
    method: str  # uia | vision | coordinate
    confidence: float
    bbox: list[int]
    element_ref: Optional[str]
    elapsed_ms: int
    candidates: list[dict] = field(default_factory=list)
    schema_version: str = SCHEMA_VERSION

    def to_dict(self) -> dict:
        return asdict(self)


# ---------------------------------------------------------------------------
# IF-P04 视觉理解
# ---------------------------------------------------------------------------
@dataclass
class VisionCandidate:
    label: str
    bbox: list[int]
    confidence: float


@dataclass
class VisionResult:
    candidates: list[dict]
    summary: str
    model: str
    elapsed_ms: int
    tokens: int
    schema_version: str = SCHEMA_VERSION

    def to_dict(self) -> dict:
        return asdict(self)


# ---------------------------------------------------------------------------
# IF-P05 状态识别
# ---------------------------------------------------------------------------
# 状态标签封闭枚举（新增标签须升 schema 版本，见 2-2 §2.5）
STATE_TAGS = frozenset(
    {
        "modal_dialog_open",
        "window_focus_lost",
        "element_missing",
        "element_appeared",
        "input_enabled",
        "input_disabled",
        "task_window_closed",
        "target_window_focused",
    }
)


@dataclass
class StateResult:
    state_tags: list[str]
    dialog: Optional[dict]
    detected_at: str
    schema_version: str = SCHEMA_VERSION

    def to_dict(self) -> dict:
        return asdict(self)


# ---------------------------------------------------------------------------
# 公共工具
# ---------------------------------------------------------------------------
def bbox_center(bbox: list[int]) -> list[int]:
    """bbox [l, t, r, b] → 中心点 [x, y]。"""
    left, top, right, bottom = bbox[:4]
    return [int((left + right) / 2), int((top + bottom) / 2)]


def to_plain(value: Any) -> Any:
    """dataclass → dict（已是 dict/list 的原样返回）。"""
    if hasattr(value, "to_dict"):
        return value.to_dict()
    return value
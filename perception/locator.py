"""IF-P03 元素定位接口：``locate(query) -> LocatorResult``。

三级策略链（《2-2》§2.3）：
``uia_first``（默认）→ UIA 语义匹配 → 失败降级 vision → 失败降级 coordinate。
每次切换都应在事件流里记录 ``locate`` 事件（method + confidence + elapsed_ms），
置信度 < 0.6（``low_confidence_threshold``）视为定位存疑，由上层触发状态复核。
错误码：``ELEMENT_NOT_FOUND``、``AMBIGUOUS_MATCH``（返回候选列表）。
"""
from __future__ import annotations

import time
from typing import Optional

from .config import PerceptionConfig
from .errors import (
    AmbiguousMatchError,
    ElementNotFoundError,
    PerceptionError,
    VisionBudgetExhaustedError,
    VisionTimeoutError,
)
from .models import LocateQuery, LocatorResult, TreeNode
from .screenshot import ScreenshotService
from .uia import AccessibilityService
from .vision import VisionAdapter


def find_matches(root: Optional[TreeNode], query: LocateQuery) -> list[TreeNode]:
    """在 UIA 树中按 name（包含、忽略大小写）+ control_type（精确、忽略大小写）过滤。

    TODO(S1)：支持 ``container`` 区域限定与正则/模糊匹配。
    """
    if root is None:
        return []
    if not query.name and not query.control_type:
        return []
    out: list[TreeNode] = []
    stack: list[TreeNode] = [root]
    while stack:
        node = stack.pop()
        ok = True
        if query.name and query.name.lower() not in (node.name or "").lower():
            ok = False
        if query.control_type and query.control_type.lower() != (node.control_type or "").lower():
            ok = False
        if ok:
            out.append(node)
        stack.extend(reversed(node.children))
    return out


class LocatorService:
    def __init__(
        self,
        config: Optional[PerceptionConfig] = None,
        uia: Optional[AccessibilityService] = None,
        screenshots: Optional[ScreenshotService] = None,
        vision: Optional[VisionAdapter] = None,
    ):
        self.config = config or PerceptionConfig()
        self.uia = uia or AccessibilityService(self.config)
        self.screenshots = screenshots or ScreenshotService(self.config)
        self.vision = vision or VisionAdapter(self.config)

    def locate(self, query, task_id: str = "default") -> LocatorResult:
        if isinstance(query, dict):
            query = LocateQuery.from_dict(query)
        started = time.perf_counter()
        strategy = query.strategy or "uia_first"

        # 1) UIA 语义定位
        if strategy in ("uia_first", "uia"):
            try:
                result = self._locate_uia(query, started)
                if result is not None:
                    return result
            except AmbiguousMatchError:
                raise
            except PerceptionError:
                pass  # UIA_COM_ERROR / WINDOW_NOT_FOUND → 降级
            if strategy == "uia":
                raise ElementNotFoundError(
                    "UIA 定位失败", detail={"query": query.name, "control_type": query.control_type}
                )

        # 2) 视觉兜底
        if strategy in ("uia_first", "vision"):
            try:
                result = self._locate_vision(query, task_id, started)
                if result is not None:
                    return result
            except (VisionTimeoutError, VisionBudgetExhaustedError):
                pass  # 降级到坐标兜底

        # 3) 坐标兜底（使用 query 自带的 bbox）
        if query.bbox:
            return LocatorResult(
                method="coordinate",
                confidence=0.3,
                bbox=list(query.bbox)[:4],
                element_ref=None,
                elapsed_ms=_elapsed_ms(started),
                candidates=[],
            )

        raise ElementNotFoundError(
            "三级定位均失败：UIA 未命中，视觉无候选，且无坐标兜底",
            detail={"query": query.name, "control_type": query.control_type},
        )

    def _locate_uia(self, query: LocateQuery, started: float) -> Optional[LocatorResult]:
        tree = self.uia.get_tree(window=None)
        matches = find_matches(tree.root, query)
        if not matches:
            return None
        if len(matches) > 1:
            raise AmbiguousMatchError(
                f"多候选匹配（{len(matches)} 个），请上层选择",
                detail={
                    "candidates": [
                        {
                            "name": n.name,
                            "control_type": n.control_type,
                            "bbox": n.bbox,
                            "node_path": n.node_path,
                        }
                        for n in matches[:10]
                    ]
                },
            )
        node = matches[0]
        return LocatorResult(
            method="uia",
            confidence=0.9,
            bbox=node.bbox,
            element_ref=node.node_path or None,
            elapsed_ms=_elapsed_ms(started),
        )

    def _locate_vision(
        self, query: LocateQuery, task_id: str, started: float
    ) -> Optional[LocatorResult]:
        shot = self.screenshots.capture("full", task_id)
        result = self.vision.describe(
            shot.path,
            "locate_v1.txt",
            {
                "timeout_s": query.timeout_s,
                "budget_left": self.config.vision_budget_per_task,
            },
        )
        if not result.candidates:
            return None
        best = max(result.candidates, key=lambda c: float(c.get("confidence", 0.0)))
        bbox = [int(x) for x in (best.get("bbox") or [])][:4]
        return LocatorResult(
            method="vision",
            confidence=float(best.get("confidence", 0.0)),
            bbox=bbox,
            element_ref=None,
            elapsed_ms=_elapsed_ms(started),
            candidates=result.candidates,
        )


def _elapsed_ms(started: float) -> int:
    return int((time.perf_counter() - started) * 1000)
"""IF-P02 可访问性树接口：``get_tree(window) -> TreeResult``。

约定（《2-2》§2.2）：
- ``window``：``{"hwnd": int}`` / ``{"title": str}`` / ``None``（前台窗口）；
- 默认按需展开（lazy），``max_depth`` 缺省 6；大树截断时置 ``truncated: true``
  并支持 ``expand(node_path)`` 二次调用；
- 错误码：``WINDOW_NOT_FOUND``、``UIA_COM_ERROR``；
- 依赖：``uiautomation``（Windows UI Automation 的 Python 封装）。
"""
from __future__ import annotations

from typing import Optional

from .config import PerceptionConfig
from .errors import InvalidArgumentsError, UiaComError, WindowNotFoundError
from .models import TreeResult, TreeNode, now_iso8601


class AccessibilityService:
    def __init__(self, config: Optional[PerceptionConfig] = None):
        self.config = config or PerceptionConfig()

    def get_tree(
        self, window: Optional[dict] = None, max_depth: Optional[int] = None
    ) -> TreeResult:
        """读取窗口的 UIA 树（递归到 ``max_depth``，超出节点上限截断）。"""
        try:
            import uiautomation as auto  # type: ignore
        except Exception as exc:  # pragma: no cover - 依赖缺失路径
            raise UiaComError(f"缺少 UI Automation 依赖 uiautomation: {exc}") from exc

        depth_limit = self.config.default_max_depth if max_depth is None else int(max_depth)
        if depth_limit < 1:
            raise InvalidArgumentsError("max_depth 必须 ≥ 1")

        try:
            control = self._resolve_window(auto, window)
            counter = {"n": 0}
            root = self._walk(control, 0, depth_limit, counter)
            truncated = counter["n"] >= self.config.max_tree_nodes
            return TreeResult(root=root, truncated=truncated, fetched_at=now_iso8601())
        except (UiaComError, WindowNotFoundError, InvalidArgumentsError):
            raise
        except Exception as exc:
            raise UiaComError(f"UIA 读取失败: {exc}") from exc

    @staticmethod
    def _resolve_window(auto, window: Optional[dict]):
        if not window:
            ctrl = auto.GetForegroundControl()
            if ctrl is None:
                raise WindowNotFoundError("无法获取前台窗口")
            return ctrl
        if window.get("hwnd"):
            ctrl = auto.ControlFromHandle(int(window["hwnd"]))
            if ctrl is None:
                raise WindowNotFoundError(f"窗口不存在: hwnd={window['hwnd']}")
            return ctrl
        title = window.get("title")
        if title:
            ctrl = auto.WindowControl(searchDepth=1, Name=title)
            if not ctrl.Exists(0):
                raise WindowNotFoundError(f"窗口不存在: title={title}")
            return ctrl
        raise InvalidArgumentsError("window 必须带 hwnd 或 title")

    def _walk(self, control, depth: int, max_depth: int, counter: dict) -> TreeNode:
        counter["n"] += 1
        rect = control.BoundingRectangle
        bbox = [int(rect.left), int(rect.top), int(rect.right), int(rect.bottom)]
        node = TreeNode(
            name=str(getattr(control, "Name", "") or ""),
            control_type=str(getattr(control, "ControlTypeName", "") or ""),
            bbox=bbox,
            enabled=bool(getattr(control, "IsEnabled", True)),
            node_path=f"uia://{getattr(control, 'ControlTypeName', '')}/{depth}/{counter['n']}",
        )
        if depth < max_depth and counter["n"] < self.config.max_tree_nodes:
            try:
                for child in control.GetChildren():
                    node.children.append(self._walk(child, depth + 1, max_depth, counter))
                    if counter["n"] >= self.config.max_tree_nodes:
                        break
            except Exception:
                # 单个子树读失败不阻断整棵树
                pass
        return node

    def expand(self, node_path: str, max_depth: int = 2) -> TreeNode:
        """对截断的大树按 ``node_path`` 二次展开。

        TODO(S1)：需要维护 node_path → UIA 控件的缓存映射（见 docs/ARCHITECTURE.md）。
        """
        raise NotImplementedError("expand(node_path) 将在 S1 里程碑接入")
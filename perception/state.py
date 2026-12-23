"""IF-P05 状态识别接口：``recognize_state(ctx) -> StateResult``。

约定（《2-2》§2.5）：
- ``ctx = {"tree": TreeResult 或 TreeNode dict, "screenshot"?: path}``；
- 输出 ``state_tags``（封闭枚举，见 ``models.STATE_TAGS``）+ ``dialog``；
- 规则式骨架实现：从 UIA 树中识别模态对话框、窗口存在性等；
  TODO(S1)：接入视觉摘要（screenshot + IF-P04）做视觉状态复核。
"""
from __future__ import annotations

from typing import Any, Optional

from .models import STATE_TAGS, StateResult, TreeNode, TreeResult, now_iso8601


def _to_tree_node(value: Any) -> Optional[TreeNode]:
    """把 TreeResult / TreeNode / dict 统一转成 TreeNode。"""
    if value is None:
        return None
    if isinstance(value, TreeResult):
        return value.root
    if isinstance(value, TreeNode):
        return value
    if isinstance(value, dict):
        if "root" in value:  # TreeResult dict
            return _to_tree_node(value.get("root"))
        children = [_to_tree_node(c) for c in (value.get("children") or [])]
        return TreeNode(
            name=str(value.get("name", "")),
            control_type=str(value.get("control_type", "")),
            bbox=list(value.get("bbox") or []),
            enabled=bool(value.get("enabled", True)),
            node_path=str(value.get("node_path", "")),
            children=[c for c in children if c is not None],
        )
    return None


def _buttons_of(node: TreeNode) -> list[str]:
    return [
        c.name
        for c in node.children
        if (c.control_type or "").lower() in ("button", "splitbutton")
    ]


def _find_dialog(root: TreeNode) -> Optional[dict]:
    """广度优先找第一个模态对话框（Dialog 控件，或带按钮的非根 Window）。"""
    queue: list[TreeNode] = [root]
    while queue:
        node = queue.pop(0)
        ctype = (node.control_type or "").lower()
        is_dialog = ctype == "dialog" or (
            ctype == "window" and node is not root and bool(_buttons_of(node))
        )
        if is_dialog:
            return {"title": node.name, "buttons": _buttons_of(node)}
        queue.extend(node.children)
    return None


class StateRecognizer:
    def recognize_state(self, ctx: dict) -> StateResult:
        root = _to_tree_node((ctx or {}).get("tree"))
        tags: list[str] = []
        dialog: Optional[dict] = None

        if root is None:
            # 没有可用的树（窗口已关闭 / 读取失败）→ 任务窗口关闭
            tags.append("task_window_closed")
        else:
            dialog = _find_dialog(root)
            if dialog is not None:
                tags.append("modal_dialog_open")
            tags.append("target_window_focused")

        # 未知标签防御：只输出封闭枚举内的值
        tags = sorted({t for t in tags if t in STATE_TAGS})
        return StateResult(state_tags=tags, dialog=dialog, detected_at=now_iso8601())
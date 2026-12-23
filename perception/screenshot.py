"""IF-P01 截图采集接口：``capture(region) -> CaptureResult``。

约定（《2-2》§2.1）：
- 截图按任务内序号编号（``screenshots/<task_id>/<seq>.png``）；
- 采集失败返回错误码 ``CAPTURE_FAILED``，不抛未包装异常中断执行器；
- 依赖：Pillow（``ImageGrab``）。
"""
from __future__ import annotations

from pathlib import Path
from typing import Any, Optional

from .config import PerceptionConfig
from .errors import CaptureFailedError, InvalidArgumentsError
from .models import CaptureResult, now_iso8601


class ScreenshotService:
    def __init__(self, config: Optional[PerceptionConfig] = None):
        self.config = config or PerceptionConfig()
        self._seq: dict[str, int] = {}

    def capture(self, region: Any = "full", task_id: str = "default") -> CaptureResult:
        """截图。

        Args:
            region: ``"full"`` 或区域对象。
                《2-2》§2.1 原文写法为 ``{x, y, w, h}``；MCP ``capture_screen`` 工具
                schema 用 ``{x, y, width, height}``，两种键名均接受（宽/高别名 ``w``/``h``）。
            task_id: 任务标识，用于按任务分目录与序号。
        """
        try:
            from PIL import ImageGrab  # type: ignore
        except Exception as exc:  # pragma: no cover - 依赖缺失路径
            raise CaptureFailedError(f"缺少截图依赖 Pillow: {exc}") from exc

        box = None
        if isinstance(region, dict):
            try:
                rx = int(region["x"])
                ry = int(region["y"])
                rw = int(region["width"] if "width" in region else region["w"])
                rh = int(region["height"] if "height" in region else region["h"])
                box = (rx, ry, rx + rw, ry + rh)
            except Exception as exc:
                raise InvalidArgumentsError(f"region 参数非法: {region}") from exc
        elif region not in (None, "full"):
            raise InvalidArgumentsError(f"region 参数非法: {region!r}（应为 'full' 或区域对象）")

        seq = self._seq.get(task_id, 0) + 1
        self._seq[task_id] = seq

        try:
            image = ImageGrab.grab(bbox=box)
            out_dir = Path(self.config.screenshots_dir) / str(task_id)
            out_dir.mkdir(parents=True, exist_ok=True)
            path = out_dir / f"{seq}.png"
            image.save(path)
            width, height = image.size
            return CaptureResult(
                path=str(path),
                timestamp=now_iso8601(),
                resolution=[int(width), int(height)],
                seq=seq,
            )
        except CaptureFailedError:
            raise
        except Exception as exc:
            raise CaptureFailedError(f"截图失败: {exc}") from exc
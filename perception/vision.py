"""IF-P04 视觉理解接口：``describe(image_path, prompt_template, options) -> VisionResult``。

约定（《2-2》§2.4 / §7）：
- 本地 Ollama OpenAI 兼容端点：``http://127.0.0.1:11434/v1/chat/completions``，
  模型 ``qwen2.5-vl-7b-int4``；
- 提示词模板固定且版本化（``prompts/locate_v1.txt``）；
- 超时 / 预算耗尽 → ``VISION_TIMEOUT`` / ``VISION_BUDGET_EXHAUSTED``，执行器降级到坐标兜底；
- 只用标准库 ``urllib`` 发起请求（不强制依赖 requests）。
"""
from __future__ import annotations

import base64
import json
import time
import urllib.request
from pathlib import Path
from typing import Optional

from .config import PerceptionConfig
from .errors import (
    InvalidArgumentsError,
    VisionBudgetExhaustedError,
    VisionTimeoutError,
)
from .models import VisionResult


def _strip_code_fence(text: str) -> str:
    """去掉模型常见的 ```json ... ``` 包裹。"""
    t = text.strip()
    if t.startswith("```"):
        lines = t.splitlines()
        if lines and lines[0].startswith("```"):
            lines = lines[1:]
        if lines and lines[-1].strip().startswith("```"):
            lines = lines[:-1]
        t = "\n".join(lines).strip()
    return t


def _parse_model_content(content: str) -> tuple[list[dict], str]:
    """解析模型输出：优先 JSON（candidates/summary），否则降级为摘要文本。"""
    text = _strip_code_fence(content)
    try:
        data = json.loads(text)
        if isinstance(data, dict):
            raw_candidates = data.get("candidates") or []
            candidates = []
            for c in raw_candidates:
                if not isinstance(c, dict):
                    continue
                candidates.append(
                    {
                        "label": str(c.get("label", "")),
                        "bbox": [int(x) for x in (c.get("bbox") or [])][:4],
                        "confidence": float(c.get("confidence", 0.0)),
                    }
                )
            return candidates, str(data.get("summary", ""))
    except Exception:
        pass
    return [], text[:500]


class VisionAdapter:
    def __init__(self, config: Optional[PerceptionConfig] = None):
        self.config = config or PerceptionConfig()

    def load_template(self, prompt_template: str = "locate_v1.txt") -> str:
        path = Path(self.config.prompts_dir) / prompt_template
        if not path.exists():
            raise InvalidArgumentsError(f"提示词模板不存在: {path}")
        return path.read_text(encoding="utf-8")

    def describe(
        self,
        image_path: str,
        prompt_template: str = "locate_v1.txt",
        options: Optional[dict] = None,
    ) -> VisionResult:
        options = options or {}
        budget_left = options.get("budget_left")
        if budget_left is not None and int(budget_left) <= 0:
            raise VisionBudgetExhaustedError(
                "视觉预算耗尽", detail={"budget_left": int(budget_left)}
            )

        timeout_s = float(options.get("timeout_s", self.config.vision_timeout_s))
        prompt = self.load_template(prompt_template)

        try:
            image_b64 = base64.b64encode(Path(image_path).read_bytes()).decode("ascii")
        except OSError as exc:
            raise InvalidArgumentsError(f"截图文件不可读: {image_path} ({exc})") from exc

        payload = {
            "model": self.config.vision_model,
            "messages": [
                {
                    "role": "user",
                    "content": [
                        {"type": "text", "text": prompt},
                        {
                            "type": "image_url",
                            "image_url": {"url": f"data:image/png;base64,{image_b64}"},
                        },
                    ],
                }
            ],
            "temperature": 0,
            "stream": False,
        }
        url = self.config.ollama_endpoint.rstrip("/") + "/v1/chat/completions"
        req = urllib.request.Request(
            url,
            data=json.dumps(payload).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )

        started = time.perf_counter()
        try:
            with urllib.request.urlopen(req, timeout=timeout_s) as resp:
                data = json.loads(resp.read().decode("utf-8"))
        except Exception as exc:
            raise VisionTimeoutError(f"视觉调用失败或超时: {exc}") from exc
        elapsed_ms = int((time.perf_counter() - started) * 1000)

        try:
            content = data["choices"][0]["message"]["content"]
        except Exception:
            content = ""
        tokens = int((data.get("usage") or {}).get("total_tokens", 0) or 0)
        candidates, summary = _parse_model_content(str(content))

        return VisionResult(
            candidates=candidates,
            summary=summary,
            model=self.config.vision_model,
            elapsed_ms=elapsed_ms,
            tokens=tokens,
        )
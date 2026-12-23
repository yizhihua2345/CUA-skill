"""感知层配置（《5_技术规范文档》§2.3：环境变量注入，前缀 ``CUASKILL_``）。"""
from __future__ import annotations

import os
from dataclasses import dataclass, field
from pathlib import Path


@dataclass
class PerceptionConfig:
    #: 隔离测试目录：全部 path 型输入必须位于其下（NFR-05 / NFR-06）
    test_dir: Path = field(default_factory=lambda: Path("sandbox"))
    #: 截图输出根目录（按 task_id 分子目录）
    screenshots_dir: Path = field(default_factory=lambda: Path("screenshots"))
    #: 提示词模板目录（版本化）
    prompts_dir: Path = field(default_factory=lambda: Path("prompts"))
    #: Ollama OpenAI 兼容端点
    ollama_endpoint: str = "http://127.0.0.1:11434"
    #: 视觉模型名（本地量化）
    vision_model: str = "qwen2.5-vl-7b-int4"
    #: 单次视觉调用超时（秒）
    vision_timeout_s: float = 15.0
    #: 单任务视觉调用上限（《2-1》§13）
    vision_budget_per_task: int = 4
    #: UIA 树默认展开深度（IF-P02 缺省 6）
    default_max_depth: int = 6
    #: 单次树读取节点上限（超出置 truncated=True）
    max_tree_nodes: int = 4000
    #: 定位置信度低于该值触发状态复核（IF-P03）
    low_confidence_threshold: float = 0.6

    @classmethod
    def from_env(cls) -> "PerceptionConfig":
        cfg = cls()
        env = os.environ
        if env.get("CUASKILL_TEST_DIR"):
            cfg.test_dir = Path(env["CUASKILL_TEST_DIR"])
        if env.get("CUASKILL_SCREENSHOTS_DIR"):
            cfg.screenshots_dir = Path(env["CUASKILL_SCREENSHOTS_DIR"])
        if env.get("CUASKILL_PROMPTS_DIR"):
            cfg.prompts_dir = Path(env["CUASKILL_PROMPTS_DIR"])
        if env.get("CUASKILL_OLLAMA_ENDPOINT"):
            cfg.ollama_endpoint = env["CUASKILL_OLLAMA_ENDPOINT"]
        if env.get("CUASKILL_VISION_MODEL"):
            cfg.vision_model = env["CUASKILL_VISION_MODEL"]
        if env.get("CUASKILL_VISION_TIMEOUT_S"):
            cfg.vision_timeout_s = float(env["CUASKILL_VISION_TIMEOUT_S"])
        if env.get("CUASKILL_VISION_BUDGET_PER_TASK"):
            cfg.vision_budget_per_task = int(env["CUASKILL_VISION_BUDGET_PER_TASK"])
        return cfg
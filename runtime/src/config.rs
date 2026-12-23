//! 运行时配置（《5_技术规范文档》§2.3）。
//!
//! 约定：
//! - 全部通过环境变量注入（前缀 `CUASKILL_`），敏感值只从环境变量读取、不落盘；
//! - `test_dir` 是隔离测试目录：所有 path 参数必须位于其下（NFR-05 / NFR-06）；
//! - 默认值保证 `cargo run` 在仓库根目录开箱即用。

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    /// 隔离测试目录（绝对路径或相对仓库根）。
    pub test_dir: PathBuf,
    /// SQLite 数据库文件。
    pub db_path: PathBuf,
    /// 单节点超时（秒），默认 60（FR-O03）。
    pub node_timeout_s: u64,
    /// 单任务视觉调用上限，默认 4（《2-1》§13）。
    pub vision_budget_per_task: u32,
    /// 单任务最大节点步数，默认 20（MCP `skill_run` 约束）。
    pub max_steps_per_task: u32,
    /// 检查点总量预算（MB），默认 50（FR-O04）。
    pub checkpoint_budget_mb: f64,
    /// 感知服务（Python）本地回环地址（见 docs/ARCHITECTURE.md 跨进程桥）。
    pub perception_endpoint: String,
    /// Ollama OpenAI 兼容端点（qwen2.5-vl-7b-int4）。
    pub ollama_endpoint: String,
    /// 视觉模型名。
    pub vision_model: String,
}

impl RuntimeConfig {
    /// 从环境变量读配置；未设置的项取默认值。
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        if let Ok(v) = std::env::var("CUASKILL_TEST_DIR") {
            cfg.test_dir = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("CUASKILL_DB_PATH") {
            cfg.db_path = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("CUASKILL_NODE_TIMEOUT_S") {
            if let Ok(n) = v.parse() {
                cfg.node_timeout_s = n;
            }
        }
        if let Ok(v) = std::env::var("CUASKILL_VISION_BUDGET_PER_TASK") {
            if let Ok(n) = v.parse() {
                cfg.vision_budget_per_task = n;
            }
        }
        if let Ok(v) = std::env::var("CUASKILL_MAX_STEPS_PER_TASK") {
            if let Ok(n) = v.parse() {
                cfg.max_steps_per_task = n;
            }
        }
        if let Ok(v) = std::env::var("CUASKILL_CHECKPOINT_BUDGET_MB") {
            if let Ok(n) = v.parse() {
                cfg.checkpoint_budget_mb = n;
            }
        }
        if let Ok(v) = std::env::var("CUASKILL_PERCEPTION_ENDPOINT") {
            cfg.perception_endpoint = v;
        }
        if let Ok(v) = std::env::var("CUASKILL_OLLAMA_ENDPOINT") {
            cfg.ollama_endpoint = v;
        }
        if let Ok(v) = std::env::var("CUASKILL_VISION_MODEL") {
            cfg.vision_model = v;
        }
        cfg
    }

    /// 仓库根目录的推断：环境变量 `CUASKILL_ROOT` 优先，否则当前工作目录。
    pub fn repo_root() -> PathBuf {
        std::env::var("CUASKILL_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            test_dir: PathBuf::from("sandbox"),
            db_path: PathBuf::from("data/cuaskill.db"),
            node_timeout_s: 60,
            vision_budget_per_task: 4,
            max_steps_per_task: 20,
            checkpoint_budget_mb: 50.0,
            perception_endpoint: "http://127.0.0.1:8765".to_string(),
            ollama_endpoint: "http://127.0.0.1:11434".to_string(),
            vision_model: "qwen2.5-vl-7b-int4".to_string(),
        }
    }
}
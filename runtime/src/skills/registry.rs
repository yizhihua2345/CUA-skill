//! IF-S02 `register_skill` 及技能查询：技能注册表（`skill_versions` 表）。
//!
//! 规则（《2-2》§3.2 / 《2-4》§3.1）：
//! - 注册前必须通过 [`validate_skill`]，失败返回字段级错误（INVALID_ARGUMENTS）；
//! - `(skill_id, version)` 主键去重，重复注册返回 DUPLICATE_VERSION；
//! - 注册在单事务内完成；
//! - `checksum` 为 SkillNode JSON 规范串的 SHA-256，复现时校验技能未被篡改。

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::observe::now_iso8601;
use crate::skills::schema::{SkillKind, SkillNode};
use crate::skills::validator::validate_skill;

/// IF-S02 成功回执。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterResult {
    pub skill_id: String,
    pub version: String,
    pub checksum: String,
    pub registered_at: String,
}

/// 技能列表条目（`skill_list` 工具 / 管理查询用）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSummary {
    pub skill_id: String,
    pub name: String,
    pub version: String,
    pub kind: SkillKind,
    pub scenes: Vec<String>,
    pub tags: Vec<String>,
}

/// 技能注册表：持有唯一写连接（SQLite WAL）。
pub struct SkillRegistry {
    conn: Connection,
}

impl SkillRegistry {
    /// 打开磁盘数据库（不存在则创建；自动补建目录）。
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| AppError::internal("create db directory", e))?;
            }
        }
        let conn = Connection::open(path).map_err(|e| AppError::internal("open sqlite", e))?;
        Self::from_conn(conn)
    }

    /// 内存数据库（单元测试 / 冒烟用）。
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory().map_err(|e| AppError::internal("open sqlite :memory:", e))?;
        Self::from_conn(conn)
    }

    fn from_conn(conn: Connection) -> AppResult<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| AppError::internal("set pragma foreign_keys", e))?;
        let _ = conn.execute_batch("PRAGMA journal_mode = WAL;");
        Ok(Self { conn })
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// 执行 deploy/sql/schema.sql（幂等：CREATE ... IF NOT EXISTS）。
    pub fn init_schema(&self) -> AppResult<()> {
        self.conn
            .execute_batch(include_str!("../../../deploy/sql/schema.sql"))
            .map_err(|e| AppError::internal("init schema", e))
    }

    /// IF-S02：校验 → 摘要 → 单事务写入。重复版本返回 `DUPLICATE_VERSION`。
    pub fn register_skill(&mut self, raw: &Value) -> AppResult<RegisterResult> {
        let node = validate_skill(raw).map_err(|errors| {
            AppError::new(ErrorCode::InvalidArguments, "技能校验失败")
                .with_detail(serde_json::json!({ "errors": errors }))
        })?;

        let definition = serde_json::to_string(raw)
            .map_err(|e| AppError::internal("serialize skill definition", e))?;
        let checksum = sha256_hex(definition.as_bytes());
        let scenes = serde_json::to_string(&node.meta.scenes).unwrap_or_else(|_| "[]".to_string());
        let tags = serde_json::to_string(&node.meta.tags).unwrap_or_else(|_| "[]".to_string());
        let kind_str = kind_to_str(node.kind);
        let registered_at = now_iso8601();

        let tx = self
            .conn
            .transaction()
            .map_err(|e| AppError::internal("begin transaction", e))?;

        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM skill_versions WHERE skill_id = ?1 AND version = ?2",
                params![node.skill_id, node.version],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| AppError::internal("check existing skill", e))?;
        if exists.is_some() {
            return Err(AppError::new(
                ErrorCode::DuplicateVersion,
                format!("技能版本已存在: {}@{}", node.skill_id, node.version),
            ));
        }

        tx.execute(
            "INSERT INTO skill_versions
               (skill_id, version, kind, name, scenes, tags, definition, checksum, registered_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                node.skill_id,
                node.version,
                kind_str,
                node.name,
                scenes,
                tags,
                definition,
                checksum,
                registered_at
            ],
        )
        .map_err(|e| AppError::internal("insert skill_versions", e))?;

        tx.commit().map_err(|e| AppError::internal("commit skill registration", e))?;

        Ok(RegisterResult {
            skill_id: node.skill_id,
            version: node.version,
            checksum,
            registered_at,
        })
    }

    /// 取技能定义：version 为空时取最新注册版本。未找到返回 `Ok(None)`。
    pub fn get_skill(&self, skill_id: &str, version: Option<&str>) -> AppResult<Option<SkillNode>> {
        get_skill_with_conn(&self.conn, skill_id, version)
    }

    /// 列出已注册技能（可按 kind / scene 过滤）。
    pub fn list_skills(
        &self,
        kind: Option<SkillKind>,
        scene: Option<&str>,
    ) -> AppResult<Vec<SkillSummary>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT skill_id, version, kind, name, scenes, tags FROM skill_versions
                 ORDER BY skill_id, version",
            )
            .map_err(|e| AppError::internal("prepare list skills", e))?;

        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })
            .map_err(|e| AppError::internal("query skills", e))?;

        let mut out = Vec::new();
        for row in rows {
            let (skill_id, version, kind_str, name, scenes, tags) =
                row.map_err(|e| AppError::internal("read skill row", e))?;
            let kind_enum = if kind_str == "composite" {
                SkillKind::Composite
            } else {
                SkillKind::Base
            };
            if let Some(k) = kind {
                if kind_enum != k {
                    continue;
                }
            }
            let scenes_vec: Vec<String> = serde_json::from_str(&scenes).unwrap_or_default();
            let tags_vec: Vec<String> = serde_json::from_str(&tags).unwrap_or_default();
            if let Some(sc) = scene {
                if !scenes_vec.iter().any(|s| s == sc) {
                    continue;
                }
            }
            out.push(SkillSummary {
                skill_id,
                name,
                version,
                kind: kind_enum,
                scenes: scenes_vec,
                tags: tags_vec,
            });
        }
        Ok(out)
    }
}

/// 以只读连接查询技能定义（planner / instantiator / MCP server 共用）。
///
/// version 为空时取最新注册版本；未找到返回 `Ok(None)`。
pub fn get_skill_with_conn(
    conn: &Connection,
    skill_id: &str,
    version: Option<&str>,
) -> AppResult<Option<SkillNode>> {
    let row: Option<String> = match version {
        Some(v) => conn
            .query_row(
                "SELECT definition FROM skill_versions WHERE skill_id = ?1 AND version = ?2",
                params![skill_id, v],
                |row| row.get(0),
            )
            .optional(),
        None => conn
            .query_row(
                "SELECT definition FROM skill_versions WHERE skill_id = ?1
                 ORDER BY registered_at DESC, version DESC LIMIT 1",
                params![skill_id],
                |row| row.get(0),
            )
            .optional(),
    }
    .map_err(|e| AppError::internal("query skill_versions", e))?;

    match row {
        None => Ok(None),
        Some(def) => serde_json::from_str::<SkillNode>(&def)
            .map(Some)
            .map_err(|e| AppError::internal("parse stored skill definition", e)),
    }
}

fn kind_to_str(kind: SkillKind) -> &'static str {
    match kind {
        SkillKind::Base => "base",
        SkillKind::Composite => "composite",
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    format!("{digest:x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base_skill(version: &str) -> Value {
        json!({
            "schema_version": "1.0",
            "skill_id": "fs.list_dir",
            "name": "读取目录列表",
            "version": version,
            "kind": "base",
            "params": [{"name": "dir", "type": "path", "required": true}],
            "actions": [{"type": "list_dir", "dir": "$dir"}],
            "meta": {"scenes": ["file_management"], "tags": ["fs"]}
        })
    }

    #[test]
    fn register_then_get_and_list() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        reg.init_schema().unwrap();

        let r = reg.register_skill(&base_skill("1.0.0")).unwrap();
        assert_eq!(r.skill_id, "fs.list_dir");
        assert_eq!(r.checksum.len(), 64);

        let node = reg.get_skill("fs.list_dir", None).unwrap().unwrap();
        assert_eq!(node.version, "1.0.0");

        let listed = reg.list_skills(Some(SkillKind::Base), Some("file_management")).unwrap();
        assert_eq!(listed.len(), 1);
    }

    #[test]
    fn duplicate_version_rejected() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        reg.init_schema().unwrap();
        reg.register_skill(&base_skill("1.0.0")).unwrap();
        let err = reg.register_skill(&base_skill("1.0.0")).unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateVersion);
    }

    #[test]
    fn invalid_skill_rejected_with_field_errors() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        reg.init_schema().unwrap();
        let mut bad = base_skill("1.0.0");
        bad["actions"] = json!([]);
        let err = reg.register_skill(&bad).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArguments);
        assert!(err.detail.is_some());
    }
}
//! IF-S04 `instantiate`：参数绑定 → 可执行计划。
//!
//! 依据《2-2》§3.4：
//! - 入参 `{"skill_id": "file.archive_by_date", "version": "1.0.0", "params": {...}}`；
//! - 出参 `{"plan": {...}, "errors": []}`；
//! - 参数校验失败返回字段级错误（`errors` 非空、`ok=false`）；
//! - 约束：path 型参数必须位于隔离测试目录 `test_dir` 之下（部署时校验，越界拒绝）；
//! - 本函数为纯计算（不触碰文件系统）。

use std::path::{Component, Path};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::AppResult;
use crate::skills::registry::get_skill_with_conn;
use crate::skills::schema::{ParamSpec, ParamType, SkillGraph, SkillKind};
use crate::skills::validator::FieldError;

/// 可执行计划（交给 IF-O03 执行器消费）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPlan {
    pub skill_id: String,
    pub version: String,
    pub kind: SkillKind,
    /// 解析后的完整参数表（含默认值填充）。
    pub params: Map<String, Value>,
    pub graph: Option<SkillGraph>,
    pub actions: Vec<Value>,
}

/// IF-S04 回执。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstantiateResult {
    pub ok: bool,
    pub plan: Option<ExecutionPlan>,
    pub errors: Vec<FieldError>,
}

/// 实例化入口：取技能 → 校验/补全参数 → 产出 ExecutionPlan。
pub fn instantiate(
    conn: &Connection,
    skill_id: &str,
    version: Option<&str>,
    params: &Map<String, Value>,
    test_dir: Option<&Path>,
) -> AppResult<InstantiateResult> {
    let node = match get_skill_with_conn(conn, skill_id, version)? {
        Some(n) => n,
        None => {
            return Ok(InstantiateResult {
                ok: false,
                plan: None,
                errors: vec![FieldError::new(
                    "skill_id",
                    format!("技能不存在: {skill_id}"),
                )],
            })
        }
    };

    let mut errors: Vec<FieldError> = Vec::new();
    let mut resolved: Map<String, Value> = Map::new();

    for spec in &node.params {
        match params.get(&spec.name) {
            Some(v) => {
                validate_param_value(spec, v, test_dir, &mut errors);
                resolved.insert(spec.name.clone(), v.clone());
            }
            None => {
                if let Some(default) = &spec.default {
                    resolved.insert(spec.name.clone(), default.clone());
                } else if spec.required {
                    errors.push(FieldError::new(
                        format!("params.{}", spec.name),
                        "缺少必填参数",
                    ));
                }
            }
        }
    }

    for key in params.keys() {
        if !node.params.iter().any(|p| &p.name == key) {
            errors.push(FieldError::new(format!("params.{key}"), "未声明的参数"));
        }
    }

    if !errors.is_empty() {
        return Ok(InstantiateResult {
            ok: false,
            plan: None,
            errors,
        });
    }

    Ok(InstantiateResult {
        ok: true,
        plan: Some(ExecutionPlan {
            skill_id: node.skill_id.clone(),
            version: node.version.clone(),
            kind: node.kind,
            params: resolved,
            graph: node.graph.clone(),
            actions: node.actions.clone(),
        }),
        errors: Vec::new(),
    })
}

fn validate_param_value(
    spec: &ParamSpec,
    v: &Value,
    test_dir: Option<&Path>,
    errors: &mut Vec<FieldError>,
) {
    let field = format!("params.{}", spec.name);
    match spec.param_type {
        ParamType::String => {
            if !v.is_string() {
                errors.push(FieldError::new(field, "应为字符串"));
            }
        }
        ParamType::Bool => {
            if !v.is_boolean() {
                errors.push(FieldError::new(field, "应为布尔值 true/false"));
            }
        }
        ParamType::Int => match v.as_i64() {
            None => errors.push(FieldError::new(field, "应为整数")),
            Some(n) => {
                if let Some(min) = spec.min {
                    if (n as f64) < min {
                        errors.push(FieldError::new(field.clone(), format!("不得小于 {min}")));
                    }
                }
                if let Some(max) = spec.max {
                    if (n as f64) > max {
                        errors.push(FieldError::new(field, format!("不得大于 {max}")));
                    }
                }
            }
        },
        ParamType::Enum => match v.as_str() {
            Some(s) if spec.options.iter().any(|o| o == s) => {}
            _ => errors.push(FieldError::new(
                field,
                format!("取值必须属于 {:?}", spec.options),
            )),
        },
        ParamType::Path => match v.as_str() {
            None => errors.push(FieldError::new(field, "应为路径字符串")),
            Some(s) => {
                let p = Path::new(s);
                if p.components()
                    .any(|c| matches!(c, Component::ParentDir))
                {
                    errors.push(FieldError::new(field.clone(), "路径不得包含 ..（防路径穿越）"));
                }
                if let Some(td) = test_dir {
                    if !p.starts_with(td) {
                        errors.push(FieldError::new(
                            field,
                            format!("路径越界：必须位于隔离测试目录 {} 之下", td.display()),
                        ));
                    }
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::registry::SkillRegistry;
    use serde_json::json;

    fn register(reg: &mut SkillRegistry) {
        reg.init_schema().unwrap();
        reg.register_skill(&json!({
            "schema_version": "1.0",
            "skill_id": "fs.list_dir",
            "name": "读取目录列表",
            "version": "1.0.0",
            "kind": "base",
            "params": [
                {"name": "dir", "type": "path", "required": true},
                {"name": "depth", "type": "int", "required": false, "default": 1, "min": 1, "max": 5}
            ],
            "actions": [{"type": "list_dir", "dir": "$dir", "depth": "$depth"}]
        }))
        .unwrap();
    }

    #[test]
    fn binds_defaults_and_ok() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        register(&mut reg);
        let params = json!({"dir": "sandbox/downloads"}).as_object().unwrap().clone();
        let r = instantiate(reg.conn(), "fs.list_dir", None, &params, Some(Path::new("sandbox"))).unwrap();
        assert!(r.ok);
        let plan = r.plan.unwrap();
        assert_eq!(plan.params["depth"], json!(1));
    }

    #[test]
    fn missing_required_is_field_error() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        register(&mut reg);
        let params = Map::new();
        let r = instantiate(reg.conn(), "fs.list_dir", None, &params, None).unwrap();
        assert!(!r.ok);
        assert!(r.errors.iter().any(|e| e.field == "params.dir"));
    }

    #[test]
    fn path_outside_test_dir_rejected() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        register(&mut reg);
        let params = json!({"dir": "C:/Windows/System32"}).as_object().unwrap().clone();
        let r = instantiate(reg.conn(), "fs.list_dir", None, &params, Some(Path::new("sandbox"))).unwrap();
        assert!(!r.ok);
        assert!(r.errors.iter().any(|e| e.message.contains("路径越界")));
    }

    #[test]
    fn parent_dir_component_rejected() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        register(&mut reg);
        let params = json!({"dir": "sandbox/../secret"}).as_object().unwrap().clone();
        let r = instantiate(reg.conn(), "fs.list_dir", None, &params, None).unwrap();
        assert!(!r.ok);
    }
}
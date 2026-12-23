//! IF-S01 `validate_skill`：技能 JSON 合法性校验（字段级错误定位）。
//!
//! 入口：`validate_skill(&Value) -> Result<SkillNode, Vec<FieldError>>`
//! 校验项：
//! 1. 根结构可反序列化为 [`SkillNode`]（schema_version / skill_id / name / version / kind 必填）；
//! 2. 语义化版本、skill_id 命名规范；
//! 3. 参数约束：名字唯一、enum 必带 options、int 的 min ≤ max、default 类型匹配；
//! 4. `$param` 引用必须指向已声明参数；
//! 5. `base`：actions 非空且每项为带 `type` 的对象；
//! 6. `composite`：graph ≥ 2 节点、边端点存在、≥ 2 个检查点（`before:<node_id>` 合法）。

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::schema::{ParamType, SkillKind, SkillNode};

/// 字段级错误（与 IF-S01 出参一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

impl FieldError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

/// 校验入口：Ok 返回规范化 SkillNode，Err 返回字段级错误列表。
pub fn validate_skill(value: &Value) -> Result<SkillNode, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    // 1) 根结构 / 必填字段
    let node: SkillNode = match serde_json::from_value::<SkillNode>(value.clone()) {
        Ok(n) => n,
        Err(e) => {
            errors.push(FieldError::new("<root>", format!("SkillNode 结构解析失败: {e}")));
            return Err(errors);
        }
    };

    if node.schema_version.trim().is_empty() {
        errors.push(FieldError::new("schema_version", "schema_version 不能为空"));
    }
    if node.skill_id.trim().is_empty() {
        errors.push(FieldError::new("skill_id", "skill_id 不能为空"));
    } else if !is_valid_skill_id(&node.skill_id) {
        errors.push(FieldError::new(
            "skill_id",
            "skill_id 须为小写字母/数字/点/下划线（建议 `命名空间.名称`，如 fs.list_dir）",
        ));
    }
    if node.name.trim().is_empty() {
        errors.push(FieldError::new("name", "name 不能为空"));
    }
    if !is_semver(&node.version) {
        errors.push(FieldError::new("version", "version 须为语义化版本 x.y.z"));
    }

    // 2) 参数声明
    let mut param_names: HashSet<String> = HashSet::new();
    for (i, p) in node.params.iter().enumerate() {
        let prefix = format!("params[{i}]");
        if p.name.trim().is_empty() {
            errors.push(FieldError::new(format!("{prefix}.name"), "参数名不能为空"));
            continue;
        }
        if !is_ident(&p.name) {
            errors.push(FieldError::new(
                format!("{prefix}.name"),
                "参数名须为字母/数字/下划线（供 $name 引用）",
            ));
        }
        if !param_names.insert(p.name.clone()) {
            errors.push(FieldError::new(format!("{prefix}.name"), format!("参数名重复: {}", p.name)));
        }
        match p.param_type {
            ParamType::Enum => {
                if p.options.is_empty() {
                    errors.push(FieldError::new(format!("{prefix}.options"), "enum 参数必须给出非空 options"));
                }
            }
            ParamType::Int => {
                if let (Some(min), Some(max)) = (p.min, p.max) {
                    if min > max {
                        errors.push(FieldError::new(format!("{prefix}.min"), "min 不得大于 max"));
                    }
                }
            }
            _ => {}
        }
        if let Some(default) = &p.default {
            if !value_matches_type(default, p.param_type, &p.options) {
                errors.push(FieldError::new(
                    format!("{prefix}.default"),
                    format!("default 与参数类型 {:?} 不匹配", p.param_type),
                ));
            }
        }
        if p.required && p.default.is_some() {
            errors.push(FieldError::new(
                format!("{prefix}.required"),
                "required 参数不应同时声明 default（语义冲突）",
            ));
        }
    }

    // 3) $param 引用校验
    check_references(&node, &param_names, &mut errors);

    // 4) 按 kind 分支
    match node.kind {
        SkillKind::Base => {
            if node.actions.is_empty() {
                errors.push(FieldError::new("actions", "基础技能必须提供非空 actions 动作序列"));
            }
            for (i, a) in node.actions.iter().enumerate() {
                match a.get("type").and_then(Value::as_str) {
                    Some(t) if !t.is_empty() => {}
                    _ => errors.push(FieldError::new(
                        format!("actions[{i}].type"),
                        "动作必须为带 `type` 字符串字段的对象",
                    )),
                }
            }
            if node.graph.is_some() {
                errors.push(FieldError::new("graph", "基础技能不应声明 graph"));
            }
        }
        SkillKind::Composite => {
            if !node.actions.is_empty() {
                errors.push(FieldError::new("actions", "复合技能不应声明 actions（应使用 graph）"));
            }
            match &node.graph {
                None => errors.push(FieldError::new("graph", "复合技能必须提供 graph")),
                Some(g) => {
                    if g.nodes.len() < 2 {
                        errors.push(FieldError::new("graph.nodes", "复合技能至少由 2 个节点组成"));
                    }
                    let mut ids: HashSet<&str> = HashSet::new();
                    for (i, n) in g.nodes.iter().enumerate() {
                        if n.id.trim().is_empty() {
                            errors.push(FieldError::new(format!("graph.nodes[{i}].id"), "节点 id 不能为空"));
                        } else if !ids.insert(n.id.as_str()) {
                            errors.push(FieldError::new(format!("graph.nodes[{i}].id"), format!("节点 id 重复: {}", n.id)));
                        }
                        if n.skill.trim().is_empty() {
                            errors.push(FieldError::new(format!("graph.nodes[{i}].skill"), "节点必须引用一个 skill"));
                        }
                    }
                    for (i, e) in g.edges.iter().enumerate() {
                        if !ids.contains(e.from.as_str()) {
                            errors.push(FieldError::new(format!("graph.edges[{i}].from"), format!("边起点不存在: {}", e.from)));
                        }
                        if !ids.contains(e.to.as_str()) {
                            errors.push(FieldError::new(format!("graph.edges[{i}].to"), format!("边终点不存在: {}", e.to)));
                        }
                        if e.from == e.to {
                            errors.push(FieldError::new(format!("graph.edges[{i}]"), "不允许自环边"));
                        }
                    }
                    if g.checkpoints.len() < 2 {
                        errors.push(FieldError::new(
                            "graph.checkpoints",
                            "复合技能至少声明 2 个检查点（首节点前与关键写操作前）",
                        ));
                    }
                    for (i, cp) in g.checkpoints.iter().enumerate() {
                        let target = cp.strip_prefix("before:").unwrap_or("");
                        if target.is_empty() {
                            errors.push(FieldError::new(
                                format!("graph.checkpoints[{i}]"),
                                "检查点声明格式须为 before:<node_id>",
                            ));
                        } else if !ids.contains(target) {
                            errors.push(FieldError::new(
                                format!("graph.checkpoints[{i}]"),
                                format!("检查点引用的节点不存在: {target}"),
                            ));
                        }
                    }
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(node)
    } else {
        Err(errors)
    }
}

/// 循环/分组上下文里的隐式局部变量（由上一节点产物提供，不属于技能参数）。
/// 例如 §3.1 样例中的 `$date`（分组键）与 `$item.path`（当前循环项）。
const LOOP_LOCALS: [&str; 4] = ["item", "date", "group", "index"];

fn is_loop_local(name: &str) -> bool {
    LOOP_LOCALS.contains(&name)
}

/// 扫描节点参数与 actions 中的 `$param` 引用，确认均已在 params 中声明（或为循环局部变量）。
fn check_references(node: &SkillNode, params: &HashSet<String>, errors: &mut Vec<FieldError>) {
    let mut refs: BTreeSet<String> = BTreeSet::new();
    if let Some(g) = &node.graph {
        for n in &g.nodes {
            for (k, v) in &n.params {
                let mut found = Vec::new();
                scan_refs(v, &mut found);
                for name in found {
                    if !params.contains(&name) && !is_loop_local(&name) {
                        refs.insert(format!("graph.nodes[{}].params.{k}: ${name}", n.id));
                    }
                }
            }
        }
    }
    for (i, a) in node.actions.iter().enumerate() {
        let mut found = Vec::new();
        scan_refs(a, &mut found);
        for name in found {
            if !params.contains(&name) && !is_loop_local(&name) {
                refs.insert(format!("actions[{i}]: ${name}"));
            }
        }
    }
    for r in refs {
        errors.push(FieldError::new(r.split(':').next().unwrap_or("<ref>").to_string(), format!("引用了未声明的参数（{r}）")));
    }
}

/// 递归扫描 JSON 字符串里的 `$name` 占位符（name 为 [A-Za-z0-9_]）。
pub fn scan_refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => scan_refs_in_str(s, out),
        Value::Array(items) => items.iter().for_each(|v| scan_refs(v, out)),
        Value::Object(map) => map.values().for_each(|v| scan_refs(v, out)),
        _ => {}
    }
}

fn scan_refs_in_str(s: &str, out: &mut Vec<String>) {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            if end > start {
                out.push(s[start..end].to_string());
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
}

fn is_valid_skill_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
}

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_semver(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn value_matches_type(v: &Value, t: ParamType, options: &[String]) -> bool {
    match t {
        ParamType::Path | ParamType::String => v.is_string(),
        ParamType::Bool => v.is_boolean(),
        ParamType::Int => v.is_i64() || v.is_u64(),
        ParamType::Enum => v.as_str().map(|s| options.iter().any(|o| o == s)).unwrap_or(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn minimal_base() -> Value {
        json!({
            "schema_version": "1.0",
            "skill_id": "fs.list_dir",
            "name": "读取目录列表",
            "version": "1.0.0",
            "kind": "base",
            "params": [{"name": "dir", "type": "path", "required": true}],
            "actions": [{"type": "list_dir", "dir": "$dir"}]
        })
    }

    #[test]
    fn valid_base_passes() {
        let node = validate_skill(&minimal_base()).expect("base skill should validate");
        assert_eq!(node.skill_id, "fs.list_dir");
        assert_eq!(node.kind, SkillKind::Base);
    }

    #[test]
    fn duplicate_param_reported() {
        let mut v = minimal_base();
        v["params"] = json!([
            {"name": "dir", "type": "path", "required": true},
            {"name": "dir", "type": "string"}
        ]);
        let errs = validate_skill(&v).unwrap_err();
        assert!(errs.iter().any(|e| e.field == "params[1].name"));
    }

    #[test]
    fn undefined_reference_reported() {
        let mut v = minimal_base();
        v["actions"] = json!([{"type": "list_dir", "dir": "$nope"}]);
        let errs = validate_skill(&v).unwrap_err();
        assert!(errs.iter().any(|e| e.message.contains("$nope")));
    }

    #[test]
    fn composite_requires_two_checkpoints() {
        let v = json!({
            "schema_version": "1.0",
            "skill_id": "file.demo",
            "name": "演示复合技能",
            "version": "1.0.0",
            "kind": "composite",
            "graph": {
                "nodes": [
                    {"id": "n1", "skill": "fs.list_dir", "params": {}},
                    {"id": "n2", "skill": "fs.move_file", "params": {}}
                ],
                "edges": [{"from": "n1", "to": "n2"}],
                "checkpoints": ["before:n1"]
            }
        });
        let errs = validate_skill(&v).unwrap_err();
        assert!(errs.iter().any(|e| e.field == "graph.checkpoints"));
    }

    #[test]
    fn scan_refs_handles_embedded_placeholders() {
        let mut out = Vec::new();
        scan_refs(&json!("$target_dir/$date"), &mut out);
        assert_eq!(out, vec!["target_dir".to_string(), "date".to_string()]);
    }

    #[test]
    fn loop_local_references_are_allowed() {
        // 对齐《2-2》§3.1 样例：$date 与 $item.path 来自循环/分组上下文，不应报未声明参数
        let v = json!({
            "schema_version": "1.0",
            "skill_id": "file.demo",
            "name": "循环变量样例",
            "version": "1.0.0",
            "kind": "composite",
            "params": [{"name": "target_dir", "type": "path", "required": true}],
            "graph": {
                "nodes": [
                    {"id": "n1", "skill": "fs.list_dir", "params": {"dir": "$target_dir"}},
                    {"id": "n2", "skill": "fs.ensure_dir", "params": {"path": "$target_dir/$date"}},
                    {"id": "n3", "skill": "fs.move_file", "params": {"src": "$item.path", "dst": "$target_dir/$date/"}}
                ],
                "edges": [{"from": "n1", "to": "n2"}, {"from": "n2", "to": "n3", "loop": true}],
                "checkpoints": ["before:n2", "before:n3"]
            }
        });
        let node = validate_skill(&v).expect("循环局部变量 $date / $item.path 应被允许");
        assert_eq!(node.skill_id, "file.demo");
    }
}
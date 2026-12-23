//! 8 个 MCP 工具定义（《2-2》§8.2；IF-M02 `tools/list`）。
//!
//! | 工具            | 说明                                             |
//! |-----------------|--------------------------------------------------|
//! | click           | 点击元素（UIA 定位优先，视觉/坐标兜底）           |
//! | type_text       | 向当前焦点或指定元素输入文本                     |
//! | launch_app      | 启动应用并等待主窗口就绪                         |
//! | read_tree       | 读取窗口的 UIA 树（可调深度，默认 6）             |
//! | capture_screen  | 截屏（全屏或指定区域）                           |
//! | organize_folder | 按修改时间把源目录文件归档到目标目录（复合技能）  |
//! | skill_list      | 列出已注册技能（可按 scene / kind 过滤）          |
//! | skill_run       | 执行指定技能（skill_id + version + params）      |
//!
//! 工具名与 inputSchema 为 MCP 对外契约，改名/改结构属破坏性变更。

use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// 8 个工具名（顺序与《2-2》§8.2 一致）。
pub const TOOL_NAMES: [&str; 8] = [
    "click",
    "type_text",
    "launch_app",
    "read_tree",
    "capture_screen",
    "organize_folder",
    "skill_list",
    "skill_run",
];

pub fn tool_defs() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "click",
            description: "点击界面元素。定位优先级：UIA 语义（name/control_type）→ 视觉描述 → 坐标 bbox。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "target": {
                        "type": "object",
                        "description": "定位目标：语义属性或视觉描述/坐标",
                        "properties": {
                            "name": {"type": "string", "description": "控件 Name"},
                            "control_type": {"type": "string", "description": "控件类型，如 Button/Edit"},
                            "description": {"type": "string", "description": "视觉描述（兜底用）"},
                            "bbox": {"type": "array", "items": {"type": "number"}, "minItems": 4, "maxItems": 4}
                        }
                    },
                    "strategy": {
                        "type": "string",
                        "enum": ["uia_first", "vision", "coordinate"],
                        "default": "uia_first"
                    }
                },
                "required": ["target"]
            }),
        },
        ToolDef {
            name: "type_text",
            description: "向当前焦点或指定目标元素输入文本。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "target": {"type": "object", "description": "可选：先点击的目标元素"},
                    "text": {"type": "string", "description": "要输入的文本"},
                    "replace": {"type": "boolean", "default": false, "description": "true 时先全选再替换"}
                },
                "required": ["text"]
            }),
        },
        ToolDef {
            name: "launch_app",
            description: "启动应用并等待其主窗口就绪。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "app_name": {"type": "string", "description": "应用名或可执行文件名（如 notepad）"},
                    "wait_ready_s": {"type": "integer", "minimum": 1, "maximum": 60, "default": 10}
                },
                "required": ["app_name"]
            }),
        },
        ToolDef {
            name: "read_tree",
            description: "读取窗口的 UIA 无障碍树（含 name/control_type/bbox）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "window": {
                        "type": "object",
                        "description": "目标窗口：hwnd 或标题",
                        "properties": {
                            "hwnd": {"type": "integer"},
                            "title": {"type": "string"}
                        }
                    },
                    "max_depth": {"type": "integer", "minimum": 1, "maximum": 12, "default": 6}
                }
            }),
        },
        ToolDef {
            name: "capture_screen",
            description: "截取屏幕图像（全屏或指定区域），返回截图文件路径。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "region": {
                        "description": "`full` 或 {x, y, width, height} 区域对象",
                        "oneOf": [
                            {"type": "string", "enum": ["full"]},
                            {
                                "type": "object",
                                "properties": {
                                    "x": {"type": "integer"},
                                    "y": {"type": "integer"},
                                    "width": {"type": "integer"},
                                    "height": {"type": "integer"}
                                },
                                "required": ["x", "y", "width", "height"]
                            }
                        ]
                    }
                }
            }),
        },
        ToolDef {
            name: "organize_folder",
            description: "按文件修改时间（或创建时间）把源目录中的文件归档到目标目录（file.archive_by_date 复合技能入口）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "source_dir": {"type": "string", "description": "源目录（必须位于隔离测试目录下）"},
                    "target_dir": {"type": "string", "description": "目标根目录（必须位于隔离测试目录下）"},
                    "date_field": {"type": "string", "enum": ["modified", "created"], "default": "modified"}
                },
                "required": ["source_dir", "target_dir"]
            }),
        },
        ToolDef {
            name: "skill_list",
            description: "列出已注册技能（可按场景/类型过滤）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "scene": {"type": "string", "enum": ["file_management", "office_doc"]},
                    "kind": {"type": "string", "enum": ["base", "composite"]}
                }
            }),
        },
        ToolDef {
            name: "skill_run",
            description: "执行指定技能（复合技能走技能图编排）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "skill_id": {"type": "string"},
                    "version": {"type": "string", "description": "省略时取最新版本"},
                    "params": {"type": "object", "description": "技能参数表"}
                },
                "required": ["skill_id"]
            }),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_tools_with_matching_names() {
        let defs = tool_defs();
        assert_eq!(defs.len(), 8);
        let names: Vec<&str> = defs.iter().map(|t| t.name).collect();
        assert_eq!(names, TOOL_NAMES.to_vec());
    }

    #[test]
    fn each_tool_has_object_schema() {
        for t in tool_defs() {
            assert_eq!(t.input_schema["type"], "object", "tool {} schema type", t.name);
            assert!(t.input_schema.get("properties").is_some(), "tool {} 缺少 properties", t.name);
        }
    }
}
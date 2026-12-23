//! 4 个 MCP 资源（《2-2》§8.3；IF-M03 `resources/list` / `resources/read`）。
//!
//! | URI                          | 内容                               |
//! |------------------------------|------------------------------------|
//! | cuaskill://skills            | 技能库清单（id/版本/类型/场景）     |
//! | cuaskill://tasksets          | 任务集版本与冻结状态               |
//! | cuaskill://eval/latest       | 最近一轮评测指标快照               |
//! | cuaskill://failures/recent   | 最近失败样本包索引                 |

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ResourceDef {
    pub uri: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    #[serde(rename = "mimeType")]
    pub mime_type: &'static str,
}

pub const RESOURCE_URIS: [&str; 4] = [
    "cuaskill://skills",
    "cuaskill://tasksets",
    "cuaskill://eval/latest",
    "cuaskill://failures/recent",
];

pub fn resource_defs() -> Vec<ResourceDef> {
    vec![
        ResourceDef {
            uri: "cuaskill://skills",
            name: "技能库",
            description: "已注册技能清单（skill_id、版本、类型、场景、校验和）",
            mime_type: "application/json",
        },
        ResourceDef {
            uri: "cuaskill://tasksets",
            name: "任务集",
            description: "任务集版本清单与冻结状态",
            mime_type: "application/json",
        },
        ResourceDef {
            uri: "cuaskill://eval/latest",
            name: "最新评测",
            description: "最近一轮评测指标快照（含分子/分母原始计数）",
            mime_type: "application/json",
        },
        ResourceDef {
            uri: "cuaskill://failures/recent",
            name: "最近失败样本",
            description: "最近失败样本包索引（截图、树快照、trace 路径）",
            mime_type: "application/json",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_resources_with_matching_uris() {
        let defs = resource_defs();
        assert_eq!(defs.len(), 4);
        let uris: Vec<&str> = defs.iter().map(|r| r.uri).collect();
        assert_eq!(uris, RESOURCE_URIS.to_vec());
    }
}
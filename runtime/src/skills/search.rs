//! IF-S03 `search`：技能检索（关键词 + 向量混合，返回 top_k）。
//!
//! 依据《2-2》§3.3：
//! - 入参 `{"query": "把下载目录按日期归档", "top_k": 3}`；
//! - 出参 `{"results": [{"skill_id": "file.archive_by_date", "name": "...", "version": "1.0.0", "kind": "composite", "score": 0.91}]}`；
//! - 检索面无结果时返回空数组（不报错）；
//! - 性能目标：检索延迟低于 200ms（《2-2》§3.3 约定）。
//!
//! 骨架实现：关键词打分（名称/标签/场景/描述），向量分支预留：
//! `embeddings` 表（BLOB float32）+ [`cosine_similarity`]，接入嵌入模型后开启。

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::skills::schema::SkillKind;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub skill_id: String,
    pub name: String,
    pub version: String,
    pub kind: SkillKind,
    pub score: f32,
}

/// 混合检索入口。
///
/// 打分 = 0.7 × 关键词分 + 0.3 × 向量分（向量不可用时仅用关键词分）。
pub fn search(conn: &Connection, query: &str, top_k: usize) -> AppResult<Vec<SearchHit>> {
    let query = query.trim();
    if query.is_empty() || top_k == 0 {
        return Ok(Vec::new());
    }

    let mut stmt = conn
        .prepare(
            "SELECT skill_id, name, version, kind, scenes, tags, definition
             FROM skill_versions
             ORDER BY registered_at DESC",
        )
        .map_err(|e| AppError::internal("prepare skill search", e))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })
        .map_err(|e| AppError::internal("query skill search", e))?;

    let tokens = tokenize(query);
    let query_lower = query.to_lowercase();
    let mut hits: Vec<SearchHit> = Vec::new();

    for row in rows {
        let (skill_id, name, version, kind_str, scenes, tags, definition) =
            row.map_err(|e| AppError::internal("read skill search row", e))?;
        let kind = if kind_str == "composite" {
            SkillKind::Composite
        } else {
            SkillKind::Base
        };

        let haystack = format!("{skill_id} {name} {scenes} {tags} {definition}").to_lowercase();
        let mut matches = 0usize;
        for t in &tokens {
            if haystack.contains(t) {
                matches += 1;
            }
        }
        let mut score = if tokens.is_empty() {
            0.0
        } else {
            matches as f32 / tokens.len() as f32
        };
        // 整句子串命中加权
        if haystack.contains(&query_lower) {
            score = (score + 0.3).min(1.0);
        }
        // 同名/同 id 加权
        if skill_id.to_lowercase().contains(&query_lower) || name.to_lowercase().contains(&query_lower) {
            score = (score + 0.2).min(1.0);
        }

        if score > 0.0 {
            hits.push(SearchHit {
                skill_id,
                name,
                version,
                kind,
                score,
            });
        }
    }

    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.skill_id.cmp(&b.skill_id))
    });
    hits.truncate(top_k);
    Ok(hits)
}

/// 简单分词：按空白与标点切分，英文转小写；中文段保留整段并补充 2-gram
/// （如「列出目录」→「列出」「出目」「目录」），让词序不同的中文表述也能相互命中。
fn tokenize(query: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for seg in query.split(|c: char| {
        c.is_whitespace() || matches!(c, ',' | '，' | '。' | '、' | ';' | '；' | ':' | '：')
    }) {
        if seg.is_empty() {
            continue;
        }
        let seg = seg.to_lowercase();
        push_unique(&mut out, seg.clone());
        // 连续 CJK 片段拆 2-gram（单字、整段之外再补一层模糊匹配）
        let mut run: Vec<char> = Vec::new();
        for ch in seg.chars() {
            if is_cjk(ch) {
                run.push(ch);
            } else {
                push_bigrams(&run, &mut out);
                run.clear();
            }
        }
        push_bigrams(&run, &mut out);
    }
    out
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF | 0x20000..=0x2EBEF
    )
}

fn push_bigrams(run: &[char], out: &mut Vec<String>) {
    if run.len() < 2 {
        return;
    }
    for w in run.windows(2) {
        push_unique(out, w.iter().collect());
    }
}

fn push_unique(out: &mut Vec<String>, s: String) {
    if !out.contains(&s) {
        out.push(s);
    }
}

/// 余弦相似度（embeddings 表 float32 BLOB 解码后使用）。
///
/// TODO(S1): 接入嵌入模型后，将技能/任务向量写入 embeddings 表并在此计算。
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

/// 把 float32 向量编码为 embeddings.vector 的 BLOB 字节。
pub fn encode_f32_blob(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for f in v {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out
}

/// 解码 embeddings.vector BLOB。
pub fn decode_f32_blob(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::registry::SkillRegistry;
    use serde_json::json;

    fn sample(id: &str, name: &str, tags: &[&str]) -> serde_json::Value {
        json!({
            "schema_version": "1.0",
            "skill_id": id,
            "name": name,
            "version": "1.0.0",
            "kind": "base",
            "params": [{"name": "dir", "type": "path", "required": true}],
            "actions": [{"type": "noop", "dir": "$dir"}],
            "meta": {"scenes": ["file_management"], "tags": tags}
        })
    }

    #[test]
    fn keyword_search_ranks_relevant_first() {
        let mut reg = SkillRegistry::open_in_memory().unwrap();
        reg.init_schema().unwrap();
        reg.register_skill(&sample("fs.list_dir", "读取目录列表", &["fs", "dir"])).unwrap();
        reg.register_skill(&sample("app.launch", "启动应用", &["app"])).unwrap();

        let hits = search(reg.conn(), "列出目录", 3).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].skill_id, "fs.list_dir");
    }

    #[test]
    fn empty_query_returns_empty() {
        let reg = SkillRegistry::open_in_memory().unwrap();
        reg.init_schema().unwrap();
        assert!(search(reg.conn(), "   ", 3).unwrap().is_empty());
    }

    #[test]
    fn blob_roundtrip() {
        let v = vec![0.5f32, -1.0, 0.25];
        let blob = encode_f32_blob(&v);
        assert_eq!(decode_f32_blob(&blob), v);
        assert!((cosine_similarity(&v, &v) - 1.0).abs() < 1e-6);
    }
}
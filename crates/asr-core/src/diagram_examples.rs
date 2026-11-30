//! Local examples learned only from successfully exported diagrams.

use std::{collections::BTreeSet, fs, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::output::save_atomic;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramExample {
    pub id: String,
    pub domain: String,
    pub transcript: String,
    pub initial: Value,
    pub final_diagram: Value,
    pub exports: Vec<String>,
}

pub fn load(path: &Path) -> Vec<DiagramExample> {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, examples: &[DiagramExample]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(examples).map_err(|e| e.to_string())?;
    save_atomic(path, &bytes).map_err(|e| e.to_string())
}

pub fn update_domain(path: &Path, id: &str, domain: &str) -> Result<(), String> {
    let mut examples = load(path);
    let example = examples
        .iter_mut()
        .find(|example| example.id == id)
        .ok_or_else(|| "không tìm thấy ví dụ sơ đồ".to_owned())?;
    example.domain = domain.trim().to_owned();
    save(path, &examples)
}

pub fn remove(path: &Path, id: &str) -> Result<(), String> {
    let mut examples = load(path);
    examples.retain(|example| example.id != id);
    save(path, &examples)
}

pub fn nearest<'a>(transcript: &str, examples: &'a [DiagramExample]) -> Vec<&'a DiagramExample> {
    let words = keywords(transcript);
    let mut ranked = examples
        .iter()
        .filter_map(|example| {
            let sample = keywords(&example.transcript);
            let common = words.intersection(&sample).count()
                + words.intersection(&keywords(&example.domain)).count() * 2;
            (common > 0).then_some((common, example))
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    ranked
        .into_iter()
        .take(2)
        .map(|(_, example)| example)
        .collect()
}

pub fn exact_match<'a>(
    fingerprint: &str,
    strategy: Option<&str>,
    examples: &'a [DiagramExample],
) -> Option<&'a DiagramExample> {
    examples.iter().find(|example| {
        example
            .initial
            .get("transcriptHash")
            .and_then(Value::as_str)
            == Some(fingerprint)
            && (strategy.map_or(true, |s| s == "auto")
                || example
                    .final_diagram
                    .get("strategy")
                    .and_then(Value::as_str)
                    == strategy)
    })
}

fn keywords(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_returns_only_keyword_matches_in_relevance_order() {
        let make = |id: &str, transcript: &str, domain: &str| DiagramExample {
            id: id.into(),
            domain: domain.into(),
            transcript: transcript.into(),
            initial: serde_json::json!({"title": "AI"}),
            final_diagram: serde_json::json!({"title": "đã sửa"}),
            exports: vec!["png".into()],
        };
        let examples = vec![
            make("some", "quy trình duyệt đơn thanh toán", "vận hành"),
            make(
                "near",
                "quy trình thanh toán đơn hàng và duyệt",
                "thanh toán",
            ),
            make("none", "phân tích hệ thống lưu trữ dữ liệu", "phân tích"),
        ];
        let nearest = nearest("quy trình duyệt thanh toán", &examples);
        assert_eq!(
            nearest.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["near", "some"]
        );
    }

    #[test]
    fn examples_persist_and_support_domain_edits_and_deletion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("examples.json");
        let example = DiagramExample {
            id: "one".into(),
            domain: "cũ".into(),
            transcript: "nội dung".into(),
            initial: serde_json::json!({}),
            final_diagram: serde_json::json!({}),
            exports: vec!["png".into()],
        };
        save(&path, &[example]).unwrap();
        update_domain(&path, "one", "mới").unwrap();
        assert_eq!(load(&path)[0].domain, "mới");
        remove(&path, "one").unwrap();
        assert!(load(&path).is_empty());
    }

    #[test]
    fn exact_fingerprint_reuses_matching_strategy_example() {
        let example = DiagramExample {
            id: "one".into(),
            domain: "payments".into(),
            transcript: "meeting".into(),
            initial: serde_json::json!({"transcriptHash": "abc"}),
            final_diagram: serde_json::json!({"strategy": "flowchart"}),
            exports: vec!["png".into()],
        };
        assert!(exact_match("abc", Some("flowchart"), &[example.clone()]).is_some());
        assert!(exact_match("other", Some("flowchart"), &[example.clone()]).is_none());
        assert!(exact_match("abc", Some("sequence"), &[example]).is_none());
    }
}

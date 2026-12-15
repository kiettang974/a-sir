//! Benchmark-driven capabilities from `AI/docs/anarlog-feature-benchmark.md`:
//! - Vietnamese diacritic-insensitive full-text search across all jobs
//! - Personal timestamped bookmarks (persisted)
//! - Speaker label rename (single line or Apply to all)
//! - Local OpenAI-compatible LLM (Ollama / LM Studio / vLLM)
//! - 5 output modes (Meeting, Lecture, Workshop, Interview, SelfNote) + output language
//! - Grounded Q&A chat with `[MM:SS]` citations
//! - Project-wide Action Items dashboard & Activity Insights
//! - Workspace Backup & Restore with manifest

use std::collections::BTreeMap;
use std::path::Path;

use asr_core::ai::{HttpClient, Provider};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::backend::{Backend, job_display_name, strip_html_tags};

// ── 1. Vietnamese diacritic folding & full-text search ───────────────────────

pub fn fold_vi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ấ' | 'ầ'
            | 'ẩ' | 'ẫ' | 'ậ' | 'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ'
            | 'Ặ' | 'Â' | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' => 'a',
            'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' | 'É' | 'È' | 'Ẻ'
            | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ế' | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' => 'e',
            'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' | 'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' => 'i',
            'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ớ' | 'ờ'
            | 'ở' | 'ỡ' | 'ợ' | 'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ố' | 'Ồ' | 'Ổ' | 'Ỗ'
            | 'Ộ' | 'Ơ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' => 'o',
            'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' | 'Ú' | 'Ù' | 'Ủ'
            | 'Ũ' | 'Ụ' | 'Ư' | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' => 'u',
            'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' | 'Ý' | 'Ỳ' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'y',
            'đ' | 'Đ' => 'd',
            c => {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
                continue;
            }
        };
        out.push(mapped);
    }
    out
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub job_id: u64,
    pub job_title: String,
    pub source_kind: &'static str,
    pub timestamp: Option<String>,
    pub seconds: f64,
    pub snippet: String,
}

fn parse_ts_secs(raw: &str) -> f64 {
    let parts: Vec<f64> = raw
        .trim()
        .split(':')
        .filter_map(|p| p.trim().parse::<f64>().ok())
        .collect();
    match parts.as_slice() {
        [h, m, s] => h * 3600.0 + m * 60.0 + s,
        [m, s] => m * 60.0 + s,
        [s] => *s,
        _ => 0.0,
    }
}

pub fn search_all_jobs(
    backend: &Backend,
    jobs: &[asr_core::Job],
    bookmarks: &BTreeMap<u64, Vec<Bookmark>>,
    query: &str,
) -> Vec<SearchHit> {
    let needle = fold_vi(query.trim());
    if needle.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for job in jobs {
        let title = job_display_name(job);
        if let Some(bms) = bookmarks.get(&job.id) {
            for bm in bms {
                if fold_vi(&bm.note).contains(&needle) || fold_vi(&bm.excerpt).contains(&needle) {
                    hits.push(SearchHit {
                        job_id: job.id,
                        job_title: title.clone(),
                        source_kind: "Dấu trang",
                        timestamp: Some(bm.timestamp.clone()),
                        seconds: bm.seconds,
                        snippet: if bm.note.is_empty() { bm.excerpt.clone() } else { format!("{} — {}", bm.note, bm.excerpt) },
                    });
                }
            }
        }
        let Ok(tr) = backend.runner.transcript(job.id) else {
            continue;
        };
        if let Ok(raw) = tr.text() {
            for line in asr_core::transcript::lines(&raw) {
                if fold_vi(&line.text).contains(&needle) {
                    let ts = line.start.strip_prefix("00:").unwrap_or(&line.start).to_owned();
                    let secs = parse_ts_secs(&line.start);
                    hits.push(SearchHit {
                        job_id: job.id,
                        job_title: title.clone(),
                        source_kind: "Bản chép",
                        timestamp: if ts.is_empty() { None } else { Some(ts) },
                        seconds: secs,
                        snippet: line.text,
                    });
                    if hits.len() >= 80 {
                        return hits;
                    }
                }
            }
        }
        if let Ok(Some(note)) = tr.note() {
            let summary = note.get("summary").and_then(|v| v.as_str()).unwrap_or("");
            if fold_vi(summary).contains(&needle) {
                hits.push(SearchHit {
                    job_id: job.id,
                    job_title: title.clone(),
                    source_kind: "Biên bản",
                    timestamp: None,
                    seconds: 0.0,
                    snippet: strip_html_tags(summary),
                });
            }
            if let Some(actions) = note.get("actions").and_then(|v| v.as_array()) {
                for a in actions {
                    let t = a.get("task").and_then(|v| v.as_str()).unwrap_or("");
                    if fold_vi(t).contains(&needle) {
                        hits.push(SearchHit {
                            job_id: job.id,
                            job_title: title.clone(),
                            source_kind: "Việc cần làm",
                            timestamp: None,
                            seconds: 0.0,
                            snippet: strip_html_tags(t),
                        });
                    }
                }
            }
        }
    }
    hits
}

// ── 2. Personal Bookmarks ────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bookmark {
    pub timestamp: String,
    pub seconds: f64,
    pub note: String,
    pub excerpt: String,
}

pub fn load_bookmarks(data_dir: &Path) -> BTreeMap<u64, Vec<Bookmark>> {
    let path = data_dir.join("bookmarks.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_bookmarks(data_dir: &Path, map: &BTreeMap<u64, Vec<Bookmark>>) {
    let path = data_dir.join("bookmarks.json");
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(path, json);
    }
}

// ── 3. Speaker label extraction & rename (single or Apply to all) ────────────

#[allow(dead_code)]
pub fn extract_speaker_prefix(line_text: &str) -> (Option<String>, String) {
    let trimmed = line_text.trim();
    if let Some(colon) = trimmed.find(':') {
        let prefix = trimmed[..colon].trim();
        if !prefix.is_empty() && prefix.len() <= 32 && !prefix.contains("http") {
            let rest = trimmed[colon + 1..].trim().to_owned();
            return (Some(prefix.to_owned()), rest);
        }
    }
    (None, trimmed.to_owned())
}

#[allow(dead_code)]
pub fn apply_speaker_rename(
    raw_transcript: &str,
    line_index: usize,
    new_speaker: &str,
    apply_all: bool,
) -> String {
    let new_spk = new_speaker.trim();
    let lines: Vec<&str> = raw_transcript.lines().collect();
    let old_speaker = lines
        .get(line_index)
        .and_then(|l| {
            let (_, body) = asr_core::transcript::split_line(l);
            extract_speaker_prefix(body).0
        });

    let mut out = Vec::with_capacity(lines.len());
    for (idx, line) in lines.iter().enumerate() {
        let (ts, body) = asr_core::transcript::split_line(line);
        let (cur_spk, rest) = extract_speaker_prefix(body);
        let should_change = idx == line_index
            || (apply_all && old_speaker.is_some() && cur_spk == old_speaker);
        if should_change {
            let rebuilt_body = if new_spk.is_empty() {
                rest
            } else {
                format!("{new_spk}: {rest}")
            };
            if let Some((s, e)) = ts {
                out.push(format!("[{s} --> {e}] {rebuilt_body}"));
            } else {
                out.push(rebuilt_body);
            }
        } else {
            out.push((*line).to_owned());
        }
    }
    out.join("\n")
}

// ── 4. Local / Cloud / Hybrid AI Routing ─────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AiRoutingMode {
    #[default]
    Cloud,
    Local,
    Hybrid,
}

impl AiRoutingMode {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            AiRoutingMode::Cloud => "Cloud AI",
            AiRoutingMode::Local => "Local AI",
            AiRoutingMode::Hybrid => "Hybrid (Kết hợp)",
        }
    }
}

pub const DEFAULT_PRIORITY_ORDER: [&str; 4] = ["local", "gemini", "chatgpt", "claude"];

pub fn priority_item_label(id: &str) -> &'static str {
    match id {
        "local" => "Local LLM (Ollama / LM Studio)",
        "gemini" => "Gemini (Cloud)",
        "chatgpt" => "ChatGPT (Cloud)",
        "claude" => "Claude (Cloud)",
        _ => "AI",
    }
}

pub fn priority_id_to_provider(id: &str) -> Option<Provider> {
    match id {
        "gemini" => Some(Provider::Gemini),
        "chatgpt" => Some(Provider::ChatGpt),
        "claude" => Some(Provider::Claude),
        _ => None,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalLlmConfig {
    pub mode: AiRoutingMode,
    pub priority_order: Vec<String>,
    pub enabled: bool,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl Default for LocalLlmConfig {
    fn default() -> Self {
        Self {
            mode: AiRoutingMode::Cloud,
            priority_order: DEFAULT_PRIORITY_ORDER.iter().map(|s| (*s).to_owned()).collect(),
            enabled: false,
            base_url: "http://localhost:11434/v1".into(),
            model: "qwen2.5:7b".into(),
            api_key: "ollama".into(),
        }
    }
}

impl LocalLlmConfig {
    pub fn effective_mode(&self) -> AiRoutingMode {
        if self.mode == AiRoutingMode::Cloud && self.enabled {
            AiRoutingMode::Local
        } else {
            self.mode
        }
    }

    pub fn set_mode(&mut self, mode: AiRoutingMode) {
        self.mode = mode;
        self.enabled = mode == AiRoutingMode::Local;
    }

    pub fn is_local_configured(&self) -> bool {
        !self.base_url.trim().is_empty() && !self.model.trim().is_empty()
    }

    pub fn normalized_priority(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(4);
        for item in &self.priority_order {
            if DEFAULT_PRIORITY_ORDER.contains(&item.as_str()) && !out.contains(item) {
                out.push(item.clone());
            }
        }
        for &d in &DEFAULT_PRIORITY_ORDER {
            if !out.iter().any(|x| x == d) {
                out.push(d.to_owned());
            }
        }
        out
    }

    pub fn move_priority(&mut self, idx: usize, delta: isize) {
        let mut list = self.normalized_priority();
        let target = idx as isize + delta;
        if target >= 0 && (target as usize) < list.len() {
            list.swap(idx, target as usize);
            self.priority_order = list;
        }
    }
}

pub fn load_local_llm(data_dir: &Path) -> LocalLlmConfig {
    let path = data_dir.join("local-llm.json");
    let mut cfg: LocalLlmConfig = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if cfg.mode == AiRoutingMode::Cloud && cfg.enabled {
        cfg.mode = AiRoutingMode::Local;
    }
    cfg.priority_order = cfg.normalized_priority();
    cfg
}

pub fn save_local_llm(data_dir: &Path, cfg: &LocalLlmConfig) {
    let path = data_dir.join("local-llm.json");
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(path, json);
    }
}

/// Builds the ordered list of `(HttpClient, display_label)` to try according to
/// the user's AI Routing mode (`Cloud`, `Local`, or `Hybrid` with custom priority order).
pub fn build_routing_clients(
    backend: &Backend,
    local: &LocalLlmConfig,
    provider_override: Option<Provider>,
) -> Vec<(HttpClient, String)> {
    let mut out: Vec<(HttpClient, String)> = Vec::new();
    let settings = backend.workspace.ai_settings();
    let hints = backend.workspace.key_hints().unwrap_or_default();

    let push_cloud_provider = |out: &mut Vec<(HttpClient, String)>, prov: Provider| {
        if !hints.contains_key(&prov) {
            return;
        }
        let primary_model = settings.model(prov).to_owned();
        let mut models = vec![primary_model.clone()];
        for fb in prov.fallback_models() {
            if *fb != primary_model {
                models.push((*fb).to_owned());
            }
        }
        for model in models {
            if let Ok(client) = backend.workspace.client(prov, Some(&model)) {
                let lbl = format!("{} ({})", prov.label(), model);
                if !out.iter().any(|(_, existing)| existing == &lbl) {
                    out.push((client, lbl));
                }
            }
        }
    };

    let push_local = |out: &mut Vec<(HttpClient, String)>| {
        if local.is_local_configured() {
            let lbl = format!("Local ({})", local.model);
            if !out.iter().any(|(_, existing)| existing == &lbl) {
                let client = HttpClient::openai_compatible(&local.base_url, &local.model, &local.api_key);
                out.push((client, lbl));
            }
        }
    };

    if let Some(prov) = provider_override {
        push_cloud_provider(&mut out, prov);
    }

    match local.effective_mode() {
        AiRoutingMode::Local => {
            push_local(&mut out);
        }
        AiRoutingMode::Cloud => {
            let primary = provider_override.unwrap_or_else(|| backend.active_provider());
            push_cloud_provider(&mut out, primary);
            if settings.auto_fallback {
                for other in Provider::ALL {
                    if other != primary {
                        push_cloud_provider(&mut out, other);
                    }
                }
            }
        }
        AiRoutingMode::Hybrid => {
            for id in local.normalized_priority() {
                if id == "local" {
                    push_local(&mut out);
                } else if let Some(prov) = priority_id_to_provider(&id) {
                    push_cloud_provider(&mut out, prov);
                }
            }
        }
    }

    out
}

#[allow(dead_code)]
pub fn build_active_client(
    backend: &Backend,
    local: &LocalLlmConfig,
    provider_override: Option<Provider>,
) -> Result<(HttpClient, String), String> {
    build_routing_clients(backend, local, provider_override)
        .into_iter()
        .next()
        .ok_or_else(|| {
            match local.effective_mode() {
                AiRoutingMode::Local => "Chưa cấu hình Local LLM (Base URL & tên model) trong Cài đặt → AI.".to_owned(),
                AiRoutingMode::Cloud => "Chưa có API key Cloud AI. Vào Cài đặt → AI để nhập API key.".to_owned(),
                AiRoutingMode::Hybrid => "Chưa cấu hình nguồn AI nào trong chế độ Hybrid. Hãy kiểm tra Local LLM hoặc API key Cloud.".to_owned(),
            }
        })
}

// ── 5. 5 Output Modes (including Workshop) + Output Language ─────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum NoteOutputMode {
    #[default]
    Meeting,
    Lecture,
    Workshop,
    Interview,
    SelfNote,
}

impl NoteOutputMode {
    pub const ALL: [NoteOutputMode; 5] = [
        NoteOutputMode::Meeting,
        NoteOutputMode::Lecture,
        NoteOutputMode::Workshop,
        NoteOutputMode::Interview,
        NoteOutputMode::SelfNote,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NoteOutputMode::Meeting => "Biên bản họp",
            NoteOutputMode::Lecture => "Bài giảng",
            NoteOutputMode::Workshop => "Workshop",
            NoteOutputMode::Interview => "Phỏng vấn",
            NoteOutputMode::SelfNote => "Ghi chú cá nhân",
        }
    }

    pub fn prompt_instructions(self, output_lang: &str) -> String {
        let lang_rule = match output_lang {
            "en" => "Write ALL output fields strictly in natural English.",
            "bilingual" => "Write key headings and decisions in Vietnamese with key technical terms preserved in English (bilingual Vietnamese–English).",
            _ => "Viết toàn bộ kết quả bằng tiếng Việt tự nhiên, giữ nguyên thuật ngữ kỹ thuật phổ biến.",
        };
        let mode_rule = match self {
            NoteOutputMode::Meeting => "Tạo biên bản cuộc họp chuẩn gồm tóm tắt, thảo luận chính, bảng nội dung thống nhất (kèm mốc giờ nếu có), action items (người phụ trách, hạn), và điểm chờ xác nhận.",
            NoteOutputMode::Lecture => "Tạo tài liệu học tập từ bài giảng: tóm tắt mục tiêu bài học, các đề mục & khái niệm cốt lõi kèm ví dụ thực tế trong bảng `rows`, và danh sách câu hỏi ôn tập trong `actions` (ghi rõ tiền tố `[AI soạn]` cho câu hỏi ôn tập để phân biệt với nội dung gốc).",
            NoteOutputMode::Workshop => "Tạo tài liệu Workshop thực hành: tóm tắt chủ đề, các bước hướng dẫn & demo trong `rows` (cột `title` = Bước/Chủ đề, `agreed` = Hướng dẫn & thảo luận, `note` = Mốc giờ/Lưu ý), bài tập thực hành trong `actions` (ghi rõ `[Bài tập]` hoặc `[AI soạn]`), và câu hỏi mở trong `pending`.",
            NoteOutputMode::Interview => "Tạo bản tổng hợp Phỏng vấn: tóm tắt hồ sơ/bối cảnh, các cặp Hỏi – Đáp & trích dẫn nguyên văn trong `rows` (kèm mốc giờ), và câu hỏi cần đào sâu thêm ở vòng tiếp theo trong `pending`.",
            NoteOutputMode::SelfNote => "Tạo Ghi chú cá nhân ngắn gọn: tóm tắt ý cốt lõi, các ý tưởng/ghi nhớ chính trong `discussion` và `rows`, và checklist việc cần nhớ trong `actions`.",
        };
        format!(
            "{mode_rule}\n{lang_rule}\nTrả về JSON hợp lệ với đúng schema: {{\"greeting\":\"...\",\"intro\":\"...\",\"summary\":\"...\",\"discussion\":[\"...\"],\"rows\":[{{\"title\":\"...\",\"agreed\":\"...\",\"note\":\"[MM:SS] ...\"}}],\"actions\":[{{\"task\":\"...\",\"owner\":\"...\",\"due\":\"...\",\"done\":false}}],\"pending\":[{{\"row\":{{\"title\":\"...\",\"agreed\":\"\",\"note\":\"\"}},\"reason\":\"...\"}}]}}. Chỉ trả về JSON thuần, không bọc markdown."
        )
    }
}

pub fn generate_custom_mode_note(
    client: &HttpClient,
    mode: NoteOutputMode,
    output_lang: &str,
    source_text: &str,
    context_notes: &str,
) -> Result<Value, String> {
    let sys = mode.prompt_instructions(output_lang);
    let user = if context_notes.trim().is_empty() {
        format!("Nội dung bản chép:\n{source_text}")
    } else {
        format!("Ngữ cảnh nền (do người dùng cung cấp):\n{context_notes}\n\nNội dung bản chép:\n{source_text}")
    };
    let raw = client.complete_text(&sys, &user).map_err(|e| e.to_string())?;
    let trimmed = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    serde_json::from_str::<Value>(trimmed).map_err(|e| format!("AI trả JSON không hợp lệ: {e}"))
}

// ── 6. Grounded Q&A Chat on a Recording ──────────────────────────────────────

#[derive(Clone, Debug)]
pub struct ChatMessage {
    pub is_user: bool,
    pub sender: String,
    pub content: String,
}

pub fn summarize_diagram_for_chat(diagram: &Value) -> String {
    let mut out = String::new();
    if let Some(t) = diagram.get("title").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("Tiêu đề sơ đồ: {t}\n"));
    }
    if let Some(st) = diagram.get("strategy").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("Loại biểu đồ: {st}\n"));
    }
    if let Some(s) = diagram.get("summary").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("Tóm tắt sơ đồ: {s}\n"));
    }
    if let Some(c) = diagram.get("caption").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("Chú thích: {c}\n"));
    }
    // Extract node labels & attached user notes from veElements / nodes
    fn collect_texts(v: &Value, labels: &mut Vec<String>, notes: &mut Vec<String>) {
        match v {
            Value::Array(arr) => {
                for item in arr {
                    collect_texts(item, labels, notes);
                }
            }
            Value::Object(map) => {
                let t = map.get("t").and_then(|x| x.as_str()).unwrap_or("");
                let id = map.get("id").and_then(|x| x.as_str()).unwrap_or("");
                if t == "note" && id.starts_with("user_note_") {
                    if let Some(txt) = map.get("text").and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                        let target = map.get("to").and_then(|x| x.as_str()).unwrap_or("");
                        notes.push(format!("[{target}] {}", txt.replace('\n', " ")));
                    }
                } else if let Some(txt) = map
                    .get("text")
                    .or_else(|| map.get("label"))
                    .and_then(|x| x.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let clean = txt.replace('\n', " ");
                    if !labels.contains(&clean) {
                        labels.push(clean);
                    }
                }
                for (k, val) in map {
                    if matches!(k.as_str(), "children" | "nodes" | "lanes" | "edges" | "root" | "elements" | "items") {
                        collect_texts(val, labels, notes);
                    }
                }
            }
            _ => {}
        }
    }
    let mut labels = Vec::new();
    let mut user_notes = Vec::new();
    if let Some(ve) = diagram.get("veElements") {
        collect_texts(ve, &mut labels, &mut user_notes);
    }
    if let Some(nodes) = diagram.get("nodes") {
        collect_texts(nodes, &mut labels, &mut user_notes);
    }
    if !labels.is_empty() {
        out.push_str("Các nút/thành phần trong sơ đồ: ");
        out.push_str(&labels.into_iter().take(40).collect::<Vec<_>>().join(" | "));
        out.push('\n');
    }
    if !user_notes.is_empty() {
        out.push_str("Ghi chú người dùng gắn trên sơ đồ:\n");
        for n in user_notes {
            out.push_str(&format!("- {n}\n"));
        }
    }
    if let Some(uncs) = diagram.get("uncertainties").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        out.push_str("Các mục Cần xác nhận trên sơ đồ:\n");
        for (i, u) in uncs.iter().enumerate() {
            let item = u.get("item").and_then(|v| v.as_str()).unwrap_or("");
            let reason = u.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            out.push_str(&format!("- ?{} {}: {}\n", i + 1, item, reason));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
#[derive(Clone, Debug)]
pub enum ChatAppAction {
    CleanTranscript,
    GenerateNote { mode: Option<NoteOutputMode> },
    GenerateDiagram { strategy: Option<String> },
    SyncGlossary,
    AddBookmark { timestamp: String, note: String },
    PlayAudio { timestamp: String, seconds: f64 },
    SwitchTab(String),
    RenameRecording(String),
}

impl ChatAppAction {
    pub fn summary_label(&self) -> String {
        match self {
            ChatAppAction::CleanTranscript => "Chạy Làm sạch AI cho bản ghi".into(),
            ChatAppAction::GenerateNote { mode } => match mode {
                Some(m) => format!("Tạo Biên bản ({})", m.label()),
                None => "Tạo Biên bản AI".into(),
            },
            ChatAppAction::GenerateDiagram { strategy } => match strategy.as_deref() {
                Some(st) if !st.is_empty() && st != "auto" => format!("Tạo Sơ đồ ({st})"),
                _ => "Tạo Sơ đồ AI".into(),
            },
            ChatAppAction::SyncGlossary => "Đồng bộ Từ vựng riêng vào Biên bản".into(),
            ChatAppAction::AddBookmark { timestamp, note } => {
                if note.is_empty() {
                    format!("Đánh dấu mốc ★ {timestamp}")
                } else {
                    format!("Đánh dấu mốc ★ {timestamp} ({note})")
                }
            }
            ChatAppAction::PlayAudio { timestamp, .. } => format!("Phát audio từ {timestamp}"),
            ChatAppAction::SwitchTab(tab) => format!("Chuyển sang tab {tab}"),
            ChatAppAction::RenameRecording(name) => format!("Đổi tên bản ghi thành \"{name}\""),
        }
    }
}

fn parse_mmss_secs(ts: &str) -> f64 {
    let parts: Vec<f64> = ts.trim().split(':').filter_map(|p| p.parse::<f64>().ok()).collect();
    match parts.as_slice() {
        [m, s] => m * 60.0 + s,
        [h, m, s] => h * 3600.0 + m * 60.0 + s,
        [s] => *s,
        _ => 0.0,
    }
}

/// Extracts `[[ACTION:...]]` directives from an AI chat response and returns `(clean_text, actions)`.
pub fn parse_chat_actions(raw: &str) -> (String, Vec<ChatAppAction>) {
    let mut actions = Vec::new();
    let mut clean_lines = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(inner) = trimmed.strip_prefix("[[ACTION:").and_then(|s| s.strip_suffix("]]")) {
            let inner = inner.trim();
            if inner.eq_ignore_ascii_case("CLEAN_TRANSCRIPT") {
                actions.push(ChatAppAction::CleanTranscript);
            } else if inner.eq_ignore_ascii_case("SYNC_GLOSSARY") {
                actions.push(ChatAppAction::SyncGlossary);
            } else if inner.eq_ignore_ascii_case("GENERATE_NOTE") {
                actions.push(ChatAppAction::GenerateNote { mode: None });
            } else if let Some(rest) = inner.strip_prefix("GENERATE_NOTE:") {
                let m = match rest.trim().to_ascii_lowercase().as_str() {
                    "lecture" | "bai-giang" => Some(NoteOutputMode::Lecture),
                    "workshop" => Some(NoteOutputMode::Workshop),
                    "interview" | "phong-van" => Some(NoteOutputMode::Interview),
                    "self" | "selfnote" | "ghi-chu" => Some(NoteOutputMode::SelfNote),
                    "meeting" | "hop" => Some(NoteOutputMode::Meeting),
                    _ => None,
                };
                actions.push(ChatAppAction::GenerateNote { mode: m });
            } else if inner.eq_ignore_ascii_case("GENERATE_DIAGRAM") {
                actions.push(ChatAppAction::GenerateDiagram { strategy: None });
            } else if let Some(rest) = inner.strip_prefix("GENERATE_DIAGRAM:") {
                let st = rest.trim().to_owned();
                actions.push(ChatAppAction::GenerateDiagram {
                    strategy: (!st.is_empty()).then_some(st),
                });
            } else if let Some(rest) = inner.strip_prefix("ADD_BOOKMARK:") {
                let (ts, note) = rest.split_once('|').unwrap_or((rest, ""));
                actions.push(ChatAppAction::AddBookmark {
                    timestamp: ts.trim().to_owned(),
                    note: note.trim().to_owned(),
                });
            } else if let Some(rest) = inner.strip_prefix("PLAY_AUDIO:") {
                let ts = rest.trim().to_owned();
                let secs = parse_mmss_secs(&ts);
                actions.push(ChatAppAction::PlayAudio {
                    timestamp: ts,
                    seconds: secs,
                });
            } else if let Some(rest) = inner.strip_prefix("SWITCH_TAB:") {
                actions.push(ChatAppAction::SwitchTab(rest.trim().to_ascii_lowercase()));
            } else if let Some(rest) = inner.strip_prefix("RENAME:") {
                let name = rest.trim().to_owned();
                if !name.is_empty() {
                    actions.push(ChatAppAction::RenameRecording(name));
                }
            }
            continue;
        }
        clean_lines.push(line);
    }

    (clean_lines.join("\n").trim().to_owned(), actions)
}

pub fn ask_recording_chat_with_backend(
    backend: &Backend,
    local: &LocalLlmConfig,
    transcript: &str,
    context_notes: &str,
    attachment_summary: &str,
    note_markdown: &str,
    diagram_summary: &str,
    bookmarks: &[Bookmark],
    history: &[ChatMessage],
    question: &str,
) -> Result<(String, String), String> {
    let system = "Bạn là trợ lý điều khiển và phân tích toàn diện bản ghi của A-Sir.\n\
Bạn có toàn bộ dữ liệu của bản ghi hiện tại gồm: Bản chép lời, Ngữ cảnh & tệp đính kèm, Biên bản đã tạo, Sơ đồ hiện tại (kèm ghi chú trên node và mục cần xác nhận), và Các mốc đã đánh dấu.\n\
QUAN TRỌNG — BẠN CÓ THỂ RA LỆNH THỰC THI TRỰC TIẾP MỌI CHỨC NĂNG TRONG APP bằng cách gắn các dòng lệnh đặc biệt ở cuối câu trả lời (mỗi lệnh trên 1 dòng riêng):\n\
- [[ACTION:CLEAN_TRANSCRIPT]] — Chạy Làm sạch AI cho bản chép hiện tại.\n\
- [[ACTION:GENERATE_NOTE]] hoặc [[ACTION:GENERATE_NOTE:meeting|lecture|workshop|interview|self]] — Tạo Biên bản / Tóm tắt AI ngay trong tab Biên bản.\n\
- [[ACTION:GENERATE_DIAGRAM]] hoặc [[ACTION:GENERATE_DIAGRAM:auto|decision|process-flow|architecture|before-after|timeline|comparison|state-machine|interaction]] — Tạo Sơ đồ AI ngay trong tab Sơ đồ.\n\
- [[ACTION:SYNC_GLOSSARY]] — Đồng bộ Từ vựng riêng vào Biên bản.\n\
- [[ACTION:ADD_BOOKMARK:MM:SS|ghi chú ngắn]] — Đánh dấu mốc ★ quan trọng trên bản chép.\n\
- [[ACTION:PLAY_AUDIO:MM:SS]] — Tua và phát audio từ mốc thời gian.\n\
- [[ACTION:SWITCH_TAB:transcript|context|clean|note|diagram|settings]] — Mở tab tương ứng.\n\
- [[ACTION:RENAME:tên mới]] — Đổi tên bản ghi hiện tại.\n\
Nguyên tắc bắt buộc:\n\
1. Khi người dùng yêu cầu thực hiện một chức năng (ví dụ: 'làm sạch đi', 'tạo biên bản', 'vẽ sơ đồ', 'đổi tên bản ghi thành...', 'đánh dấu phút 02:15', 'nghe lại đoạn 04:30', 'đồng bộ từ điển', 'làm sạch rồi tạo biên bản và vẽ sơ đồ'), hãy xác nhận ngắn gọn và PHẢI xuất đúng dòng [[ACTION:...]] tương ứng ở cuối câu trả lời (có thể xuất nhiều dòng [[ACTION:...]] nếu người dùng yêu cầu nhiều việc).\n\
2. Nếu người dùng muốn xem minh hoạ sơ đồ nhanh ngay trong khung chat, bạn có thể xuất thêm khối ```mermaid (flowchart TD/LR hoặc sequenceDiagram) — ứng dụng sẽ tự render hình ảnh xem trước ngay trong chat.\n\
3. Khi trả lời câu hỏi nội dung, dùng TOÀN BỘ nguồn dữ liệu được cung cấp, kèm mốc [MM:SS] khi trích từ Bản chép; chỉ nói 'Bản ghi chưa có thông tin về nội dung này' khi TẤT CẢ các nguồn đều không có.\n\
4. Trả lời ngắn gọn, rõ ràng bằng tiếng Việt (trừ khi người dùng hỏi bằng tiếng Anh).";

    let mut prompt = String::new();
    if !context_notes.trim().is_empty() || !attachment_summary.trim().is_empty() {
        prompt.push_str("=== NGỮ CẢNH & TỆP ĐÍNH KÈM ===\n");
        if !context_notes.trim().is_empty() {
            prompt.push_str(context_notes.trim());
            prompt.push('\n');
        }
        if !attachment_summary.trim().is_empty() {
            prompt.push_str(attachment_summary.trim());
            prompt.push('\n');
        }
        prompt.push('\n');
    }
    if !note_markdown.trim().is_empty() {
        prompt.push_str("=== BIÊN BẢN ĐÃ TẠO ===\n");
        let note_cap: String = note_markdown.chars().take(8_000).collect();
        prompt.push_str(&note_cap);
        prompt.push_str("\n\n");
    }
    if !diagram_summary.trim().is_empty() {
        prompt.push_str("=== SƠ ĐỒ HIỆN TẠI ===\n");
        let diag_cap: String = diagram_summary.chars().take(4_000).collect();
        prompt.push_str(&diag_cap);
        prompt.push_str("\n\n");
    }
    if !bookmarks.is_empty() {
        prompt.push_str("=== CÁC MỐC ĐÃ ĐÁNH DẤU ===\n");
        for b in bookmarks {
            prompt.push_str(&format!("[{}] {} ({})\n", b.timestamp, b.note, b.excerpt));
        }
        prompt.push('\n');
    }
    prompt.push_str("=== BẢN CHÉP BẢN GHI ===\n");
    // Cap transcript to ~16k chars so total prompt stays fast & responsive
    let truncated: String = transcript.chars().take(16_000).collect();
    prompt.push_str(&truncated);
    prompt.push_str("\n\n");
    if !history.is_empty() {
        prompt.push_str("=== LỊCH SỬ HỎI ĐÁP ===\n");
        for m in history.iter().rev().take(6).rev() {
            prompt.push_str(&format!("{}: {}\n", m.sender, m.content));
        }
        prompt.push('\n');
    }
    prompt.push_str(&format!("Câu hỏi hiện tại: {question}"));

    let clients = build_routing_clients(backend, local, None);
    if clients.is_empty() {
        return Err(match local.effective_mode() {
            AiRoutingMode::Local => "Chưa cấu hình Local LLM (Base URL & tên model) trong Cài đặt → AI.".to_owned(),
            AiRoutingMode::Cloud => "Chưa có API key Cloud AI. Vào Cài đặt → AI để nhập API key.".to_owned(),
            AiRoutingMode::Hybrid => "Chưa cấu hình nguồn AI nào trong chế độ Hybrid. Hãy kiểm tra Local LLM hoặc API key Cloud.".to_owned(),
        });
    }

    let mut last_err = String::from("Không gọi được nguồn AI nào.");
    for (client, label) in clients {
        match client.complete_chat(system, &prompt) {
            Ok(ans) => return Ok((label, ans)),
            Err(e) => {
                last_err = format!("{label}: {e}");
            }
        }
    }
    Err(last_err)
}

// ── 7. Project Action Items Dashboard & Activity Insights ────────────────────

#[derive(Clone, Debug)]
pub struct ProjectTask {
    pub job_id: u64,
    pub job_title: String,
    pub group: Option<String>,
    pub action_idx: usize,
    pub task: String,
    pub owner: String,
    pub due: String,
    pub done: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ActivityInsights {
    pub total_jobs: usize,
    pub done_jobs: usize,
    pub total_minutes: u64,
    pub total_tasks: usize,
    pub done_tasks: usize,
    pub total_bookmarks: usize,
}

pub fn collect_tasks_and_insights(
    backend: &Backend,
    jobs: &[asr_core::Job],
    bookmarks: &BTreeMap<u64, Vec<Bookmark>>,
) -> (Vec<ProjectTask>, ActivityInsights) {
    let mut tasks = Vec::new();
    let mut insights = ActivityInsights {
        total_jobs: jobs.len(),
        total_bookmarks: bookmarks.values().map(|v| v.len()).sum(),
        ..Default::default()
    };
    let mut total_secs: u64 = 0;

    for job in jobs {
        if matches!(job.state, asr_core::JobState::Done { .. }) {
            insights.done_jobs += 1;
        }
        let merged_ms: u64 = job.merged_sources.iter().map(|m| m.duration_ms).sum();
        if merged_ms > 0 {
            total_secs += merged_ms / 1000;
        }
        let title = job_display_name(job);
        if let Ok(tr) = backend.runner.transcript(job.id) {
            if merged_ms == 0
                && let Ok(raw) = tr.text()
                && let Some(last) = asr_core::transcript::lines(&raw).last()
            {
                total_secs += parse_ts_secs(&last.start) as u64;
            }
            if let Ok(Some(note)) = tr.note()
                && let Some(actions) = note.get("actions").and_then(|v| v.as_array())
            {
                for (idx, a) in actions.iter().enumerate() {
                    let task = strip_html_tags(a.get("task").and_then(|v| v.as_str()).unwrap_or(""));
                    if task.is_empty() {
                        continue;
                    }
                    let owner = a.get("owner").and_then(|v| v.as_str()).unwrap_or("").trim().to_owned();
                    let due = a.get("deadline").or_else(|| a.get("due")).and_then(|v| v.as_str()).unwrap_or("").trim().to_owned();
                    let done = a.get("done").and_then(|v| v.as_bool()).unwrap_or(false);
                    insights.total_tasks += 1;
                    if done {
                        insights.done_tasks += 1;
                    }
                    tasks.push(ProjectTask {
                        job_id: job.id,
                        job_title: title.clone(),
                        group: job.group.clone(),
                        action_idx: idx,
                        task,
                        owner,
                        due,
                        done,
                    });
                }
            }
        }
    }
    insights.total_minutes = total_secs / 60;
    (tasks, insights)
}

// ── 8. Workspace Backup & Restore with Manifest ──────────────────────────────

pub fn export_workspace_backup(
    backend: &Backend,
    jobs: &[asr_core::Job],
    bookmarks: &BTreeMap<u64, Vec<Bookmark>>,
    path: &Path,
) -> Result<usize, String> {
    let mut records = Vec::new();
    for job in jobs {
        let Ok(tr) = backend.runner.transcript(job.id) else {
            continue;
        };
        let raw = tr.text().unwrap_or_default();
        let cleaned = tr.read_ai_cleaned().ok().flatten();
        let note = tr.note().ok().flatten();
        let diagram = tr.diagram().ok().flatten();
        let ctx = backend.workspace.context_store().load(job.id);
        records.push(json!({
            "id": job.id,
            "title": job_display_name(job),
            "group": job.group,
            "transcript": raw,
            "aiCleaned": cleaned,
            "note": note,
            "diagram": diagram,
            "contextNotes": ctx.notes,
            "bookmarks": bookmarks.get(&job.id).cloned().unwrap_or_default(),
        }));
    }
    let count = records.len();
    let bundle = json!({
        "manifest": {
            "format": "asr-studio-backup-v1",
            "appVersion": env!("CARGO_PKG_VERSION"),
            "recordCount": count,
        },
        "glossary": backend.workspace.glossary(),
        "records": records,
    });
    let pretty = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
    std::fs::write(path, pretty).map_err(|e| format!("Không ghi được gói sao lưu: {e}"))?;
    Ok(count)
}

pub fn import_workspace_backup(
    backend: &Backend,
    bookmarks: &mut BTreeMap<u64, Vec<Bookmark>>,
    path: &Path,
) -> Result<(usize, usize), String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Không đọc được tệp sao lưu: {e}"))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON sao lưu không hợp lệ: {e}"))?;
    if val.get("manifest").and_then(|m| m.get("format")).and_then(|v| v.as_str()) != Some("asr-studio-backup-v1") {
        return Err("Tệp không đúng định dạng sao lưu A-Sir (asr-studio-backup-v1).".into());
    }
    if let Some(gl) = val.get("glossary")
        && let Ok(terms) = serde_json::from_value::<Vec<asr_core::glossary::Term>>(gl.clone())
        && !terms.is_empty()
    {
        let mut cur = backend.workspace.glossary();
        for t in terms {
            if !cur.iter().any(|x| x.correct.eq_ignore_ascii_case(&t.correct)) {
                cur.push(t);
            }
        }
        let _ = backend.workspace.save_glossary(&cur);
    }

    let existing_titles: std::collections::BTreeSet<String> = backend
        .runner
        .jobs()
        .iter()
        .map(|j| job_display_name(j).to_lowercase())
        .collect();
    let mut imported = 0usize;
    let mut skipped = 0usize;
    let tmp_dir = backend.data_dir.join("backup-imports");
    let _ = std::fs::create_dir_all(&tmp_dir);

    if let Some(recs) = val.get("records").and_then(|v| v.as_array()) {
        for (i, rec) in recs.iter().enumerate() {
            let title = rec.get("title").and_then(|v| v.as_str()).unwrap_or("Bản ghi").to_owned();
            if existing_titles.contains(&title.to_lowercase()) {
                skipped += 1;
                continue;
            }
            let text = rec.get("transcript").and_then(|v| v.as_str()).unwrap_or("");
            let group = rec.get("group").and_then(|v| v.as_str()).map(|s| s.to_owned());
            let tmp_file = tmp_dir.join(format!("import_{i}.txt"));
            if std::fs::write(&tmp_file, text).is_err() {
                continue;
            }
            if let Ok(new_id) = backend.runner.import_text_in_group(tmp_file, Some(title), group) {
                if let Ok(tr) = backend.runner.transcript(new_id) {
                    if let Some(cleaned) = rec.get("aiCleaned").and_then(|v| v.as_str()) {
                        let _ = tr.write_ai_cleaned(cleaned);
                    }
                    if let Some(note) = rec.get("note").filter(|v| !v.is_null()) {
                        let html = crate::backend::note_value_to_email_html(note);
                        let _ = tr.save_note(note, &html);
                    }
                    if let Some(diag) = rec.get("diagram").filter(|v| !v.is_null()) {
                        let _ = tr.save_diagram(diag);
                    }
                }
                if let Some(ctx_notes) = rec.get("contextNotes").and_then(|v| v.as_str())
                    && !ctx_notes.trim().is_empty()
                {
                    let _ = backend.workspace.context_store().save_notes(new_id, ctx_notes);
                }
                if let Some(bms) = rec.get("bookmarks")
                    && let Ok(parsed) = serde_json::from_value::<Vec<Bookmark>>(bms.clone())
                    && !parsed.is_empty()
                {
                    bookmarks.insert(new_id, parsed);
                }
                imported += 1;
            }
        }
    }
    save_bookmarks(&backend.data_dir, bookmarks);
    Ok((imported, skipped))
}

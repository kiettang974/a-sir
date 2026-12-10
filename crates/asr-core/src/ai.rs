//! Talks to the AI providers the user holds keys for. Each provider has its own wire format
//! behind one `LlmClient` seam; a request never moves to another provider by itself.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_OUTPUT_TOKENS: u32 = 16_000;
const SUMMARY_TIMEOUT: Duration = Duration::from_secs(90);
const CHAT_TIMEOUT: Duration = Duration::from_secs(25);
const PING_TIMEOUT: Duration = Duration::from_secs(6);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const ANTHROPIC_VERSION: &str = "2023-06-01";

fn shared_http_client() -> Result<&'static reqwest::blocking::Client, AiError> {
    static CLIENT: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    let res = CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .pool_idle_timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| e.to_string())
    });
    res.as_ref().map_err(|e| AiError::Network(e.clone()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    Claude,
    ChatGpt,
    Gemini,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Claude, Provider::ChatGpt, Provider::Gemini];

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::ChatGpt => "ChatGPT",
            Provider::Gemini => "Gemini",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Provider::Claude => "claude-sonnet-5-5",
            Provider::ChatGpt => "gpt-4.1-mini",
            Provider::Gemini => "gemini-3.8-flash",
        }
    }

    pub fn fallback_models(self) -> &'static [&'static str] {
        match self {
            Provider::Claude => &["claude-haiku-5-5"],
            Provider::ChatGpt => &["gpt-4o-mini"],
            Provider::Gemini => &["gemini-3.5-flash-lite", "gemini-3.6-flash"],
        }
    }

    pub fn recommended_models(self) -> &'static [&'static str] {
        match self {
            Provider::Claude => &[
                "claude-sonnet-5-5",
                "claude-haiku-5-5",
                "claude-opus-4-5",
                "claude-haiku-4-5",
            ],
            Provider::ChatGpt => &[
                "gpt-4.1-mini",
                "gpt-4.1",
                "gpt-4o-mini",
                "gpt-4o",
                "o4-mini",
                "gpt-5-mini",
                "gpt-5",
            ],
            Provider::Gemini => &[
                "gemini-3.8-flash",
                "gemini-3.5-flash-lite",
                "gemini-3.6-flash",
                "gemini-3.7-flash",
            ],
        }
    }

    fn base_url(self) -> &'static str {
        match self {
            Provider::Claude => "https://api.anthropic.com/v1",
            Provider::ChatGpt => "https://api.openai.com/v1",
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
        }
    }
}

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum AiError {
    #[error("API key không đúng hoặc không có quyền dùng model này ({0})")]
    Unauthorized(String),
    #[error("Hết hạn mức hoặc bị giới hạn tốc độ gọi API: {0}")]
    RateLimited(String),
    #[error("{message}")]
    Transient { status: u16, message: String },
    #[error("Nhà cung cấp từ chối yêu cầu (HTTP {status}): {message}")]
    Rejected { status: u16, message: String },
    #[error(
        "Câu trả lời của AI bị cắt giữa chừng do đạt giới hạn độ dài đầu ra (max_tokens). Hãy đổi model có giới hạn đầu ra lớn hơn hoặc tách bản ghi ngắn hơn."
    )]
    Truncated,
    #[error("AI từ chối xử lý nội dung này: {0}")]
    Refused(String),
    #[error("Lỗi kết nối mạng: {0}")]
    Network(String),
    #[error("Phản hồi từ AI không đúng định dạng JSON mong đợi: {0}")]
    Malformed(String),
    #[error("Không đọc hoặc ghi được file API key: {0}")]
    KeyFile(String),
    #[error("Chưa có API key cho nhà cung cấp này. Vào Cấu hình → Tài khoản AI để thêm key.")]
    MissingKey,
}

impl AiError {
    /// True for temporary provider overload / rate-limit / network errors that may succeed on retry or fallback.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            AiError::Network(_) | AiError::RateLimited(_) | AiError::Transient { .. }
        )
    }
}

/// Optional attachment sent alongside a prompt (plain text or base64 image/PDF).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiAttachment {
    Text {
        name: String,
        content: String,
    },
    Binary {
        name: String,
        mime_type: String,
        base64: String,
    },
}

pub trait LlmClient: Send + Sync {
    /// The model's text. `schema` constrains it to JSON of that shape.
    fn complete(&self, system: &str, user: &str, schema: &Value) -> Result<String, AiError>;

    /// Same as [`Self::complete`] with optional multimodal attachments (text, images, PDFs).
    fn complete_with_attachments(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
        attachments: &[AiAttachment],
    ) -> Result<String, AiError> {
        let _ = attachments;
        self.complete(system, user, schema)
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ModelProbe {
    pub checked: Vec<String>,
    pub accessible: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelValidation {
    pub ok: bool,
    pub models: Vec<String>,
    pub suggestion: Option<String>,
}

pub struct HttpClient {
    provider: Provider,
    model: String,
    key: String,
    base_url: String,
    custom_openai: bool,
}

impl HttpClient {
    pub fn new(provider: Provider, model: &str, key: &str) -> Self {
        Self::with_base_url(provider, model, key, provider.base_url())
    }

    /// Creates a client for any local/self-hosted OpenAI-compatible endpoint (Ollama, LM Studio, vLLM, etc.).
    pub fn openai_compatible(base_url: &str, model: &str, key: &str) -> Self {
        let trimmed = base_url.trim().trim_end_matches('/');
        let mut c = Self::with_base_url(Provider::ChatGpt, model, key, trimmed);
        c.custom_openai = true;
        c
    }

    /// Runs a plain-text completion (used for custom note generation).
    pub fn complete_text(&self, system: &str, user: &str) -> Result<String, AiError> {
        let (url, headers, body) = self.request(system, user, None, 4096);
        let reply = self.send(&url, &headers, &body, SUMMARY_TIMEOUT)?;
        self.read_text(&reply)
    }

    /// Fast single-attempt chat completion with short timeout so fallback models trigger immediately.
    pub fn complete_chat(&self, system: &str, user: &str) -> Result<String, AiError> {
        let (url, headers, body) = self.request(system, user, None, 1536);
        let client = shared_http_client()?;
        let reply = self.send_with_retries(client, &url, &headers, &body, 0, Some(CHAT_TIMEOUT))?;
        self.read_text(&reply)
    }

    fn with_base_url(provider: Provider, model: &str, key: &str, base_url: &str) -> Self {
        Self {
            provider,
            model: model.trim().to_owned(),
            key: key.to_owned(),
            base_url: base_url.to_owned(),
            custom_openai: false,
        }
    }

    /// Spends a few tokens to check the key and model, retrying temporary provider errors.
    pub fn ping(&self) -> Result<(), AiError> {
        let max_tokens = match self.provider {
            Provider::ChatGpt => 16,
            Provider::Claude => 5,
            Provider::Gemini => 8,
        };
        let (url, headers, body) = self.request("Reply OK", "ping", None, max_tokens);
        self.send(&url, &headers, &body, PING_TIMEOUT).map(|_| ())
    }

    /// Text models this key can use, as the provider lists them (Claude: newest first).
    pub fn list_models(&self) -> Result<Vec<String>, AiError> {
        let mut models = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let (url, headers) = match self.provider {
                Provider::Claude => {
                    let after = page
                        .as_ref()
                        .map_or(String::new(), |id| format!("&after_id={id}"));
                    (
                        format!("{}/models?limit=1000{after}", self.base_url),
                        vec![
                            ("x-api-key", self.key.clone()),
                            ("anthropic-version", ANTHROPIC_VERSION.to_owned()),
                        ],
                    )
                }
                Provider::ChatGpt => (
                    format!("{}/models", self.base_url),
                    vec![("authorization", format!("Bearer {}", self.key))],
                ),
                Provider::Gemini => {
                    let token = page
                        .as_ref()
                        .map_or(String::new(), |t| format!("&pageToken={t}"));
                    (
                        format!("{}/models?pageSize=1000{token}", self.base_url),
                        vec![("x-goog-api-key", self.key.clone())],
                    )
                }
            };
            let reply = self.get(&url, &headers)?;
            page = match self.provider {
                Provider::Claude => {
                    models.extend(ids(&reply["data"], "id"));
                    reply["has_more"]
                        .as_bool()
                        .unwrap_or(false)
                        .then(|| reply["last_id"].as_str().map(str::to_owned))
                        .flatten()
                }
                Provider::ChatGpt => {
                    let mut items: Vec<(String, i64)> = reply["data"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|m| {
                            let id = m["id"].as_str()?;
                            if !is_chat_model(id) {
                                return None;
                            }
                            let created = m["created"].as_i64().unwrap_or(0);
                            Some((id.to_owned(), created))
                        })
                        .collect();
                    // Newest first by created timestamp, falling back to lexicographic descending.
                    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
                    models.extend(items.into_iter().map(|(id, _)| id));
                    None
                }
                Provider::Gemini => {
                    const SKIP_GEMINI: [&str; 16] = [
                        "embedding",
                        "aqa",
                        "imagen",
                        "veo",
                        "tts",
                        "native-audio",
                        "live",
                        "transcribe",
                        "image",
                        "nano-banana",
                        "omni",
                        "lyria",
                        "robotics",
                        "deep-research",
                        "antigravity",
                        "computer-use",
                    ];
                    let usable = reply["models"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|m| {
                            m["supportedGenerationMethods"]
                                .as_array()
                                .is_some_and(|methods| {
                                    methods.iter().any(|x| x == "generateContent")
                                })
                        });
                    models.extend(usable.filter_map(|m| {
                        let id = m["name"].as_str()?.trim_start_matches("models/");
                        let lower = id.to_ascii_lowercase();
                        if SKIP_GEMINI.iter().any(|w| lower.contains(w)) {
                            return None;
                        }
                        Some(id.to_owned())
                    }));
                    reply["nextPageToken"]
                        .as_str()
                        .filter(|t| !t.is_empty())
                        .map(str::to_owned)
                }
            };
            if page.is_none() {
                return Ok(models);
            }
        }
    }

    /// Validates `saved` against the live model catalog from this provider and suggests
    /// the newest same-family replacement when `saved` is no longer listed.
    pub fn validate_saved_model(&self, saved: &str) -> Result<ModelValidation, AiError> {
        let models = self.list_models()?;
        let trimmed = saved.trim();
        let ok = !trimmed.is_empty() && models.iter().any(|m| m == trimmed);
        let suggestion = if ok {
            None
        } else {
            pick_replacement(trimmed, &models)
        };
        Ok(ModelValidation {
            ok,
            models,
            suggestion,
        })
    }

    /// Checks the selected model and up to five other candidates in parallel.
    /// Returns both the models checked and the subset that responded successfully.
    /// Pass `prefetched` from an earlier `list_models()` call to avoid a duplicate network round-trip.
    pub fn probe_accessible_models(
        &self,
        prefetched: Option<&[String]>,
    ) -> Result<ModelProbe, AiError> {
        const MAX_PROBES: usize = 6;
        let available = match prefetched {
            Some(list) => list.to_vec(),
            _ => filter_modern_models(self.provider, self.list_models()?),
        };
        let mut candidates = Vec::new();
        if !self.model.is_empty() {
            candidates.push(self.model.clone());
        }
        for &rec in self.provider.recommended_models() {
            if available.iter().any(|m| m == rec) && !candidates.iter().any(|c| c == rec) {
                candidates.push(rec.to_owned());
            }
        }
        for m in available {
            if candidates.len() >= MAX_PROBES {
                break;
            }
            if !candidates.iter().any(|c| c == &m) {
                candidates.push(m);
            }
        }
        candidates.truncate(MAX_PROBES);

        let probe_client = reqwest::blocking::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(PROBE_TIMEOUT)
            .build()
            .map_err(|e| AiError::Network(e.without_url().to_string()))?;

        let results: Vec<(String, bool)> = std::thread::scope(|scope| {
            let handles: Vec<_> = candidates
                .into_iter()
                .map(|id| {
                    let probe = HttpClient {
                        provider: self.provider,
                        model: id.clone(),
                        key: self.key.clone(),
                        base_url: self.base_url.clone(),
                        custom_openai: self.custom_openai,
                    };
                    let client_ref = &probe_client;
                    scope.spawn(move || {
                        let (url, headers, body) = probe.request("Reply OK", "OK", None, 8);
                        (
                            id,
                            probe.send_with(client_ref, &url, &headers, &body).is_ok(),
                        )
                    })
                })
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });

        let checked = results.iter().map(|(id, _)| id.clone()).collect();
        let accessible = results
            .into_iter()
            .filter_map(|(id, ok)| ok.then_some(id))
            .collect();
        Ok(ModelProbe {
            checked,
            accessible,
        })
    }

    /// Short plain-text completion (e.g. naming a custom Markdown profile).
    pub fn quick_text(&self, system: &str, user: &str, max_tokens: u32) -> Result<String, AiError> {
        let (url, headers, body) = self.request(system, user, None, max_tokens);
        let reply = self.send(&url, &headers, &body, PING_TIMEOUT)?;
        self.read_text(&reply)
    }

    fn get(&self, url: &str, headers: &[(&'static str, String)]) -> Result<Value, AiError> {
        let network = |e: reqwest::Error| AiError::Network(e.without_url().to_string());
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(PING_TIMEOUT)
            .build()
            .map_err(network)?;
        let mut request = client.get(url);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        let response = request.send().map_err(network)?;
        let status = response.status().as_u16();
        let text = response.text().map_err(network)?;
        check_status(status, &text)
    }

    fn request(
        &self,
        system: &str,
        user: &str,
        schema: Option<&Value>,
        max_tokens: u32,
    ) -> (String, Vec<(&'static str, String)>, Value) {
        self.request_with_attachments(system, user, schema, max_tokens, &[])
    }

    fn request_with_attachments(
        &self,
        system: &str,
        user: &str,
        schema: Option<&Value>,
        max_tokens: u32,
        attachments: &[AiAttachment],
    ) -> (String, Vec<(&'static str, String)>, Value) {
        let mut full_user = user.to_owned();
        for att in attachments {
            if let AiAttachment::Text { name, content } = att {
                full_user.push_str(&format!(
                    "\n\n--- Tài liệu đính kèm: {name} ---\n{}",
                    content.trim()
                ));
            }
        }
        let binaries: Vec<(&str, &str, &str)> = attachments
            .iter()
            .filter_map(|att| match att {
                AiAttachment::Binary {
                    name,
                    mime_type,
                    base64,
                } => Some((name.as_str(), mime_type.as_str(), base64.as_str())),
                AiAttachment::Text { .. } => None,
            })
            .collect();

        match self.provider {
            Provider::Claude => {
                let headers = vec![
                    ("x-api-key", self.key.clone()),
                    ("anthropic-version", ANTHROPIC_VERSION.to_owned()),
                ];
                let cache_prompt = max_tokens > 32;
                let cache_user_text = cache_prompt && full_user.len() >= 3000;
                let user_text_block = if cache_user_text {
                    json!({
                        "type": "text",
                        "text": full_user,
                        "cache_control": { "type": "ephemeral" }
                    })
                } else {
                    json!({ "type": "text", "text": full_user })
                };
                let content = if binaries.is_empty() && !cache_user_text {
                    json!(full_user)
                } else {
                    let mut blocks = vec![user_text_block];
                    for (_name, mime, b64) in &binaries {
                        let block_type = if *mime == "application/pdf" {
                            "document"
                        } else {
                            "image"
                        };
                        blocks.push(json!({
                            "type": block_type,
                            "source": {
                                "type": "base64",
                                "media_type": mime,
                                "data": b64,
                            }
                        }));
                    }
                    Value::Array(blocks)
                };
                let system_val = if cache_prompt && !system.trim().is_empty() {
                    json!([{
                        "type": "text",
                        "text": system,
                        "cache_control": { "type": "ephemeral" }
                    }])
                } else {
                    json!(system)
                };
                let mut body = json!({
                    "model": self.model,
                    "max_tokens": max_tokens,
                    "system": system_val,
                    "messages": [{ "role": "user", "content": content }],
                });
                if let Some(schema) = schema {
                    // Structured output (sơ đồ / biên bản): greedy decoding so the same input
                    // gives the same result every time.
                    body["temperature"] = json!(0.0);
                    body["output_config"] = json!({
                        "effort": "medium",
                        "format": { "type": "json_schema", "schema": schema },
                    });
                }
                (format!("{}/messages", self.base_url), headers, body)
            }
            Provider::ChatGpt => {
                let user_content = if binaries.is_empty() {
                    json!(full_user)
                } else {
                    let mut blocks = vec![json!({ "type": "text", "text": full_user })];
                    for (name, mime, b64) in &binaries {
                        if *mime == "application/pdf" {
                            blocks.push(json!({
                                "type": "file",
                                "file": {
                                    "filename": name,
                                    "file_data": format!("data:application/pdf;base64,{b64}"),
                                }
                            }));
                        } else {
                            blocks.push(json!({
                                "type": "image_url",
                                "image_url": {
                                    "url": format!("data:{mime};base64,{b64}"),
                                }
                            }));
                        }
                    }
                    Value::Array(blocks)
                };
                let mut body = if self.custom_openai {
                    json!({
                        "model": self.model,
                        "max_tokens": max_tokens,
                        "messages": [
                            { "role": "system", "content": system },
                            { "role": "user", "content": user_content },
                        ],
                    })
                } else {
                    json!({
                        "model": self.model,
                        "max_completion_tokens": max_tokens,
                        "messages": [
                            { "role": "developer", "content": system },
                            { "role": "user", "content": user_content },
                        ],
                    })
                };
                if let Some(schema) = schema {
                    let lower = self.model.trim().to_ascii_lowercase();
                    let is_reasoning = lower.starts_with("o1")
                        || lower.starts_with("o3")
                        || lower.starts_with("o4")
                        || lower.starts_with("gpt-5");
                    if !is_reasoning {
                        body["temperature"] = json!(0.0);
                        body["seed"] = json!(20260);
                    }
                    body["response_format"] = json!({
                        "type": "json_schema",
                        "json_schema": { "name": "meeting_note", "strict": true, "schema": schema },
                    });
                }
                let headers = vec![("authorization", format!("Bearer {}", self.key))];
                (format!("{}/chat/completions", self.base_url), headers, body)
            }
            Provider::Gemini => {
                let mut config = json!({ "maxOutputTokens": max_tokens });
                let lower_model = self.model.trim().to_ascii_lowercase();
                if let Some(schema) = schema {
                    config["temperature"] = json!(0.0);
                    config["seed"] = json!(20260);
                    config["responseMimeType"] = json!("application/json");
                    config["responseJsonSchema"] = schema.clone();
                    if lower_model.starts_with("gemini-2.5-flash") {
                        config["thinkingConfig"] = json!({ "thinkingBudget": 512 });
                    }
                } else if lower_model.starts_with("gemini-2.5-flash") {
                    config["temperature"] = json!(0.2);
                    config["thinkingConfig"] = json!({ "thinkingBudget": 0 });
                }
                let mut parts = vec![json!({ "text": full_user })];
                for (_name, mime, b64) in &binaries {
                    parts.push(json!({
                        "inlineData": {
                            "mimeType": mime,
                            "data": b64,
                        }
                    }));
                }
                let body = json!({
                    "systemInstruction": { "parts": [{ "text": system }] },
                    "contents": [{ "role": "user", "parts": parts }],
                    "generationConfig": config,
                });
                let url = format!("{}/models/{}:generateContent", self.base_url, self.model);
                (url, vec![("x-goog-api-key", self.key.clone())], body)
            }
        }
    }

    fn send(
        &self,
        url: &str,
        headers: &[(&'static str, String)],
        body: &Value,
        timeout: Duration,
    ) -> Result<Value, AiError> {
        let client = shared_http_client()?;
        self.send_with_retries(client, url, headers, body, 3, Some(timeout))
    }

    fn send_with(
        &self,
        client: &reqwest::blocking::Client,
        url: &str,
        headers: &[(&'static str, String)],
        body: &Value,
    ) -> Result<Value, AiError> {
        self.send_with_retries(client, url, headers, body, 3, None)
    }

    fn send_with_retries(
        &self,
        client: &reqwest::blocking::Client,
        url: &str,
        headers: &[(&'static str, String)],
        body: &Value,
        max_retries: u32,
        timeout: Option<Duration>,
    ) -> Result<Value, AiError> {
        let provider_label = self.provider.label();
        let model_name = self.model.as_str();
        let network = |e: reqwest::Error| {
            if e.is_timeout() {
                AiError::Network(format!(
                    "Quá thời gian chờ phản hồi từ {provider_label} ({model_name}). Kiểm tra mạng hoặc thử model nhanh hơn."
                ))
            } else if e.is_connect() {
                AiError::Network(format!(
                    "Không kết nối được tới máy chủ {provider_label}. Kiểm tra Internet, VPN, proxy hoặc tường lửa. (Chi tiết: {})",
                    e.without_url()
                ))
            } else {
                AiError::Network(format!(
                    "{provider_label} ({model_name}): {}",
                    e.without_url()
                ))
            }
        };

        let body_str = body.to_string();
        for attempt in 0..=max_retries {
            let mut request = client
                .post(url)
                .header("content-type", "application/json")
                .body(body_str.clone());
            if let Some(t) = timeout {
                request = request.timeout(t);
            }
            for (name, value) in headers {
                request = request.header(*name, value);
            }
            let result = match request.send() {
                Ok(response) => {
                    let status = response.status().as_u16();
                    let retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok());
                    match response.text() {
                        Ok(text) => (check_status(status, &text), retry_after),
                        Err(e) => (Err(network(e)), retry_after),
                    }
                }
                Err(e) => (Err(network(e)), None),
            };

            match result {
                (Ok(val), _) => return Ok(val),
                (Err(err), retry_after) if err.is_transient() && attempt < max_retries => {
                    let delay = retry_delay(attempt, retry_after);
                    if !delay.is_zero() {
                        std::thread::sleep(delay);
                    }
                }
                (Err(err), _) => return Err(err),
            }
        }
        unreachable!("loop returns on final attempt")
    }

    fn read_text(&self, reply: &Value) -> Result<String, AiError> {
        let text_of = |parts: Option<&Vec<Value>>, key_filter: bool| -> String {
            parts
                .into_iter()
                .flatten()
                .filter(|p| !key_filter || p["type"] == "text")
                .filter_map(|p| p["text"].as_str())
                .collect()
        };
        let text = match self.provider {
            Provider::Claude => {
                match reply["stop_reason"].as_str() {
                    Some("max_tokens") => return Err(AiError::Truncated),
                    Some("refusal") => {
                        let why = reply["stop_details"]["explanation"].as_str().unwrap_or("");
                        return Err(AiError::Refused(why.to_owned()));
                    }
                    _ => {}
                }
                // Thinking and fallback blocks sit among the text blocks.
                text_of(reply["content"].as_array(), true)
            }
            Provider::ChatGpt => {
                let choice = &reply["choices"][0];
                if let Some(refusal) = choice["message"]["refusal"].as_str() {
                    return Err(AiError::Refused(refusal.to_owned()));
                }
                match choice["finish_reason"].as_str() {
                    Some("length") => return Err(AiError::Truncated),
                    Some("content_filter") => {
                        return Err(AiError::Refused("bộ lọc nội dung".to_owned()));
                    }
                    _ => {}
                }
                choice["message"]["content"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned()
            }
            Provider::Gemini => {
                if let Some(blocked) = reply["promptFeedback"]["blockReason"].as_str() {
                    return Err(AiError::Refused(describe_refusal(blocked)));
                }
                let candidate = &reply["candidates"][0];
                match candidate["finishReason"].as_str() {
                    Some("MAX_TOKENS") => return Err(AiError::Truncated),
                    Some("STOP") | None => {}
                    Some(other) => return Err(AiError::Refused(describe_refusal(other))),
                }
                text_of(candidate["content"]["parts"].as_array(), false)
            }
        };
        if text.trim().is_empty() {
            return Err(AiError::Malformed("câu trả lời rỗng".to_owned()));
        }
        Ok(text)
    }
}

impl LlmClient for HttpClient {
    fn complete(&self, system: &str, user: &str, schema: &Value) -> Result<String, AiError> {
        let (url, headers, body) = self.request(system, user, Some(schema), MAX_OUTPUT_TOKENS);
        let reply = self.send(&url, &headers, &body, SUMMARY_TIMEOUT)?;
        self.read_text(&reply)
    }

    fn complete_with_attachments(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
        attachments: &[AiAttachment],
    ) -> Result<String, AiError> {
        let (url, headers, body) = self.request_with_attachments(
            system,
            user,
            Some(schema),
            MAX_OUTPUT_TOKENS,
            attachments,
        );
        let reply = self.send(&url, &headers, &body, SUMMARY_TIMEOUT).map_err(|e| {
            if !attachments.is_empty()
                && let AiError::Rejected { status, message } = &e
                && (*status == 400 || *status == 415 || *status == 422)
            {
                let names: Vec<&str> = attachments
                    .iter()
                    .map(|a| match a {
                        AiAttachment::Text { name, .. } | AiAttachment::Binary { name, .. } => {
                            name.as_str()
                        }
                    })
                    .collect();
                return AiError::Rejected {
                    status: *status,
                    message: format!(
                        "model \"{}\" không đọc được tệp đính kèm ({}). Bạn có thể đổi model hoặc bỏ chọn Ngữ cảnh cuộc họp. Chi tiết: {message}",
                        self.model,
                        names.join(", ")
                    ),
                };
            }
            e
        })?;
        self.read_text(&reply)
    }
}

fn retry_delay(attempt: u32, retry_after_secs: Option<u64>) -> Duration {
    if cfg!(test) {
        return Duration::from_millis(1);
    }
    if let Some(secs) = retry_after_secs {
        return Duration::from_secs(secs.clamp(1, 3));
    }
    let base_ms = (800u64.saturating_mul(1u64 << attempt)).min(3_000);
    let jitter_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.subsec_millis() as u64) % 300)
        .unwrap_or(0);
    Duration::from_millis(base_ms + jitter_ms)
}

fn describe_refusal(code: &str) -> String {
    match code.trim().to_ascii_uppercase().as_str() {
        "SAFETY" | "PROHIBITED_CONTENT" => {
            "bộ lọc an toàn của nhà cung cấp AI đã chặn nội dung (SAFETY)".to_owned()
        }
        "RECITATION" => {
            "bộ lọc bản quyền của nhà cung cấp AI đã chặn nội dung (RECITATION)".to_owned()
        }
        "BLOCKLIST" => "nội dung chứa cụm từ nằm trong danh sách chặn của nhà cung cấp".to_owned(),
        _ => code.to_owned(),
    }
}

fn check_status(status: u16, text: &str) -> Result<Value, AiError> {
    if (200..300).contains(&status) {
        return serde_json::from_str(text).map_err(|e| AiError::Malformed(e.to_string()));
    }
    let message = error_message(text);
    let lower = message.to_ascii_lowercase();
    let is_context_limit = lower.contains("context_length")
        || lower.contains("maximum context")
        || lower.contains("too many tokens")
        || lower.contains("token count exceeds")
        || lower.contains("exceeds the maximum number of tokens");
    let is_quota_exhausted = lower.contains("insufficient_quota")
        || lower.contains("credit balance")
        || lower.contains("exceeded your current quota")
        || lower.contains("billing");
    let is_region_blocked = lower.contains("location is not supported")
        || lower.contains("unsupported_country")
        || lower.contains("region");

    Err(match status {
        400 if is_context_limit => AiError::Rejected {
            status,
            message: format!(
                "Bản chép lời hoặc tệp đính kèm quá dài, vượt giới hạn ngữ cảnh của model. Hãy đổi model có ngữ cảnh lớn hơn hoặc tắt tệp đính kèm. (Chi tiết: {message})"
            ),
        },
        400 if lower.contains("api_key_invalid") || lower.contains("invalid_api_key") => {
            AiError::Unauthorized(format!("API key không hợp lệ: {message}"))
        }
        400 if is_quota_exhausted => AiError::RateLimited(format!(
            "Tài khoản AI hết số dư hoặc chưa bật thanh toán: {message}"
        )),
        400 if is_region_blocked => AiError::Rejected {
            status,
            message: format!(
                "Khu vực mạng hiện tại chưa được nhà cung cấp AI hỗ trợ (thử đổi VPN hoặc nhà cung cấp khác). Chi tiết: {message}"
            ),
        },
        401 => AiError::Unauthorized(message),
        403 if is_region_blocked => AiError::Rejected {
            status,
            message: format!(
                "Truy cập bị từ chối theo khu vực mạng (HTTP 403). Thử đổi VPN hoặc nhà cung cấp khác. Chi tiết: {message}"
            ),
        },
        403 => AiError::Unauthorized(message),
        402 => AiError::RateLimited(format!(
            "Tài khoản AI đã hết số dư / hết token (HTTP 402): {message}"
        )),
        404 => AiError::Rejected {
            status,
            message: format!(
                "Model không tồn tại hoặc đã ngừng hoạt động. Bấm \"Chọn model\" để lấy danh sách mới. ({message})"
            ),
        },
        429 if message.contains("limit: 0") => AiError::RateLimited(
            "gói hiện tại không có hạn mức cho model này (limit: 0). Mở \"Chọn model\" để xem các model đã thử thành công.".into(),
        ),
        429 if is_quota_exhausted => AiError::RateLimited(format!(
            "Tài khoản AI đã hết hạn mức / số dư (HTTP 429). Kiểm tra gói cước, nạp thêm credit hoặc đổi nhà cung cấp khác. Chi tiết: {message}"
        )),
        429 => AiError::RateLimited(message),
        500 => AiError::Transient {
            status,
            message: format!(
                "Máy chủ AI gặp lỗi nội bộ (HTTP 500). Thử lại sau ít phút hoặc đổi model khác. Chi tiết: {message}"
            ),
        },
        502..=504 => AiError::Transient {
            status,
            message: format!(
                "Máy chủ AI quá tải tạm thời (HTTP {status}). Thử lại sau ít phút hoặc đổi model khác. Chi tiết: {message}"
            ),
        },
        529 => AiError::Transient {
            status,
            message: format!(
                "Máy chủ AI đang quá tải (HTTP 529). Thử lại sau ít phút hoặc đổi model khác. Chi tiết: {message}"
            ),
        },
        _ => AiError::Rejected { status, message },
    })
}

fn ids<'a>(list: &'a Value, field: &'a str) -> impl Iterator<Item = String> + 'a {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(move |m| m[field].as_str().map(str::to_owned))
}

/// OpenAI lists every model it serves; only chat models can write a meeting note.
fn is_chat_model(id: &str) -> bool {
    const NOT_CHAT: [&str; 13] = [
        "embed",
        "tts",
        "whisper",
        "dall-e",
        "image",
        "audio",
        "realtime",
        "moderation",
        "transcribe",
        "search",
        "computer-use",
        "babbage",
        "davinci",
    ];
    let lower = id.to_ascii_lowercase();
    let include = lower.starts_with("gpt-")
        || lower.starts_with("chatgpt-")
        || (lower.starts_with('o') && lower.as_bytes().get(1).is_some_and(u8::is_ascii_digit));
    include && !NOT_CHAT.iter().any(|word| lower.contains(word))
}

/// Picks the newest replacement in the same model family (sonnet/opus/haiku, flash/pro, mini...).
pub fn pick_replacement(saved: &str, models: &[String]) -> Option<String> {
    const FAMILIES: [&str; 8] = [
        "opus",
        "sonnet",
        "haiku",
        "flash-lite",
        "flash",
        "pro",
        "nano",
        "mini",
    ];
    let saved_lower = saved.to_ascii_lowercase();
    let family = FAMILIES.iter().find(|&&f| saved_lower.contains(f)).copied();
    if let Some(fam) = family
        && let Some(found) = models.iter().find(|m| m.to_ascii_lowercase().contains(fam))
    {
        return Some(found.clone());
    }
    models.first().cloned()
}

/// Keeps only modern text/chat models so legacy versions don't clutter the picker.
pub fn is_modern_model(provider: Provider, id: &str) -> bool {
    let s = id.to_ascii_lowercase();
    match provider {
        Provider::Claude => {
            if s.contains("claude-2") || s.contains("claude-instant") {
                return false;
            }
            if s.contains("claude-3-") && !(s.contains("3-5") || s.contains("3-7")) {
                return false;
            }
            s.starts_with("claude-")
        }
        Provider::ChatGpt => {
            const SKIP: [&str; 7] = [
                "realtime",
                "audio",
                "transcribe",
                "tts",
                "image",
                "search-preview",
                "instruct",
            ];
            if SKIP.iter().any(|w| s.contains(w)) {
                return false;
            }
            s.starts_with("gpt-4o")
                || s.starts_with("gpt-4.1")
                || s.starts_with("gpt-5")
                || s.starts_with("gpt-6")
                || s.starts_with("o3")
                || s.starts_with("o4")
        }
        Provider::Gemini => {
            if s.contains("gemini-1.") || s == "gemini-pro" || s == "gemini-ultra" {
                return false;
            }
            const SKIP: [&str; 10] = [
                "embedding",
                "aqa",
                "imagen",
                "veo",
                "learnlm",
                "gemma",
                "tts",
                "native-audio",
                "robotics",
                "computer-use",
            ];
            if SKIP.iter().any(|w| s.contains(w)) {
                return false;
            }
            s.contains("gemini-2.0")
                || s.contains("gemini-2.5")
                || s.contains("gemini-3")
                || s.contains("gemini-4")
        }
    }
}

/// Filters a provider's model list to modern models, falling back to the raw list if empty.
pub fn filter_modern_models(provider: Provider, models: Vec<String>) -> Vec<String> {
    let filtered: Vec<String> = models
        .iter()
        .filter(|id| is_modern_model(provider, id))
        .cloned()
        .collect();
    if filtered.is_empty() {
        models
    } else {
        filtered
    }
}

/// All three providers put the human-readable text at `error.message`.
fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| body.chars().take(300).collect())
}

/// Writing style applied when summarizing transcripts, shared across all AI providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SummaryStyle {
    #[default]
    WorkEmail,
    AdministrativeNotice,
    CasualShare,
    ProductIntro,
    HowToGuide,
    CommunityNewsletter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryStyleInfo {
    pub id: SummaryStyle,
    pub label: &'static str,
    pub description: &'static str,
    pub before: &'static str,
    pub after: &'static str,
}

impl SummaryStyle {
    pub const ALL: [SummaryStyle; 6] = [
        SummaryStyle::WorkEmail,
        SummaryStyle::AdministrativeNotice,
        SummaryStyle::CasualShare,
        SummaryStyle::ProductIntro,
        SummaryStyle::HowToGuide,
        SummaryStyle::CommunityNewsletter,
    ];

    pub fn catalog() -> Vec<SummaryStyleInfo> {
        Self::ALL
            .into_iter()
            .map(|id| SummaryStyleInfo {
                id,
                label: id.label(),
                description: id.description(),
                before: id.example_before(),
                after: id.example_after(),
            })
            .collect()
    }

    pub fn example_before(self) -> &'static str {
        match self {
            SummaryStyle::WorkEmail => {
                "Mình muốn gửi thông tin về việc bản nháp đã được Lan gửi vào sáng nay. Mình nhờ bạn thực hiện việc kiểm tra bảng chi phí trước 15:00 thứ Năm; phần còn lại chưa cần duyệt."
            }
            SummaryStyle::AdministrativeNotice => {
                "Để phục vụ cho việc tổng hợp nhiệm vụ quý IV, Phòng Tổng hợp đề nghị các đơn vị thực hiện việc rà soát số liệu và tiến hành gửi báo cáo về Phòng Tổng hợp trước 16 giờ ngày 12/11/2026."
            }
            SummaryStyle::CasualShare => {
                "Hôm nay nhóm mình đã có một buổi trao đổi vô cùng hiệu quả và ý nghĩa nhằm mục đích thống nhất lịch bàn giao vào cuối tuần này để mọi người chủ động sắp xếp."
            }
            SummaryStyle::ProductIntro => {
                "Chúng tôi tự hào mang đến sổ bìa vải A5 giá 89.000đ/cuốn, lựa chọn vô cùng lý tưởng cho nhu cầu ghi chép. Giảm 10% cho đơn từ 3 cuốn đến hết ngày 15/11/2026."
            }
            SummaryStyle::HowToGuide => {
                "Trong trường hợp mã phản hồi là 429, việc thử lại yêu cầu cần được thực hiện sau ít nhất 30 giây. Việc thử lại không được thực hiện tự động với yêu cầu POST."
            }
            SummaryStyle::CommunityNewsletter => {
                "Mình rất vui mừng khi được chia sẻ với mọi người một thông tin vô cùng ý nghĩa: Chủ nhật này nhóm mình đổi sách lúc 9h ở thư viện phường. Ai có sách muốn đổi thì mang theo nhé."
            }
        }
    }

    pub fn example_after(self) -> &'static str {
        match self {
            SummaryStyle::WorkEmail => {
                "Lan đã gửi bản nháp sáng nay. Mình nhờ bạn kiểm tra bảng chi phí trước 15:00 thứ Năm; phần còn lại chưa cần duyệt."
            }
            SummaryStyle::AdministrativeNotice => {
                "Để tổng hợp nhiệm vụ quý IV, Phòng Tổng hợp đề nghị các đơn vị rà soát số liệu và gửi báo cáo về Phòng Tổng hợp trước 16 giờ ngày 12/11/2026."
            }
            SummaryStyle::CasualShare => {
                "Hôm nay nhóm đã chốt lịch bàn giao vào cuối tuần này để mọi người chủ động sắp xếp."
            }
            SummaryStyle::ProductIntro => {
                "Sổ bìa vải A5: 89.000đ/cuốn. Giảm 10% cho đơn từ 3 cuốn đến hết ngày 15/11/2026."
            }
            SummaryStyle::HowToGuide => {
                "Nếu mã phản hồi là 429, hãy đợi ít nhất 30 giây trước khi thử lại yêu cầu. Không tự động thử lại yêu cầu POST."
            }
            SummaryStyle::CommunityNewsletter => {
                "Chủ nhật này nhóm mình đổi sách lúc 9h ở thư viện phường. Ai có sách muốn đổi thì mang theo nhé."
            }
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SummaryStyle::WorkEmail => "Email công việc",
            SummaryStyle::AdministrativeNotice => "Thông báo hành chính",
            SummaryStyle::CasualShare => "Chia sẻ đời thường",
            SummaryStyle::ProductIntro => "Bài giới thiệu sản phẩm",
            SummaryStyle::HowToGuide => "Hướng dẫn thao tác",
            SummaryStyle::CommunityNewsletter => "Bản tin cộng đồng",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            SummaryStyle::WorkEmail => {
                "Lịch sự, trực tiếp. Dùng câu ngắn và nêu rõ quyết định, việc cần làm, người phụ trách và thời hạn nếu có căn cứ."
            }
            SummaryStyle::AdministrativeNotice => {
                "Trang trọng, dùng từ nhất quán. Làm rõ đối tượng áp dụng, thời điểm và điều kiện đã nêu."
            }
            SummaryStyle::CasualShare => {
                "Gần gũi, dùng từ thông dụng và câu ngắn. Giữ nguyên các thuật ngữ cần thiết."
            }
            SummaryStyle::ProductIntro => {
                "Nêu tính năng và lợi ích đã được nhắc đến. Giữ đúng mức độ chắc chắn của từng nhận định."
            }
            SummaryStyle::HowToGuide => {
                "Dùng động từ rõ nghĩa. Trình bày theo thứ tự các bước đã có, kèm điều kiện cần để thực hiện."
            }
            SummaryStyle::CommunityNewsletter => {
                "Rõ ràng, bình tĩnh. Đưa thông tin có ích cho người đọc lên trước, kèm thời gian và cách tham gia nếu cuộc họp có nêu."
            }
        }
    }

    /// Offline Vietnamese Writing Skills reference bundled directly into the app binary.
    pub fn skill_guide(self) -> &'static str {
        match self {
            SummaryStyle::WorkEmail => include_str!(
                "../prompts/vietnamese-humanizer/skills/humanizer-vi/references/business-writing.md"
            ),
            SummaryStyle::AdministrativeNotice => include_str!(
                "../prompts/vietnamese-humanizer/skills/humanizer-vi/references/administrative-writing.md"
            ),
            SummaryStyle::CasualShare => include_str!(
                "../prompts/vietnamese-humanizer/skills/humanizer-vi/references/conversational.md"
            ),
            SummaryStyle::ProductIntro => include_str!(
                "../prompts/vietnamese-humanizer/skills/humanizer-vi/references/marketing-writing.md"
            ),
            SummaryStyle::HowToGuide => include_str!(
                "../prompts/vietnamese-humanizer/skills/humanizer-vi/references/technical-writing.md"
            ),
            SummaryStyle::CommunityNewsletter => include_str!(
                "../prompts/vietnamese-humanizer/skills/humanizer-vi/references/social-writing.md"
            ),
        }
    }

    /// Shared offline preservation rules (keep facts, numbers, quotes, conditions intact).
    pub fn preservation_rules() -> &'static str {
        include_str!(
            "../prompts/vietnamese-humanizer/skills/humanizer-vi/references/preservation-rules.md"
        )
    }

    /// Vietnamese writing guidance injected into the summarization system prompt.
    pub fn prompt_rules(self) -> &'static str {
        match self {
            SummaryStyle::WorkEmail => {
                "Văn phong Email công việc: lịch sự, trực tiếp, tự nhiên như người đi làm viết tiếng Việt (tránh câu sáo rỗng). Dùng câu ngắn và nêu rõ quyết định, việc cần làm, người phụ trách và thời hạn nếu có căn cứ."
            }
            SummaryStyle::AdministrativeNotice => {
                "Văn phong Thông báo hành chính: trang trọng, khách quan, dùng từ nhất quán. Làm rõ đối tượng áp dụng, thời điểm và điều kiện đã nêu."
            }
            SummaryStyle::CasualShare => {
                "Văn phong Chia sẻ đời thường: gần gũi, dễ đọc, dùng từ thông dụng và câu ngắn tự nhiên. Giữ nguyên các thuật ngữ cần thiết."
            }
            SummaryStyle::ProductIntro => {
                "Văn phong Bài giới thiệu sản phẩm: nêu rõ tính năng và lợi ích đã được nhắc đến trong cuộc họp. Giữ đúng mức độ chắc chắn của từng nhận định, không phóng đại."
            }
            SummaryStyle::HowToGuide => {
                "Văn phong Hướng dẫn thao tác: dùng động từ rõ nghĩa, trực tiếp. Trình bày theo thứ tự các bước đã có, kèm điều kiện cần để thực hiện."
            }
            SummaryStyle::CommunityNewsletter => {
                "Văn phong Bản tin cộng đồng: rõ ràng, bình tĩnh, tự nhiên. Đưa thông tin có ích cho người đọc lên trước, kèm thời gian và cách tham gia nếu cuộc họp có nêu."
            }
        }
    }
}

/// Default provider, model names, and shared summary writing style. Keys live in `ApiKeys`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    pub default_provider: Provider,
    pub models: BTreeMap<Provider, String>,
    pub summary_style: SummaryStyle,
    pub auto_fallback: bool,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            default_provider: Provider::Claude,
            models: Provider::ALL
                .iter()
                .map(|p| (*p, p.default_model().to_owned()))
                .collect(),
            summary_style: SummaryStyle::default(),
            auto_fallback: true,
        }
    }
}

impl AiSettings {
    pub fn load(path: &Path) -> Self {
        let mut settings: Self = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // Migrate old/deprecated default IDs to current defaults.
        const STALE_DEFAULTS: [(Provider, &str); 4] = [
            (Provider::Claude, "claude-opus-5-5"),
            (Provider::ChatGpt, "gpt-6-astra"),
            (Provider::Gemini, "gemini-3.6-flash"),
            (Provider::Gemini, "gemini-2.5-flash"),
        ];
        for (provider, stale) in STALE_DEFAULTS {
            if settings.models.get(&provider).map(String::as_str) == Some(stale) {
                settings
                    .models
                    .insert(provider, provider.default_model().to_owned());
            }
        }
        settings
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::output::save_atomic(path, &bytes).map_err(|e| e.to_string())
    }

    pub fn model(&self, provider: Provider) -> &str {
        self.models
            .get(&provider)
            .map(String::as_str)
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(provider.default_model())
    }
}

/// API keys in a plain file the user chose over the Keychain. It sits in the app's data
/// folder, readable only by the user's account, and is never written anywhere else.
pub struct ApiKeys {
    path: std::path::PathBuf,
}

impl ApiKeys {
    pub fn at(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
        }
    }

    fn all(&self) -> Result<BTreeMap<Provider, String>, AiError> {
        match fs::read(&self.path) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| AiError::KeyFile(e.to_string()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(AiError::KeyFile(e.to_string())),
        }
    }

    fn write(&self, keys: &BTreeMap<Provider, String>) -> Result<(), AiError> {
        use std::io::Write;
        let fail = |e: std::io::Error| AiError::KeyFile(e.to_string());
        let bytes = serde_json::to_vec_pretty(keys).map_err(|e| AiError::KeyFile(e.to_string()))?;
        let tmp = self.path.with_extension("tmp");
        let mut opts = fs::OpenOptions::new();
        opts.create(true).write(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp).map_err(fail)?;
        file.write_all(&bytes).map_err(fail)?;
        fs::rename(&tmp, &self.path).map_err(fail)
    }

    pub fn get(&self, provider: Provider) -> Result<Option<String>, AiError> {
        Ok(self.all()?.remove(&provider).filter(|k| !k.is_empty()))
    }

    pub fn set(&self, provider: Provider, key: &str) -> Result<(), AiError> {
        let mut keys = self.all()?;
        keys.insert(provider, key.trim().to_owned());
        self.write(&keys)
    }

    pub fn remove(&self, provider: Provider) -> Result<(), AiError> {
        let mut keys = self.all()?;
        if keys.remove(&provider).is_some() {
            self.write(&keys)?;
        }
        Ok(())
    }

    /// Masked hints for the providers that have a key.
    pub fn hints(&self) -> Result<BTreeMap<Provider, String>, AiError> {
        Ok(self
            .all()?
            .into_iter()
            .filter(|(_, k)| !k.is_empty())
            .map(|(p, k)| (p, key_hint(&k)))
            .collect())
    }
}

/// What the settings screen may show: "sk-…abcd", never the key.
pub fn key_hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 10 {
        return "••••".to_owned();
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    use super::*;

    struct Seen {
        head: String,
        body: Value,
    }

    /// One-shot HTTP server: answers with `reply` and reports what it received.
    fn serve(status: u16, reply: Value) -> (String, mpsc::Receiver<Seen>) {
        serve_many(vec![(status, reply)])
    }

    /// Answers each request in turn with the next reply.
    fn serve_many(replies: Vec<(u16, Value)>) -> (String, mpsc::Receiver<Seen>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for (status, reply) in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut data = Vec::new();
                let mut buf = [0; 8192];
                let (head, length, start) = loop {
                    let n = stream.read(&mut buf).unwrap();
                    data.extend_from_slice(&buf[..n]);
                    if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        break (head, length, end + 4);
                    }
                };
                while data.len() < start + length {
                    let n = stream.read(&mut buf).unwrap();
                    data.extend_from_slice(&buf[..n]);
                }
                let body =
                    serde_json::from_slice(&data[start..start + length]).unwrap_or(Value::Null);
                let text = reply.to_string();
                let response = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                    text.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
                tx.send(Seen { head, body }).unwrap();
            }
        });
        (url, rx)
    }

    fn call(
        provider: Provider,
        model: &str,
        status: u16,
        reply: Value,
    ) -> (Result<String, AiError>, Seen) {
        let (url, rx) = serve(status, reply);
        let client = HttpClient::with_base_url(provider, model, "khoa-bi-mat", &url);
        let result = client.complete("hệ thống", "nội dung", &json!({ "type": "object" }));
        (result, rx.recv().unwrap())
    }

    #[test]
    fn claude_request_and_reply_shape() {
        let reply = json!({ "stop_reason": "end_turn", "content": [
            { "type": "thinking", "thinking": "" },
            { "type": "fallback", "from": {}, "to": {} },
            { "type": "text", "text": "{\"a\":1}" },
        ]});
        let (result, seen) = call(Provider::Claude, "claude-sonnet-4-5", 200, reply);
        assert_eq!(result.unwrap(), "{\"a\":1}");
        assert!(seen.head.starts_with("post /messages "));
        assert!(seen.head.contains("x-api-key: khoa-bi-mat"));
        assert!(seen.head.contains("anthropic-version: 2023-06-01"));
        assert_eq!(seen.body["system"][0]["text"], "hệ thống");
        assert_eq!(seen.body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(seen.body["output_config"]["format"]["type"], "json_schema");
    }

    #[test]
    fn claude_long_transcript_enables_ephemeral_prompt_cache() {
        let reply =
            json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": "{}" }] });
        let (url, seen) = serve(200, reply);
        let client = HttpClient::with_base_url(Provider::Claude, "claude-sonnet-5-5", "k", &url);
        let long_user = "nội dung cuộc họp dài ".repeat(200);
        client
            .complete("quy tắc hệ thống", &long_user, &json!({}))
            .unwrap();
        let req = seen.recv().unwrap();
        assert_eq!(req.body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(
            req.body["messages"][0]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
    }

    #[test]
    fn a_typed_in_older_claude_model_gets_no_fallback_parameter() {
        let reply =
            json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": "x" }] });
        let (_, seen) = call(Provider::Claude, "claude-haiku-4-5", 200, reply);
        assert!(seen.body.get("fallbacks").is_none());
        assert!(!seen.head.contains("anthropic-beta"));
    }

    #[test]
    fn chatgpt_request_and_reply_shape() {
        let reply = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": "ok", "refusal": null } }] });
        let (result, seen) = call(Provider::ChatGpt, "gpt-4.1-mini", 200, reply);
        assert_eq!(result.unwrap(), "ok");
        assert!(seen.head.starts_with("post /chat/completions "));
        assert!(seen.head.contains("authorization: bearer khoa-bi-mat"));
        assert_eq!(seen.body["max_completion_tokens"], 16000);
        assert_eq!(seen.body["messages"][0]["role"], "developer");
        assert_eq!(seen.body["response_format"]["json_schema"]["strict"], true);
    }

    #[test]
    fn gemini_request_and_reply_shape() {
        let reply = json!({ "candidates": [{ "finishReason": "STOP", "content": { "parts": [{ "text": "o" }, { "text": "k" }] } }] });
        let (result, seen) = call(Provider::Gemini, "gemini-2.5-flash", 200, reply);
        assert_eq!(result.unwrap(), "ok");
        assert!(
            seen.head
                .starts_with("post /models/gemini-2.5-flash:generatecontent ")
        );
        assert!(seen.head.contains("x-goog-api-key: khoa-bi-mat"));
        assert_eq!(
            seen.body["generationConfig"]["responseMimeType"],
            "application/json"
        );
        assert_eq!(
            seen.body["systemInstruction"]["parts"][0]["text"],
            "hệ thống"
        );
    }

    #[test]
    fn a_cut_off_answer_is_an_error_on_every_provider() {
        let cases = [
            (
                Provider::Claude,
                json!({ "stop_reason": "max_tokens", "content": [{ "type": "text", "text": "{" }] }),
            ),
            (
                Provider::ChatGpt,
                json!({ "choices": [{ "finish_reason": "length", "message": { "content": "{" } }] }),
            ),
            (
                Provider::Gemini,
                json!({ "candidates": [{ "finishReason": "MAX_TOKENS", "content": { "parts": [{ "text": "{" }] } }] }),
            ),
        ];
        for (provider, reply) in cases {
            let (result, _) = call(provider, "m", 200, reply);
            assert_eq!(result, Err(AiError::Truncated), "{provider:?}");
        }
    }

    #[test]
    fn a_refusal_is_reported_on_every_provider() {
        let cases = [
            (
                Provider::Claude,
                json!({ "stop_reason": "refusal", "stop_details": { "explanation": "lý do" }, "content": [] }),
            ),
            (
                Provider::ChatGpt,
                json!({ "choices": [{ "finish_reason": "stop", "message": { "content": null, "refusal": "lý do" } }] }),
            ),
            (
                Provider::Gemini,
                json!({ "promptFeedback": { "blockReason": "lý do" } }),
            ),
        ];
        for (provider, reply) in cases {
            let (result, _) = call(provider, "m", 200, reply);
            assert_eq!(
                result,
                Err(AiError::Refused("lý do".into())),
                "{provider:?}"
            );
        }
    }

    #[test]
    fn http_errors_keep_the_provider_message() {
        let body = json!({ "error": { "message": "sai key" } });
        let (result, _) = call(Provider::Claude, "m", 401, body.clone());
        assert_eq!(result, Err(AiError::Unauthorized("sai key".into())));
        let (url_429, _rx) = serve_many(vec![
            (429, body.clone()),
            (429, body.clone()),
            (429, body.clone()),
            (429, body.clone()),
        ]);
        let result = HttpClient::with_base_url(Provider::Gemini, "m", "k", &url_429).complete(
            "s",
            "u",
            &json!({}),
        );
        assert_eq!(result, Err(AiError::RateLimited("sai key".into())));
        let (result, _) = call(Provider::ChatGpt, "m", 400, body);
        assert_eq!(
            result,
            Err(AiError::Rejected {
                status: 400,
                message: "sai key".into()
            })
        );
    }

    fn list(provider: Provider, replies: Vec<Value>) -> (Result<Vec<String>, AiError>, Vec<Seen>) {
        let count = replies.len();
        let (url, rx) = serve_many(replies.into_iter().map(|r| (200, r)).collect());
        let result = HttpClient::with_base_url(provider, "m", "k", &url).list_models();
        (result, rx.iter().take(count).collect())
    }

    #[test]
    fn claude_models_follow_every_page() {
        let (models, seen) = list(
            Provider::Claude,
            vec![
                json!({ "data": [{ "id": "claude-opus-5-5" }], "has_more": true, "last_id": "claude-opus-5-5" }),
                json!({ "data": [{ "id": "claude-haiku-5-5" }], "has_more": false }),
            ],
        );
        assert_eq!(models.unwrap(), ["claude-opus-5-5", "claude-haiku-5-5"]);
        assert!(seen[0].head.starts_with("get /models?limit=1000 "));
        assert!(seen[0].head.contains("x-api-key: k"));
        assert!(seen[1].head.contains("after_id=claude-opus-5-5"));
    }

    #[test]
    fn openai_models_keep_only_chat_models() {
        let (models, seen) = list(
            Provider::ChatGpt,
            vec![json!({ "data": [
                { "id": "gpt-6-astra" }, { "id": "text-embedding-3-large" }, { "id": "gpt-6-luna" },
                { "id": "whisper-1" }, { "id": "gpt-4o-mini-tts" }, { "id": "dall-e-3" }, { "id": "o4-mini" },
            ]})],
        );
        assert_eq!(models.unwrap(), ["o4-mini", "gpt-6-luna", "gpt-6-astra"]);
        assert!(seen[0].head.contains("authorization: bearer k"));
    }

    #[test]
    fn gemini_models_need_generate_content_and_follow_pages() {
        let (models, seen) = list(
            Provider::Gemini,
            vec![
                json!({ "models": [
                { "name": "models/gemini-3.6-flash", "supportedGenerationMethods": ["generateContent", "countTokens"] },
                { "name": "models/text-embedding-005", "supportedGenerationMethods": ["embedContent"] },
            ], "nextPageToken": "p2" }),
                json!({ "models": [{ "name": "models/gemini-3.1-pro", "supportedGenerationMethods": ["generateContent"] }] }),
            ],
        );
        assert_eq!(models.unwrap(), ["gemini-3.6-flash", "gemini-3.1-pro"]);
        assert!(seen[0].head.contains("x-goog-api-key: k"));
        assert!(seen[1].head.contains("pagetoken=p2"));
    }

    #[test]
    fn a_bad_key_when_listing_models_is_explained() {
        let (url, _rx) = serve(401, json!({ "error": { "message": "sai key" } }));
        let result = HttpClient::with_base_url(Provider::Gemini, "m", "k", &url).list_models();
        assert_eq!(result, Err(AiError::Unauthorized("sai key".into())));
    }

    #[test]
    fn ping_only_needs_a_success_status() {
        let (url, _rx) = serve(200, json!({ "stop_reason": "max_tokens", "content": [] }));
        assert_eq!(
            HttpClient::with_base_url(Provider::Claude, "m", "k", &url).ping(),
            Ok(())
        );
    }

    #[test]
    fn model_probe_reports_failures_separately_from_unchecked_models() {
        let (url, seen) = serve(404, json!({ "error": { "message": "model not found" } }));
        let probe = HttpClient::with_base_url(Provider::Gemini, "saved", "k", &url)
            .probe_accessible_models(Some(&[]))
            .unwrap();

        assert_eq!(probe.checked, ["saved"]);
        assert!(probe.accessible.is_empty());
        assert!(
            seen.recv()
                .unwrap()
                .head
                .contains("/models/saved:generatecontent")
        );

        let (url, _seen) = serve(200, json!({}));
        let probe = HttpClient::with_base_url(Provider::Gemini, "", "k", &url)
            .probe_accessible_models(Some(&["available".into()]))
            .unwrap();
        assert_eq!(probe.checked, ["available"]);
        assert_eq!(probe.accessible, ["available"]);
    }

    #[test]
    fn keys_round_trip_in_a_file_only_the_user_can_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keys.json");
        let keys = ApiKeys::at(&path);
        assert_eq!(keys.get(Provider::Claude), Ok(None));
        keys.set(Provider::Claude, " sk-ant-1234567890abcd ")
            .unwrap();
        keys.set(Provider::Gemini, "AIzaSy-0987654321qqV0").unwrap();
        assert_eq!(
            keys.get(Provider::Claude).unwrap().as_deref(),
            Some("sk-ant-1234567890abcd")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(
            keys.hints()
                .unwrap()
                .get(&Provider::Gemini)
                .map(String::as_str),
            Some("AIz…qqV0")
        );
        keys.remove(Provider::Claude).unwrap();
        assert_eq!(keys.get(Provider::Claude), Ok(None));
        assert_eq!(keys.hints().unwrap().len(), 1);
    }

    #[test]
    fn the_hint_never_reveals_the_key() {
        assert_eq!(key_hint("sk-ant-1234567890abcd"), "sk-…abcd");
        assert_eq!(key_hint("short"), "••••");
    }

    #[test]
    fn settings_round_trip_and_blank_model_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai.json");
        assert_eq!(AiSettings::load(&path), AiSettings::default());
        let mut settings = AiSettings {
            default_provider: Provider::Gemini,
            ..Default::default()
        };
        settings.models.insert(Provider::Claude, "  ".into());
        settings.save(&path).unwrap();
        let loaded = AiSettings::load(&path);
        assert_eq!(loaded.default_provider, Provider::Gemini);
        assert_eq!(
            loaded.model(Provider::Claude),
            Provider::Claude.default_model()
        );
        assert!(
            !fs::read_to_string(&path)
                .unwrap()
                .to_lowercase()
                .contains("key")
        );
    }

    #[test]
    fn legacy_settings_without_summary_style_default_to_work_email() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai.json");
        fs::write(
            &path,
            r#"{"defaultProvider":"chatGpt","models":{"chatGpt":"gpt-4.1","gemini":"gemini-3.6-flash"}}"#,
        )
        .unwrap();
        let loaded = AiSettings::load(&path);
        assert_eq!(loaded.default_provider, Provider::ChatGpt);
        assert_eq!(loaded.model(Provider::ChatGpt), "gpt-4.1");
        assert_eq!(
            loaded.model(Provider::Gemini),
            Provider::Gemini.default_model()
        );
        assert_eq!(loaded.summary_style, SummaryStyle::WorkEmail);
    }

    #[test]
    fn summary_style_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai.json");
        let settings = AiSettings {
            summary_style: SummaryStyle::HowToGuide,
            ..Default::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(
            AiSettings::load(&path).summary_style,
            SummaryStyle::HowToGuide
        );
    }

    #[test]
    fn modern_model_filtering_keeps_current_and_drops_legacy() {
        assert!(is_modern_model(Provider::Claude, "claude-sonnet-4-5"));
        assert!(is_modern_model(
            Provider::Claude,
            "claude-haiku-4-5-20251001"
        ));
        assert!(is_modern_model(
            Provider::Claude,
            "claude-3-7-sonnet-latest"
        ));
        assert!(!is_modern_model(
            Provider::Claude,
            "claude-3-haiku-20240307"
        ));
        assert!(!is_modern_model(Provider::Claude, "claude-2.1"));

        assert!(is_modern_model(Provider::ChatGpt, "gpt-4o"));
        assert!(is_modern_model(Provider::ChatGpt, "gpt-4.1-mini"));
        assert!(is_modern_model(Provider::ChatGpt, "o4-mini"));
        assert!(!is_modern_model(
            Provider::ChatGpt,
            "gpt-4o-realtime-preview"
        ));
        assert!(!is_modern_model(Provider::ChatGpt, "gpt-3.5-turbo"));

        assert!(is_modern_model(Provider::Gemini, "gemini-2.5-flash"));
        assert!(is_modern_model(Provider::Gemini, "gemini-2.5-pro"));
        assert!(is_modern_model(Provider::Gemini, "gemini-2.0-flash"));
        assert!(!is_modern_model(Provider::Gemini, "gemini-1.5-pro"));
        assert!(!is_modern_model(Provider::Gemini, "gemini-2.5-flash-tts"));

        // Falls back to raw list if filtering would empty it.
        assert_eq!(
            filter_modern_models(Provider::Claude, vec!["claude-3-haiku".into()]),
            vec!["claude-3-haiku".to_owned()]
        );
    }

    #[test]
    fn limit_zero_quota_error_gives_actionable_hint() {
        let body = r#"{"error":{"message":"Quota exceeded for metric: free_tier_requests, limit: 0, model: gemini-4-carbon"}}"#;
        let err = check_status(429, body).unwrap_err();
        assert!(err.to_string().contains("limit: 0"));
        assert!(err.to_string().contains("Chọn model"));
    }

    #[test]
    fn validate_saved_model_suggests_same_family_replacement() {
        let (url, _) = serve(
            200,
            json!({
                "data": [
                    { "id": "claude-opus-5-5" },
                    { "id": "claude-sonnet-5-5" },
                    { "id": "claude-haiku-4-5" }
                ],
                "has_more": false
            }),
        );
        let client = HttpClient::with_base_url(Provider::Claude, "claude-sonnet-4-5", "k", &url);
        let res = client.validate_saved_model("claude-sonnet-4-5").unwrap();
        assert!(!res.ok);
        assert_eq!(res.suggestion.as_deref(), Some("claude-sonnet-5-5"));
        assert_eq!(res.models.len(), 3);
    }

    #[test]
    fn transient_503_retries_three_times_and_recovers() {
        let (url, seen) = serve_many(vec![
            (503, json!({ "error": { "message": "high demand" } })),
            (503, json!({ "error": { "message": "high demand" } })),
            (503, json!({ "error": { "message": "high demand" } })),
            (
                200,
                json!({ "candidates": [{ "content": { "parts": [{ "text": "OK" }] } }] }),
            ),
        ]);
        let client = HttpClient::with_base_url(Provider::Gemini, "gemini-3.8-flash", "k", &url);
        let text = client
            .complete("sys", "user", &json!({ "type": "object" }))
            .unwrap();
        assert_eq!(text, "OK");
        let mut count = 0;
        while seen.try_recv().is_ok() {
            count += 1;
        }
        assert_eq!(count, 4, "1 initial + 3 retries");
    }

    #[test]
    fn ping_retries_temporary_overload_and_recovers() {
        let (url, seen) = serve_many(vec![
            (503, json!({ "error": { "message": "high demand" } })),
            (503, json!({ "error": { "message": "high demand" } })),
            (
                200,
                json!({ "candidates": [{ "content": { "parts": [{ "text": "OK" }] } }] }),
            ),
        ]);
        let client = HttpClient::with_base_url(Provider::Gemini, "gemini-3.8-flash", "k", &url);
        client.ping().unwrap();
        let mut count = 0;
        while seen.try_recv().is_ok() {
            count += 1;
        }
        assert_eq!(count, 3, "ping retries temporary errors");
    }

    #[test]
    fn unauthorized_401_never_retries() {
        let (url, seen) = serve_many(vec![
            (401, json!({ "error": { "message": "invalid api key" } })),
            (
                200,
                json!({ "content": [{ "type": "text", "text": "OK" }] }),
            ),
        ]);
        let client = HttpClient::with_base_url(Provider::Claude, "claude-sonnet-5-5", "k", &url);
        let err = client.ping().unwrap_err();
        assert!(!err.is_transient());
        assert!(matches!(err, AiError::Unauthorized(_)));
        let mut count = 0;
        while seen.try_recv().is_ok() {
            count += 1;
        }
        assert_eq!(count, 1, "401 must not retry");
    }

    #[test]
    fn gemini_list_models_strips_prefix_and_excludes_non_chat_models() {
        let (url, _) = serve(
            200,
            json!({
                "models": [
                    { "name": "models/gemini-3.8-flash", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/gemini-2.5-flash-tts", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/gemini-live-2.5", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/nano-banana-pro", "supportedGenerationMethods": ["generateContent"] },
                    { "name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"] }
                ]
            }),
        );
        let client = HttpClient::with_base_url(Provider::Gemini, "m", "k", &url);
        let models = client.list_models().unwrap();
        assert_eq!(models, vec!["gemini-3.8-flash".to_owned()]);
    }
}

//! Native backend services wrapping `asr-core` directly (zero Tauri/IPC overhead).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use asr_core::ai::{AiAttachment, Provider};
use asr_core::deliverable::MeetingRow;
use asr_core::goodnotes_pdf::{EmbeddedImage, GoodnotesPdfOptions, GoodnotesPdfResult};
use asr_core::live_capture::LiveRecorder;
use asr_core::models::ModelStore;
use asr_core::transcriber::{self, LiveTranscriptChunk};
use asr_core::workspace::Workspace;
use asr_core::{Job, JobRunner, JobState, Paths, Queue};

#[derive(Clone)]
#[allow(dead_code)]
pub struct Backend {
    pub runner: JobRunner,
    pub workspace: Workspace,
    pub models: ModelStore,
    pub data_dir: PathBuf,
    pub output_dir: PathBuf,
    pub recordings_dir: PathBuf,
    pub live_recorder: Arc<Mutex<Option<LiveRecorder>>>,
    pub live_chunks: Arc<Mutex<Vec<LiveTranscriptChunk>>>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct McpClientStatus {
    pub id: String,
    pub name: String,
    pub asr_studio: bool,
    pub goodnotes: bool,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct McpStatusView {
    pub server_ready: bool,
    pub data_dir: String,
    pub goodnotes_url: String,
    pub config_json: String,
    pub clients: Vec<McpClientStatus>,
}

pub fn relaunch_app() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
        std::process::exit(0);
    }
}

pub fn detect_ram_gb() -> u64 {
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            && let Ok(s) = String::from_utf8(out.stdout)
            && let Ok(bytes) = s.trim().parse::<u64>()
        {
            return bytes / (1024 * 1024 * 1024);
        }
    }
    16
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn app_data_dir() -> PathBuf {
    let home = home_dir();
    #[cfg(target_os = "macos")]
    return home
        .join("Library")
        .join("Application Support")
        .join("com.asir.app");
    #[cfg(target_os = "windows")]
    return std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or(home)
        .join("com.asir.app");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return home.join(".local").join("share").join("com.asir.app");
}

pub fn models_dir() -> PathBuf {
    let home = home_dir();
    #[cfg(target_os = "macos")]
    return home
        .join("Library")
        .join("Application Support")
        .join("asr-studio")
        .join("models");
    #[cfg(target_os = "windows")]
    return std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or(home)
        .join("asr-studio")
        .join("models");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return home.join(".local").join("share").join("asr-studio").join("models");
}

pub fn output_dir() -> PathBuf {
    home_dir().join("Documents").join("ASR Studio")
}

impl Backend {
    pub fn start(on_queue: impl Fn(&Queue) + Send + Sync + 'static) -> Result<Self, String> {
        Self::start_at(app_data_dir(), output_dir(), on_queue)
    }

    pub(crate) fn start_at(
        data_dir: PathBuf,
        out_dir: PathBuf,
        on_queue: impl Fn(&Queue) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let recordings_dir = data_dir.join("recordings");
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::create_dir_all(&out_dir);
        let _ = std::fs::create_dir_all(&recordings_dir);

        let workspace = Workspace::at(&data_dir);
        let models = ModelStore::new(models_dir());
        let selected_model = workspace.asr_model();

        let load_store = models.clone();
        let load_ws = workspace.clone();
        let runner = JobRunner::start(
            Paths {
                data: data_dir.clone(),
                output: out_dir.clone(),
            },
            selected_model,
            move |model_id, language, style| {
                let profile = load_ws.resource_profile();
                let prompt = transcriber::transcription_prompt(
                    style,
                    transcriber::glossary_prompt(&load_ws.glossary()),
                );
                load_store.load_with_language(model_id, profile, prompt, language)
            },
            on_queue,
        )
        .map_err(|e| e.to_string())?;

        Ok(Self {
            runner,
            workspace,
            models,
            data_dir,
            output_dir: out_dir,
            recordings_dir,
            live_recorder: Arc::new(Mutex::new(None)),
            live_chunks: Arc::new(Mutex::new(Vec::new())),
        })
    }

    pub fn enqueue_paths(&self, paths: Vec<PathBuf>, group: Option<String>) -> Vec<String> {
        let style = self.workspace.transcription_style();
        paths
            .into_iter()
            .filter_map(|path| {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if asr_core::is_text_import(&path) {
                    self.runner
                        .import_text_in_group(path, None, group.clone())
                        .err()
                        .map(|e| format!("{name}: {e}"))
                } else {
                    self.runner
                        .enqueue_in_group_with_style(path, None, group.clone(), style)
                        .err()
                        .map(|e| format!("{name}: {e}"))
                }
            })
            .collect()
    }

    pub fn export_goodnotes_pdf(
        &self,
        id: Option<u64>,
        options: &GoodnotesPdfOptions,
        path: &Path,
    ) -> Result<GoodnotesPdfResult, String> {
        let (note, diagram, context_images) = if options.blank_template {
            (None, None, Vec::new())
        } else {
            let job_id = id.ok_or_else(|| "Thiếu ID bản ghi để xuất PDF Goodnotes".to_owned())?;
            let tr = self.runner.transcript(job_id)?;
            let mut imgs = Vec::new();
            if options.include_context_images
                && let Ok((_, attachments)) =
                    self.workspace.context_store().load_ai_attachments(job_id)
            {
                for att in attachments {
                    if let AiAttachment::Binary {
                        name,
                        mime_type,
                        base64,
                    } = att
                        && mime_type.starts_with("image/")
                    {
                        let stem = Path::new(&name)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or(&name)
                            .to_owned();
                        imgs.push(EmbeddedImage {
                            stem,
                            data_uri: format!("data:{mime_type};base64,{base64}"),
                        });
                    }
                }
            }
            (tr.note()?, tr.diagram()?, imgs)
        };
        asr_core::goodnotes_pdf::export_pdf(
            options,
            note.as_ref(),
            diagram.as_ref(),
            &context_images,
            path,
        )
    }

    pub fn active_provider(&self) -> Provider {
        let settings = self.workspace.ai_settings();
        if let Ok(hints) = self.workspace.key_hints() {
            if hints.contains_key(&settings.default_provider) {
                return settings.default_provider;
            }
            if let Some(p) = hints.keys().next() {
                return *p;
            }
        }
        settings.default_provider
    }

    pub fn mcp_status(&self) -> McpStatusView {
        let home = home_dir();
        let mcp_dir = home.join("tools").join("asr-studio-mcp");
        #[cfg(target_os = "windows")]
        let python_path = mcp_dir.join(".venv").join("Scripts").join("python.exe");
        #[cfg(not(target_os = "windows"))]
        let python_path = mcp_dir.join(".venv").join("bin").join("python");
        let server_path = mcp_dir.join("server.py");
        let server_ready = python_path.exists() && server_path.exists();
        let data_dir = self.output_dir.display().to_string();
        let goodnotes_url = "https://claude-mcp-api.ml.goodnotes.com/mcp".to_owned();

        let config_json = serde_json::to_string_pretty(&serde_json::json!({
            "mcpServers": {
                "asr-studio": {
                    "command": python_path.display().to_string(),
                    "args": [server_path.display().to_string()],
                    "env": { "ASR_STUDIO_DIR": data_dir }
                },
                "goodnotes": { "url": goodnotes_url }
            }
        }))
        .unwrap_or_default();

        let (_, agy_asr, agy_gn) = check_json_mcp(&home.join(".gemini/config/mcp_config.json"));
        let (_, cd_asr, cd_gn) = check_json_mcp(&claude_desktop_config_path(&home));
        let (_, cc_asr, cc_gn) = check_json_mcp(&home.join(".claude.json"));
        let codex_raw =
            std::fs::read_to_string(home.join(".codex/config.toml")).unwrap_or_default();
        let codex_asr = codex_raw.contains("mcp_servers.asr-studio")
            || codex_raw.contains("mcp_servers.\"asr-studio\"");
        let codex_gn = codex_raw.contains("mcp_servers.goodnotes");

        McpStatusView {
            server_ready,
            data_dir,
            goodnotes_url,
            config_json,
            clients: vec![
                McpClientStatus {
                    id: "antigravity".into(),
                    name: "Antigravity".into(),
                    asr_studio: agy_asr,
                    goodnotes: agy_gn,
                },
                McpClientStatus {
                    id: "claude_desktop".into(),
                    name: "Claude Desktop".into(),
                    asr_studio: cd_asr,
                    goodnotes: cd_gn,
                },
                McpClientStatus {
                    id: "claude_code".into(),
                    name: "Claude Code".into(),
                    asr_studio: cc_asr,
                    goodnotes: cc_gn,
                },
                McpClientStatus {
                    id: "codex".into(),
                    name: "Codex".into(),
                    asr_studio: codex_asr,
                    goodnotes: codex_gn,
                },
            ],
        }
    }

    pub fn install_mcp_client(&self, client: &str) -> Result<McpStatusView, String> {
        let home = home_dir();
        let mcp_dir = home.join("tools").join("asr-studio-mcp");
        #[cfg(target_os = "windows")]
        let python_path = mcp_dir.join(".venv").join("Scripts").join("python.exe");
        #[cfg(not(target_os = "windows"))]
        let python_path = mcp_dir.join(".venv").join("bin").join("python");
        let server_path = mcp_dir.join("server.py");
        let data_dir = self.output_dir.display().to_string();

        if client == "all" {
            for c in ["antigravity", "claude_desktop", "claude_code", "codex"] {
                install_one_mcp(&home, &python_path, &server_path, &data_dir, c)?;
            }
        } else {
            install_one_mcp(&home, &python_path, &server_path, &data_dir, client)?;
        }
        Ok(self.mcp_status())
    }
}

pub fn job_display_name(job: &Job) -> String {
    job.title.clone().unwrap_or_else(|| {
        job.source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("Bản ghi #{}", job.id))
    })
}

pub fn job_status_label(state: &JobState) -> String {
    match state {
        JobState::Queued => "Đang chờ".into(),
        JobState::Running { percent, .. } => format!("Đang chép {percent}%"),
        JobState::Done { .. } => "Đã xong".into(),
        JobState::Failed { .. } => "Lỗi".into(),
        JobState::Cancelled => "Đã huỷ".into(),
    }
}

pub fn strip_html_tags(s: &str) -> String {
    let with_nl = s
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n");
    let mut out = String::with_capacity(with_nl.len());
    let mut in_tag = false;
    for ch in with_nl.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_owned()
}

pub fn note_value_to_meeting_rows(note: &serde_json::Value) -> Vec<MeetingRow> {
    note.get("rows")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|r| MeetingRow {
                    title: strip_html_tags(r.get("title").and_then(|v| v.as_str()).unwrap_or("")),
                    agreed: strip_html_tags(r.get("agreed").and_then(|v| v.as_str()).unwrap_or("")),
                    note: strip_html_tags(r.get("note").and_then(|v| v.as_str()).unwrap_or("")),
                    fields: r
                        .get("fields")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn note_value_to_markdown(title: &str, note: &serde_json::Value) -> String {
    let mut out = format!("# {title}\n\n");
    if let Some(intro) = note.get("intro").and_then(|v| v.as_str()) {
        let clean = strip_html_tags(intro);
        if !clean.is_empty() {
            out.push_str(&clean);
            out.push_str("\n\n");
        }
    }
    if let Some(disc) = note.get("discussion").and_then(|v| v.as_array())
        && !disc.is_empty()
    {
        out.push_str("## Thảo luận chính\n");
        for d in disc {
            if let Some(s) = d.as_str() {
                out.push_str(&format!("- {}\n", strip_html_tags(s)));
            }
        }
        out.push('\n');
    }
    if let Some(rows) = note.get("rows").and_then(|v| v.as_array())
        && !rows.is_empty()
    {
        out.push_str("## Nội dung thống nhất\n\n");
        for (i, r) in rows.iter().enumerate() {
            let t = strip_html_tags(r.get("title").and_then(|v| v.as_str()).unwrap_or(""));
            let a = strip_html_tags(r.get("agreed").and_then(|v| v.as_str()).unwrap_or(""));
            let n = strip_html_tags(r.get("note").and_then(|v| v.as_str()).unwrap_or(""));
            out.push_str(&format!("### {}. {t}\n{a}\n", i + 1));
            if !n.is_empty() {
                out.push_str(&format!("> Ghi chú: {n}\n"));
            }
            out.push('\n');
        }
    }
    if let Some(actions) = note.get("actions").and_then(|v| v.as_array())
        && !actions.is_empty()
    {
        out.push_str("## Action Items\n");
        for a in actions {
            let task = a.get("task").and_then(|v| v.as_str()).unwrap_or("");
            out.push_str(&format!("- [ ] {task}\n"));
        }
        out.push('\n');
    }
    if let Some(pending) = note.get("pending").and_then(|v| v.as_array())
        && !pending.is_empty()
    {
        out.push_str("## Điểm chờ xác nhận\n");
        for p in pending {
            let t = p
                .get("row")
                .and_then(|r| r.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let reason = p.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            out.push_str(&format!("- **{t}:** {reason}\n"));
        }
    }
    out
}

fn inline_md_to_html(raw: &str) -> String {
    // Preserve existing simple HTML tags like <b>/<br>/<a>; otherwise render **bold**, [label](url), and newlines.
    if raw.contains("<b>") || raw.contains("<br>") || raw.contains("<a ") {
        return raw.to_owned();
    }
    let mut s = raw
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    // Convert **bold** -> <b>bold</b>
    while let Some(start) = s.find("**") {
        let rest = &s[start + 2..];
        let Some(end) = rest.find("**") else { break };
        let inner = rest[..end].to_owned();
        s.replace_range(start..start + 2 + end + 2, &format!("<b>{inner}</b>"));
    }
    // Convert [label](https://...) -> <a href="...">label</a>
    let mut out = String::with_capacity(s.len());
    let mut rem = s.as_str();
    while let Some(lb) = rem.find('[') {
        out.push_str(&rem[..lb]);
        let after_lb = &rem[lb + 1..];
        if let Some(rb) = after_lb.find("](") {
            let label = &after_lb[..rb];
            let after_mid = &after_lb[rb + 2..];
            if let Some(rp) = after_mid.find(')') {
                let url = &after_mid[..rp];
                if url.starts_with("http://") || url.starts_with("https://") {
                    out.push_str(&format!(r#"<a href="{url}">{label}</a>"#));
                    rem = &after_mid[rp + 1..];
                    continue;
                }
            }
        }
        out.push('[');
        rem = after_lb;
    }
    out.push_str(rem);
    out.replace('\n', "<br>")
}

pub fn note_value_to_email_html(note: &serde_json::Value) -> String {
    let mut body = String::new();
    if let Some(g) = note.get("greeting").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        body.push_str(&format!("<p><b>{}</b></p>", inline_md_to_html(g.trim())));
    }
    if let Some(intro) = note.get("intro").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        body.push_str(&format!("<p>{}</p>", inline_md_to_html(intro.trim())));
    }
    if let Some(sum) = note.get("summary").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        body.push_str(&format!("<p><b>Tóm tắt:</b> {}</p>", inline_md_to_html(sum.trim())));
    }
    if let Some(disc) = note.get("discussion").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        body.push_str("<p><b>Nội dung trao đổi chính:</b></p><ul>");
        for item in disc {
            if let Some(line) = item.as_str() {
                body.push_str(&format!("<li>{}</li>", inline_md_to_html(line)));
            }
        }
        body.push_str("</ul>");
    }
    let mut rows_html = String::new();
    if let Some(rows) = note.get("rows").or_else(|| note.get("items")).and_then(|v| v.as_array()) {
        for (i, r) in rows.iter().enumerate() {
            let bg = if i % 2 == 0 { "#FFFFFF" } else { "#F3F5F7" };
            let t = inline_md_to_html(r.get("title").and_then(|v| v.as_str()).unwrap_or(""));
            let a = inline_md_to_html(r.get("agreed").and_then(|v| v.as_str()).unwrap_or(""));
            let n = inline_md_to_html(r.get("note").and_then(|v| v.as_str()).unwrap_or(""));
            rows_html.push_str(&format!(
                r#"<tr style="background:{bg}"><td style="border:1px solid #d9d9d9;padding:6px 10px">{}</td><td style="border:1px solid #d9d9d9;padding:6px 10px">{t}</td><td style="border:1px solid #d9d9d9;padding:6px 10px">{a}</td><td style="border:1px solid #d9d9d9;padding:6px 10px">{n}</td></tr>"#,
                i + 1
            ));
        }
    }
    if !rows_html.is_empty() {
        body.push_str(&format!(
            r#"<table style="border-collapse:collapse;width:100%"><thead><tr><th style="background:#2F5D46;color:#fff;padding:6px 10px">#</th><th style="background:#2F5D46;color:#fff;padding:6px 10px">Hạng mục</th><th style="background:#2F5D46;color:#fff;padding:6px 10px">Nội dung thống nhất</th><th style="background:#2F5D46;color:#fff;padding:6px 10px">Ghi chú</th></tr></thead><tbody>{rows_html}</tbody></table>"#
        ));
    }
    if let Some(acts) = note.get("actions").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        body.push_str("<p><b>Việc cần làm:</b></p><ul>");
        for a in acts {
            let task = inline_md_to_html(a.get("task").and_then(|v| v.as_str()).unwrap_or(""));
            let owner = a.get("owner").and_then(|v| v.as_str()).unwrap_or("").trim();
            let due = a.get("deadline").or_else(|| a.get("due")).and_then(|v| v.as_str()).unwrap_or("").trim();
            let mut line = task;
            if !owner.is_empty() {
                line.push_str(&format!(" — <b>@{owner}</b>"));
            }
            if !due.is_empty() {
                line.push_str(&format!(" (Hạn: {due})"));
            }
            body.push_str(&format!("<li>{line}</li>"));
        }
        body.push_str("</ul>");
    }
    format!(r#"<!doctype html><html lang="vi"><meta charset="utf-8"><body style="font-family:-apple-system,BlinkMacSystemFont,sans-serif;font-size:14px;line-height:1.5">{body}</body></html>"#)
}

/// On macOS, mounts a downloaded `.dmg`, replaces the `.app` in `/Applications`, unmounts, and returns the installed path.
#[cfg(target_os = "macos")]
pub fn install_macos_update_dmg(dmg_path: &Path) -> Result<PathBuf, String> {
    let ext = dmg_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "dmg" {
        return Err("Không phải file .dmg".into());
    }
    let mnt = std::env::temp_dir().join(format!("asir-upd-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&mnt);
    let attach = std::process::Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-quiet", "-mountpoint"])
        .arg(&mnt)
        .arg(dmg_path)
        .status()
        .map_err(|e| format!("hdiutil attach lỗi: {e}"))?;
    if !attach.success() {
        let _ = std::fs::remove_dir_all(&mnt);
        return Err("Không mount được file .dmg cập nhật.".into());
    }
    let found_app = std::fs::read_dir(&mnt)
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        });
    let res = if let Some(src_app) = found_app {
        let app_name = src_app
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("A-Sir-Rune.app");
        let dest = PathBuf::from("/Applications").join(app_name);
        let status = std::process::Command::new("ditto")
            .arg(&src_app)
            .arg(&dest)
            .status()
            .map_err(|e| format!("ditto lỗi: {e}"))?;
        if status.success() {
            Ok(dest)
        } else {
            Err("Không ghi đè được vào /Applications (cần quyền ghi).".into())
        }
    } else {
        Err("Không tìm thấy gói .app trong file .dmg.".into())
    };
    let _ = std::process::Command::new("hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mnt)
        .status();
    let _ = std::fs::remove_dir_all(&mnt);
    res
}

fn claude_desktop_config_path(home: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Claude/claude_desktop_config.json");
        }
        return home.join("AppData/Roaming/Claude/claude_desktop_config.json");
    }
    #[cfg(not(target_os = "windows"))]
    home.join("Library/Application Support/Claude/claude_desktop_config.json")
}

fn check_json_mcp(path: &Path) -> (bool, bool, bool) {
    if !path.exists() {
        return (false, false, false);
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (true, false, false);
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (true, false, false);
    };
    let servers = val.get("mcpServers").and_then(|v| v.as_object());
    (
        true,
        servers.is_some_and(|m| m.contains_key("asr-studio")),
        servers.is_some_and(|m| m.contains_key("goodnotes")),
    )
}

fn install_one_mcp(
    home: &Path,
    python_path: &Path,
    server_path: &Path,
    data_dir: &str,
    client: &str,
) -> Result<(), String> {
    if client == "codex" {
        let dir = home.join(".codex");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let cfg = dir.join("config.toml");
        let mut content = std::fs::read_to_string(&cfg).unwrap_or_default();
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        if !content.contains("mcp_servers.asr-studio")
            && !content.contains("mcp_servers.\"asr-studio\"")
        {
            content.push_str(&format!(
                "\n[mcp_servers.asr-studio]\ncommand = \"{}\"\nargs = [\"{}\"]\n\n[mcp_servers.asr-studio.env]\nASR_STUDIO_DIR = \"{}\"\n",
                esc(&python_path.display().to_string()),
                esc(&server_path.display().to_string()),
                esc(data_dir),
            ));
        }
        if !content.contains("mcp_servers.goodnotes") {
            content.push_str(
                "\n[mcp_servers.goodnotes]\nurl = \"https://claude-mcp-api.ml.goodnotes.com/mcp\"\n",
            );
        }
        return std::fs::write(&cfg, content).map_err(|e| e.to_string());
    }
    let (target, include_gn) = match client {
        "antigravity" => (home.join(".gemini/config/mcp_config.json"), true),
        "claude_desktop" => (claude_desktop_config_path(home), false),
        "claude_code" => (home.join(".claude.json"), true),
        other => return Err(format!("Không hỗ trợ client: {other}")),
    };
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let mut root: serde_json::Value = std::fs::read_to_string(&target)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if !root.is_object() {
        root = serde_json::json!({});
    }
    let servers = root
        .as_object_mut()
        .unwrap()
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    if !servers.is_object() {
        *servers = serde_json::json!({});
    }
    let map = servers.as_object_mut().unwrap();
    map.insert(
        "asr-studio".into(),
        serde_json::json!({
            "command": python_path.display().to_string(),
            "args": [server_path.display().to_string()],
            "env": { "ASR_STUDIO_DIR": data_dir }
        }),
    );
    if include_gn {
        map.insert(
            "goodnotes".into(),
            if client == "claude_code" {
                serde_json::json!({ "type": "http", "url": "https://claude-mcp-api.ml.goodnotes.com/mcp" })
            } else {
                serde_json::json!({ "url": "https://claude-mcp-api.ml.goodnotes.com/mcp" })
            },
        );
    }
    let formatted = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    std::fs::write(&target, format!("{formatted}\n")).map_err(|e| e.to_string())
}

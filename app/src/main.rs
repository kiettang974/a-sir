//! A-Sir on Rune: native GPU UI over `asr-core`.
//! Step 1 scaffold: queue list read from the app's `jobs.json` + transcript reader.
//! The Tauri version stays on `dev`; port its commands from `git show dev:app/src/main.rs`.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use asr_core::{Job, JobState};
use rune::tok::{self, radius, space, type_};
use rune::{AppSpec, Cx, El, col, el, row, text};

struct Entry {
    id: u64,
    name: String,
    txt: Option<PathBuf>,
}

#[derive(Default)]
struct State {
    jobs: Vec<Entry>,
    selected: Option<u64>,
    transcript: String,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    return home().join("Library").join("Application Support").join("com.asir.app");
    #[cfg(target_os = "windows")]
    return std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home).join("com.asir.app");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return home().join(".local").join("share").join("com.asir.app");
}

fn load_jobs() -> Vec<Entry> {
    let bytes = std::fs::read(data_dir().join("jobs.json")).unwrap_or_default();
    let jobs: Vec<Job> = serde_json::from_slice(&bytes).unwrap_or_default();
    jobs.into_iter()
        .map(|j| Entry {
            id: j.id,
            name: j.title.clone().unwrap_or_else(|| {
                j.source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
            }),
            txt: match j.state {
                JobState::Done { txt, .. } => Some(txt),
                _ => None,
            },
        })
        .collect()
}

fn init() -> State {
    State { jobs: load_jobs(), ..State::default() }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(cx.system_dark());
    let mut list = col().key("queue").w(280.0).h_full().padding(space::S3).gap(space::S1).fill(t.card)
        .child(text("Bản ghi").font(type_::TITLE).color(t.text));
    for e in &s.jobs {
        let id = e.id;
        let txt = e.txt.clone();
        let picked = s.selected == Some(id);
        list = list.child(
            row().key(format!("job-{id}")).role("button").label(e.name.clone()).focusable(true)
                .px(space::S2).py(space::S1).radius(radius::MD)
                .fill(if picked { t.hover } else { t.card })
                .child(text(e.name.clone()).font(type_::BODY).color(t.text))
                .on_press(move |s: &mut State| {
                    s.selected = Some(id);
                    s.transcript = txt
                        .as_ref()
                        .and_then(|p| std::fs::read_to_string(p).ok())
                        .unwrap_or_else(|| "Bản ghi chưa chép xong".into());
                }),
        );
    }
    let body = el().key("reader").grow(1.0).h_full().padding(space::S6).child(
        text(if s.transcript.is_empty() { "Chọn một bản ghi".to_string() } else { s.transcript.clone() })
            .font(type_::BODY)
            .color(t.text_secondary),
    );
    row().w_full().h_full().fill(t.bg).child(list).child(body)
}

fn main() {
    rune::run(AppSpec::<State>::new("A-Sir", (1120.0, 760.0), init, view));
}

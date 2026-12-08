//! A-Sir on Rune: 100% pure Rust GPU desktop application over `asr-core`.

#![forbid(unsafe_code)]

mod backend;
mod icons;
mod state;
mod views;

use std::sync::{Arc, Mutex, OnceLock};

use asr_core::Queue;
use rune::{App, AppHandle, AppSpec};

use crate::backend::Backend;
use crate::state::{MainView, RecordTab, SettingsTab, State};

static INIT_BACKEND: OnceLock<Backend> = OnceLock::new();

fn init_state() -> State {
    let backend = INIT_BACKEND
        .get()
        .expect("backend must be initialized before App::new")
        .clone();
    State::new(backend)
}

const SCENES: &[(&str, fn(&mut State))] = &[
    ("note", |s| {
        s.view = MainView::Records;
        s.record_tab = RecordTab::Note;
    }),
    ("goodnotes", |s| {
        s.view = MainView::Records;
        s.record_tab = RecordTab::Note;
        s.goodnotes.open = true;
    }),
    ("diagram", |s| {
        s.view = MainView::Records;
        s.record_tab = RecordTab::Diagram;
        s.rebuild_diagram_pixels();
    }),
    ("context", |s| {
        s.view = MainView::Records;
        s.record_tab = RecordTab::Context;
    }),
    ("settings-mcp", |s| {
        s.view = MainView::Settings;
        s.settings_tab = SettingsTab::Mcp;
        s.refresh_settings();
    }),
    ("settings-minutes", |s| {
        s.view = MainView::Settings;
        s.settings_tab = SettingsTab::Minutes;
        s.refresh_settings();
    }),
    ("live", |s| {
        s.view = MainView::LiveRecording;
    }),
];

fn main() {
    let handle_slot: Arc<Mutex<Option<AppHandle<State>>>> = Arc::new(Mutex::new(None));
    let cb_slot = handle_slot.clone();

    let backend = Backend::start(move |queue: &Queue| {
        let jobs = queue.jobs.to_vec();
        let groups = queue.groups.to_vec();
        let paused = queue.paused;
        let busy = queue.busy;
        if let Ok(guard) = cb_slot.lock()
            && let Some(ref handle) = *guard
        {
            handle.update(move |s, _| {
                let prev_selected = s.selected_job;
                s.sync_jobs(jobs);
                s.groups = groups;
                s.paused = paused;
                s.busy = busy;
                if prev_selected.is_some() && s.selected_job.is_some() {
                    s.reload_selected();
                }
            });
        }
    })
    .expect("không khởi động được A-Sir backend");

    let _ = INIT_BACKEND.set(backend);
    let mut spec = AppSpec::<State>::new("A-Sir", (1200.0, 780.0), init_state, views::root_view);
    spec.min_size = Some((960.0, 620.0));
    spec.scenes = SCENES;
    spec.setup = Some(|s, waker| {
        s.waker = Some(waker);
    });
    spec.poll = Some(|s, _t, _tx| {
        // Keep audio player playhead & active transcript line refreshed while playing.
        s.audio_player.as_ref().is_some_and(|p| p.is_playing())
    });
    let app = App::new(spec);

    let handle = app.handle();
    *handle_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
    let h_for_state = handle.clone();
    handle.update(move |s, _| {
        s.handle = Some(h_for_state);
    });

    app.run();
}

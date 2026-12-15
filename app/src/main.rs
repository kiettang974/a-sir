//! A-Sir on Rune: 100% pure Rust GPU desktop application over `asr-core`.

#![forbid(unsafe_code)]

mod backend;
mod chat_preview;
mod diagram_ui;
mod features;
mod icons;
mod loader_anim;
mod state;
mod views;

use std::sync::{Arc, Mutex, OnceLock};

use asr_core::Queue;
use rune::{App, AppHandle, AppSpec, Key, KeyEvent, Tx};

use crate::backend::Backend;
use crate::state::{MainView, RecordTab, SettingsTab, State};

fn handle_global_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    if s.tour_open {
        if key.key == Key::Right {
            if s.tour_step + 1 >= 5 {
                s.tour_open = false;
                s.tour_step = 0;
            } else {
                s.tour_step += 1;
                s.view = MainView::Records;
            }
            return true;
        }
        if key.key == Key::Left {
            s.tour_step = s.tour_step.saturating_sub(1);
            s.view = MainView::Records;
            return true;
        }
    }
    if key.is_command('k') {
        s.view = MainView::Records;
        s.search_open = true;
        tx.focus("queue-search", true);
        return true;
    }
    if key.key == Key::Escape {
        if s.diagram_fullscreen {
            s.diagram_fullscreen = false;
            s.rebuild_diagram_pixels();
            return true;
        }
        if s.tour_open {
            s.tour_open = false;
            return true;
        }
        if s.onboarding_open {
            s.dismiss_onboarding();
            return true;
        }
        let mut closed = false;
        for flag in [
            &mut s.diagram_strategy_open,
            &mut s.diagram_uncertainty_open,
            &mut s.diagram_export_open,
            &mut s.note_export_open,
            &mut s.note_prov_open,
            &mut s.note_prof_open,
            &mut s.ai_clean_prov_open,
            &mut s.rename_open,
            &mut s.new_group_open,
        ] {
            if *flag {
                *flag = false;
                closed = true;
            }
        }
        if s.menu_job_id.take().is_some()
            || s.menu_group.take().is_some()
            || s.tr_editing_line.take().is_some()
            || s.ai_clean_editing_idx.take().is_some()
            || s.diagram_editing_node.take().is_some()
        {
            closed = true;
        }
        return closed;
    }
    false
}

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
    spec.poll = Some(|s, _t, tx| {
        // Keep audio player playhead & animated 5-stage process loader running smoothly (~20fps).
        let chat_busy = views::pump_chat_actions(s);
        let changed = s.poll_documents();
        let active = s.audio_player.as_ref().is_some_and(|p| p.is_playing()) || s.working_msg.is_some() || chat_busy;
        if active {
            tx.wake_after(std::time::Duration::from_millis(50));
        } else if s.selected_job.is_some() || s.view == state::MainView::Tasks {
            tx.wake_after(std::time::Duration::from_secs(2));
        }
        active || changed
    });
    let app = App::new(spec).on_key_capture(handle_global_key);

    let handle = app.handle();
    *handle_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
    let h_for_state = handle.clone();
    handle.update(move |s, _| {
        s.handle = Some(h_for_state);
    });

    app.run();
}

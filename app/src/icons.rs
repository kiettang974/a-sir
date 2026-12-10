//! Exact SVG icon registry ported from Tauri `ui/src/icons.ts`.
//! All icons use a 16x16 viewBox, 1.6px rounded stroke, rasterized once at 2x Retina
//! and GPU-tinted on the fly with `El::pixels_tint(color)`.

use std::collections::HashMap;
use std::sync::OnceLock;

use rune::{Color, El, Pixels, SurfaceFit, el};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum Icon {
    Plus,
    Mic,
    Sliders,
    Pause,
    Stop,
    Play,
    PlaySm,
    Trash,
    Copy,
    FileText,
    Table,
    Summary,
    Sync,
    Diagram,
    Folder,
    FolderPlus,
    Merge,
    Search,
    Close,
    Sun,
    Moon,
    Mobile,
    Edit,
    Expand,
    Shrink,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ChevronDown,
    ChevronRight,
    More,
}

const ICON_PATHS: &[(Icon, &str)] = &[
    (Icon::Plus, r#"<path d="M8 3.2v9.6M3.2 8h9.6"/>"#),
    (Icon::Mic, r#"<rect x="5.7" y="2.3" width="4.6" height="7.4" rx="2.3"/><path d="M3.6 7.8a4.4 4.4 0 0 0 8.8 0M8 12.2v1.8M5.8 14h4.4"/>"#),
    (Icon::Sliders, r#"<path d="M2.5 4.5h11M2.5 11.5h11"/><circle cx="5.5" cy="4.5" r="1.6"/><circle cx="10.5" cy="11.5" r="1.6"/>"#),
    (Icon::Pause, r#"<path d="M5.5 3.5v9M10.5 3.5v9"/>"#),
    (Icon::Stop, r##"<rect x="4.2" y="4.2" width="7.6" height="7.6" rx="1" fill="#ffffff" stroke="none"/>"##),
    (Icon::Play, r##"<path d="M5 3.4l7.4 4.6L5 12.6Z" fill="#ffffff" stroke="none"/>"##),
    (Icon::PlaySm, r##"<path d="M5.5 4.2l6.2 3.8-6.2 3.8Z" fill="#ffffff" stroke="none"/>"##),
    (Icon::Trash, r#"<path d="M3.2 4.5h9.6M6 4.5V3.1c0-.4.3-.7.7-.7h2.6c.4 0 .7.3.7.7v1.4M4.6 4.5l.6 8.3c0 .5.4.9.9.9h3.8c.5 0 .9-.4.9-.9l.6-8.3"/>"#),
    (Icon::Copy, r#"<rect x="5.6" y="5.6" width="7.6" height="7.6" rx="1.4"/><path d="M3.6 10.4H3.2a1.2 1.2 0 0 1-1.2-1.2V3.2A1.2 1.2 0 0 1 3.2 2h6a1.2 1.2 0 0 1 1.2 1.2v.4"/>"#),
    (Icon::FileText, r#"<path d="M4 2.2h5.2L12.5 5.5v8.3a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1Z"/><path d="M9 2.4v3.3h3.3M5.5 8.4h5M5.5 11.2h3.4"/>"#),
    (Icon::Table, r#"<rect x="2.4" y="3" width="11.2" height="10" rx="1.4"/><path d="M2.4 6.5h11.2M6.4 6.5V13"/>"#),
    (Icon::Summary, r#"<path d="M3.2 4h9.6M3.2 8h9.6M3.2 12h6"/>"#),
    (Icon::Sync, r#"<path d="M13.2 8a5.2 5.2 0 0 1-9.1 3.4M2.8 8a5.2 5.2 0 0 1 9.1-3.4"/><path d="M12.2 2.4v2.6H9.6M3.8 13.6V11h2.6"/>"#),
    (Icon::Diagram, r#"<rect x="5.5" y="1.8" width="5" height="3.2" rx="1"/><rect x="1.8" y="11" width="4.8" height="3.2" rx="1"/><rect x="9.4" y="11" width="4.8" height="3.2" rx="1"/><path d="M8 5v3M4.2 11V8h7.6v3"/>"#),
    (Icon::Folder, r#"<path d="M2.2 4.4a1.2 1.2 0 0 1 1.2-1.2h3l1.4 1.5h4.8a1.2 1.2 0 0 1 1.2 1.2v5.7a1.2 1.2 0 0 1-1.2 1.2H3.4a1.2 1.2 0 0 1-1.2-1.2Z"/>"#),
    (Icon::FolderPlus, r#"<path d="M2.2 4.4a1.2 1.2 0 0 1 1.2-1.2h3l1.4 1.5h4.8a1.2 1.2 0 0 1 1.2 1.2v5.7a1.2 1.2 0 0 1-1.2 1.2H3.4a1.2 1.2 0 0 1-1.2-1.2Z"/><path d="M8 7v3.6M6.2 8.8h3.6"/>"#),
    (Icon::Merge, r#"<circle cx="4" cy="3.5" r="1.5"/><circle cx="12" cy="12.5" r="1.5"/><circle cx="4" cy="12.5" r="1.5"/><path d="M4 5v4a3.5 3.5 0 0 0 3.5 3.5H10M4 9.5a3 3 0 0 1 3-3h3"/><path d="m9 4.5 2 2-2 2"/>"#),
    (Icon::Search, r#"<circle cx="7.2" cy="7.2" r="4.4"/><path d="m10.5 10.5 3.1 3.1"/>"#),
    (Icon::Close, r#"<path d="M4.2 4.2 11.8 11.8M11.8 4.2 4.2 11.8"/>"#),
    (Icon::Sun, r#"<circle cx="8" cy="8" r="3"/><path d="M8 1.5v1.4M8 13.1v1.4M1.5 8h1.4M13.1 8h1.4M3.4 3.4l1 1M11.6 11.6l1 1M12.6 3.4l-1 1M4.4 11.6l-1 1"/>"#),
    (Icon::Moon, r#"<path d="M12.8 9.8A5.8 5.8 0 0 1 6.2 3.2 5.8 5.8 0 1 0 12.8 9.8Z"/>"#),
    (Icon::Mobile, r#"<rect x="4.5" y="1.8" width="7" height="12.4" rx="1.4"/><path d="M7.1 11.9h1.8"/>"#),
    (Icon::Edit, r#"<path d="M11.2 2.6l2.2 2.2-7.8 7.8-2.8.6.6-2.8 7.8-7.8Z"/>"#),
    (Icon::Expand, r#"<path d="M9.8 2.6h3.6v3.6M13.4 2.6 9.4 6.6M6.2 13.4H2.6V9.8M2.6 13.4l4-4"/>"#),
    (Icon::Shrink, r#"<path d="M13.4 2.6 9.6 6.4M9.6 3.2v3.2h3.2M2.6 13.4l3.8-3.8M6.4 12.8V9.6H3.2"/>"#),
    (Icon::ZoomIn, r#"<circle cx="7.2" cy="7.2" r="4.4"/><path d="m10.5 10.5 3.1 3.1M5.4 7.2h3.6M7.2 5.4v3.6"/>"#),
    (Icon::ZoomOut, r#"<circle cx="7.2" cy="7.2" r="4.4"/><path d="m10.5 10.5 3.1 3.1M5.4 7.2h3.6"/>"#),
    (Icon::ZoomReset, r#"<path d="M2.6 5.4V3.4a.8.8 0 0 1 .8-.8h2M10.6 2.6h2a.8.8 0 0 1 .8.8v2M13.4 10.6v2a.8.8 0 0 1-.8.8h-2M5.4 13.4h-2a.8.8 0 0 1-.8-.8v-2"/><circle cx="8" cy="8" r="1.5"/>"#),
    (Icon::ChevronDown, r#"<path d="M4.2 6.2 8 10l3.8-3.8"/>"#),
    (Icon::ChevronRight, r#"<path d="M6.2 4.2 10 8l-3.8 3.8"/>"#),
    (Icon::More, r##"<circle cx="3.2" cy="8" r="1.25" fill="#ffffff" stroke="none"/><circle cx="8" cy="8" r="1.25" fill="#ffffff" stroke="none"/><circle cx="12.8" cy="8" r="1.25" fill="#ffffff" stroke="none"/>"##),
];

static ICONS: OnceLock<HashMap<Icon, Pixels>> = OnceLock::new();

fn registry() -> &'static HashMap<Icon, Pixels> {
    ICONS.get_or_init(|| {
        let mut map = HashMap::with_capacity(ICON_PATHS.len());
        for (icon, body) in ICON_PATHS {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
            );
            let px = rune::image::svg_rgba(svg.as_bytes(), 32)
                .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba))
                .unwrap_or_else(|_| Pixels::new());
            map.insert(*icon, px);
        }
        map
    })
}

pub fn ico(icon: Icon, size: f32, color: Color) -> El {
    if let Some(px) = registry().get(&icon) {
        el().size(size, size)
            .pixels_fit(px, SurfaceFit::Fit)
            .pixels_tint(color)
    } else {
        el().size(size, size)
    }
}

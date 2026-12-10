//! Animated 5-stage process loader ported from `diagram-loading-animation.html`.
//! Rasterizes each stage's SVG animation into a small cached frame ring at 2x Retina
//! so every frame renders at 60fps on the GPU with zero per-frame SVG parsing overhead.

use std::f32::consts::PI;
use std::sync::OnceLock;

use rune::tok::{self, radius, space, type_};
use rune::{Color, El, Pixels, SurfaceFit, col, el, row, text};

const FRAMES: usize = 20;
const SVG_PX: u32 = 144; // 72pt @ 2x Retina

pub struct LoaderStage {
    pub heading: &'static str,
    pub description: &'static str,
    pub short_label: &'static str,
}

pub const DIAGRAM_STAGES: &[LoaderStage; 5] = &[
    LoaderStage {
        heading: "Đang thu thập thông tin…",
        description: "Trích xuất nội dung và các ý chính.",
        short_label: "Thu thập",
    },
    LoaderStage {
        heading: "Đang tra cứu khái niệm…",
        description: "Xác định thuật ngữ và mối quan hệ.",
        short_label: "Tra cứu",
    },
    LoaderStage {
        heading: "Đang chọn dạng biểu đồ…",
        description: "Tìm cách trực quan hóa phù hợp nhất.",
        short_label: "Chọn dạng",
    },
    LoaderStage {
        heading: "Đang vẽ biểu đồ…",
        description: "Bố trí thành phần và kết nối dữ liệu.",
        short_label: "Vẽ sơ đồ",
    },
    LoaderStage {
        heading: "Đã tạo biểu đồ",
        description: "Sơ đồ đã sẵn sàng hiển thị.",
        short_label: "Hoàn tất",
    },
];

pub const NOTE_STAGES: &[LoaderStage; 5] = &[
    LoaderStage {
        heading: "Đang thu thập thông tin…",
        description: "Đọc bản chép, từ vựng riêng và ngữ cảnh cuộc họp.",
        short_label: "Thu thập",
    },
    LoaderStage {
        heading: "Đang phân tích nội dung…",
        description: "Nhận diện quyết định, việc cần làm và bằng chứng.",
        short_label: "Phân tích",
    },
    LoaderStage {
        heading: "Đang áp dụng hồ sơ biên bản…",
        description: "Cấu trúc các mục, bảng và giọng văn theo mẫu đã chọn.",
        short_label: "Cấu trúc",
    },
    LoaderStage {
        heading: "Đang hoàn thiện biên bản…",
        description: "Gắn mốc thời gian nguồn và chuẩn hóa thuật ngữ.",
        short_label: "Hoàn thiện",
    },
    LoaderStage {
        heading: "Đã tạo biên bản",
        description: "Biên bản đã sẵn sàng hiển thị.",
        short_label: "Hoàn tất",
    },
];

pub const CLEAN_STAGES: &[LoaderStage; 5] = &[
    LoaderStage {
        heading: "Đang đọc bản chép gốc…",
        description: "Chia đoạn hội thoại và nạp từ điển thuật ngữ riêng.",
        short_label: "Thu thập",
    },
    LoaderStage {
        heading: "Đang rà soát lỗi phiên âm…",
        description: "Phát hiện từ sai chính tả, tên riêng và câu rời rạc.",
        short_label: "Rà soát",
    },
    LoaderStage {
        heading: "Đang hiệu đính bằng AI…",
        description: "Làm mượt câu chữ nhưng giữ nguyên ý và mốc thời gian.",
        short_label: "Hiệu đính",
    },
    LoaderStage {
        heading: "Đang đối chiếu thay đổi…",
        description: "Tổng hợp danh sách các đoạn đã sửa để bạn kiểm tra.",
        short_label: "Đối chiếu",
    },
    LoaderStage {
        heading: "Đã làm sạch xong",
        description: "Bản làm sạch đã sẵn sàng.",
        short_label: "Hoàn tất",
    },
];

static STAGE_CACHE: [OnceLock<Vec<Pixels>>; 5] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

fn ease_in_out_pulse(phase: f32) -> f32 {
    0.5 * (1.0 - (2.0 * PI * phase).cos())
}

fn ease_out_quad(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    1.0 - (1.0 - c) * (1.0 - c)
}

fn stage_svg(stage: usize, phase: f32) -> String {
    let body = match stage {
        0 => {
            // Stage 0: Document + 2 pulsing data dots + dashed connectors
            let p = ease_in_out_pulse(phase);
            let op = 1.0 - 0.65 * p;
            let r = 3.0 * (1.0 - 0.13 * p);
            format!(
                r##"<rect x="18" y="13" width="28" height="38" rx="5" fill="#ffffff"/>
<path d="M25 24h14M25 31h14M25 38h9"/>
<circle cx="10" cy="22" r="{r:.2}" fill="#a9c6ff" opacity="{op:.2}"/>
<circle cx="54" cy="33" r="{r:.2}" fill="#a9c6ff" opacity="{op:.2}"/>
<path d="M13 22h5M46 33h5" stroke-dasharray="2 3"/>"##
            )
        }
        1 => {
            // Stage 1: Document + scanning magnifying glass
            let p = ease_in_out_pulse(phase);
            let dx = 5.0 * p;
            let dy = -5.0 * p;
            format!(
                r##"<rect x="10" y="12" width="33" height="41" rx="5" fill="#ffffff"/>
<path d="M17 22h19M17 29h14M17 36h9"/>
<g transform="translate({dx:.2} {dy:.2})">
  <circle cx="41" cy="37" r="10" fill="#e4efff"/>
  <path d="m48 45 8 8" stroke-width="3"/>
</g>"##
            )
        }
        2 => {
            // Stage 2: 3 mini chart cards + pulsing blue check badge
            let p = ease_in_out_pulse(phase);
            let op = 1.0 - 0.50 * p;
            let r = 5.0 * (1.0 - 0.13 * p);
            format!(
                r##"<rect x="7" y="12" width="22" height="17" rx="3" fill="#ffffff"/>
<path d="M12 24v-5m6 5V16m6 8v-3"/>
<rect x="35" y="12" width="22" height="17" rx="3" fill="#ffffff"/>
<path d="m39 24 5-6 4 3 5-5"/>
<rect x="17" y="35" width="30" height="20" rx="4" fill="#dbe9ff"/>
<path d="M32 40v4m-8 0h16m-16 0v5m16-5v5"/>
<circle cx="47" cy="35" r="{r:.2}" fill="#5489ed" stroke="#ffffff" opacity="{op:.2}"/>
<path d="m45 35 1 1 3-3" stroke="#ffffff"/>"##
            )
        }
        3 => {
            // Stage 3: Tree connectors drawing + 3 nodes popping in sequentially
            let fade = if phase > 0.88 {
                ((1.0 - phase) / 0.12).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let draw_t = ease_out_quad((phase / 0.55).clamp(0.0, 1.0));
            let offset = 100.0 * (1.0 - draw_t);

            let pop = |delay: f32| -> (f32, f32) {
                let local = ease_out_quad(((phase - delay) / 0.22).clamp(0.0, 1.0));
                (0.6 + 0.4 * local, local * fade)
            };
            let (s0, o0) = pop(0.0);
            let (s1, o1) = pop(0.14);
            let (s2, o2) = pop(0.28);

            format!(
                r##"<path d="M32 19v11H15v13m17-13h17v13" stroke-dasharray="100" stroke-dashoffset="{offset:.1}" opacity="{fade:.2}"/>
<g transform="translate(32 13) scale({s0:.3}) translate(-32 -13)" opacity="{o0:.2}">
  <rect x="20" y="6" width="24" height="14" rx="4" fill="#ffffff"/>
</g>
<g transform="translate(15 50) scale({s1:.3}) translate(-15 -50)" opacity="{o1:.2}">
  <rect x="3" y="43" width="24" height="14" rx="4" fill="#dbe9ff"/>
</g>
<g transform="translate(49 50) scale({s2:.3}) translate(-49 -50)" opacity="{o2:.2}">
  <rect x="37" y="43" width="24" height="14" rx="4" fill="#dbe9ff"/>
</g>"##
            )
        }
        _ => {
            // Stage 4: Soft circle + checkmark drawing in
            let draw_t = ease_out_quad((phase / 0.65).clamp(0.0, 1.0));
            let offset = 100.0 * (1.0 - draw_t);
            format!(
                r##"<circle cx="32" cy="32" r="23" fill="#e0ebff"/>
<path d="m21 32 8 8 15-17" stroke-width="3.5" stroke-dasharray="100" stroke-dashoffset="{offset:.1}"/>"##
            )
        }
    };

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none" stroke="#5489ed" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
    )
}

fn frame_pixels(stage: usize, elapsed_ms: u64) -> Pixels {
    let idx = stage.min(4);
    let frames = STAGE_CACHE[idx].get_or_init(|| {
        (0..FRAMES)
            .map(|f| {
                let phase = f as f32 / FRAMES as f32;
                let svg = stage_svg(idx, phase);
                rune::image::svg_rgba(svg.as_bytes(), SVG_PX)
                    .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba))
                    .unwrap_or_else(|_| Pixels::from_rgba(1, 1, vec![0, 0, 0, 0]))
            })
            .collect()
    });
    let period_ms: u64 = match idx {
        0 | 2 => 1300,
        1 => 1400,
        3 => 2000,
        _ => 1200,
    };
    let f = (((elapsed_ms % period_ms) as usize) * FRAMES / period_ms as usize).min(FRAMES - 1);
    frames[f].clone()
}

/// Computes `(stage_index 0..=3, smooth_progress_pct 0.0..=0.94)` from elapsed ms.
fn stage_and_progress(elapsed_ms: u64) -> (usize, f32) {
    let s = elapsed_ms as f32 / 1000.0;
    if s < 2.2 {
        (0, 0.10 + 0.16 * (s / 2.2))
    } else if s < 5.0 {
        (1, 0.26 + 0.22 * ((s - 2.2) / 2.8))
    } else if s < 8.2 {
        (2, 0.48 + 0.22 * ((s - 5.0) / 3.2))
    } else {
        // Asymptotically approach 94% while waiting for AI response
        let tail = 1.0 - (-(s - 8.2) / 14.0).exp();
        (3, 0.70 + 0.24 * tail)
    }
}

/// Renders the animated 5-stage process loader card matching `diagram-loading-animation.html`.
pub fn process_loader_card(
    key: &'static str,
    stages: &[LoaderStage; 5],
    elapsed_ms: u64,
    extra_meta: Option<&str>,
    dark_mode: bool,
    t: tok::Theme,
) -> El {
    let (stage_idx, progress) = stage_and_progress(elapsed_ms);
    let current = &stages[stage_idx];
    let elapsed_secs = elapsed_ms / 1000;
    let px = frame_pixels(stage_idx, elapsed_ms);

    let card_bg = if dark_mode { t.card } else { Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } };
    let card_border = if dark_mode { t.card_border } else { Color { r: 0.859, g: 0.890, b: 0.933, a: 1.0 } };
    let visual_bg = if dark_mode {
        Color { r: 0.13, g: 0.18, b: 0.29, a: 1.0 }
    } else {
        Color { r: 0.949, g: 0.965, b: 1.0, a: 1.0 }
    };
    let heading_color = if dark_mode { t.text } else { Color { r: 0.204, g: 0.275, b: 0.396, a: 1.0 } };
    let desc_color = if dark_mode { t.text_secondary } else { Color { r: 0.443, g: 0.510, b: 0.608, a: 1.0 } };
    let meta_color = if dark_mode { t.text_secondary } else { Color { r: 0.506, g: 0.565, b: 0.655, a: 1.0 } };
    let track_bg = if dark_mode { t.bg } else { Color { r: 0.929, g: 0.949, b: 0.973, a: 1.0 } };
    let track_fill = Color { r: 0.365, g: 0.576, b: 0.961, a: 1.0 }; // #5d93f5
    let line_idle = if dark_mode { t.card_border } else { Color { r: 0.875, g: 0.902, b: 0.937, a: 1.0 } };
    let line_done = Color { r: 0.659, g: 0.773, b: 1.0, a: 1.0 }; // #a8c5ff
    let dot_current_bg = if dark_mode {
        Color { r: 0.16, g: 0.25, b: 0.42, a: 1.0 }
    } else {
        Color { r: 0.918, g: 0.945, b: 1.0, a: 1.0 } // #eaf1ff
    };
    let dot_current_ring = if dark_mode {
        Color { r: 0.16, g: 0.25, b: 0.42, a: 0.55 }
    } else {
        Color { r: 0.937, g: 0.957, b: 1.0, a: 1.0 } // #eff4ff
    };
    let dot_current_border = Color { r: 0.471, g: 0.643, b: 0.961, a: 1.0 }; // #78a4f5
    let blue_text = if dark_mode {
        Color { r: 0.45, g: 0.69, b: 1.0, a: 1.0 }
    } else {
        Color { r: 0.259, g: 0.478, b: 0.847, a: 1.0 } // #427ad8
    };
    let done_label = if dark_mode { t.text } else { Color { r: 0.294, g: 0.396, b: 0.553, a: 1.0 } };
    let idle_label = if dark_mode { t.text_secondary } else { Color { r: 0.518, g: 0.569, b: 0.647, a: 1.0 } };

    let meta_str = match extra_meta {
        Some(extra) if !extra.is_empty() => {
            format!("Giai đoạn {}/5 · {} · Đã chạy {}s", stage_idx + 1, extra, elapsed_secs)
        }
        _ => format!("Giai đoạn {}/5 · Đã chạy {}s", stage_idx + 1, elapsed_secs),
    };

    let mut steps_row = row().w(480.0).max_w(480.0).items_start();
    for (i, st) in stages.iter().enumerate() {
        let is_done = i < stage_idx;
        let is_current = i == stage_idx;

        let left_line = if i == 0 {
            el().grow(1.0).h(1.5)
        } else {
            el().grow(1.0).h(1.5).fill(if i <= stage_idx { line_done } else { line_idle })
        };
        let right_line = if i + 1 == stages.len() {
            el().grow(1.0).h(1.5)
        } else {
            el().grow(1.0).h(1.5).fill(if i < stage_idx { line_done } else { line_idle })
        };

        let dot_inner = if is_done {
            el().w(21.0)
                .h(21.0)
                .radius(999.0)
                .center()
                .fill(dot_current_bg)
                .child(text("✓").font(type_::LABEL).color(blue_text))
        } else if is_current {
            el().w(27.0)
                .h(27.0)
                .radius(999.0)
                .center()
                .fill(dot_current_ring)
                .child(
                    el().w(21.0)
                        .h(21.0)
                        .radius(999.0)
                        .center()
                        .fill(dot_current_bg)
                        .border(1.2, dot_current_border)
                        .child(text(format!("{}", i + 1)).font(type_::LABEL).color(blue_text)),
                )
        } else {
            el().w(21.0)
                .h(21.0)
                .radius(999.0)
                .center()
                .fill(if dark_mode { t.bg } else { Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } })
                .border(1.0, card_border)
                .child(text(format!("{}", i + 1)).font(type_::LABEL).color(idle_label))
        };

        let step_col = col()
            .grow(1.0)
            .min_w(0.0)
            .items_center()
            .gap(6.0)
            .child(
                row()
                    .w_full()
                    .h(27.0)
                    .items_center()
                    .child(left_line)
                    .child(dot_inner)
                    .child(right_line),
            )
            .child(
                text(st.short_label)
                    .font(type_::LABEL)
                    .color(if is_current {
                        blue_text
                    } else if is_done {
                        done_label
                    } else {
                        idle_label
                    })
                    .nowrap(),
            );
        steps_row = steps_row.child(step_col);
    }

    col()
        .key(key)
        .w_full()
        .min_h(380.0)
        .padding(28.0)
        .gap(10.0)
        .center()
        .radius(radius::MD)
        .fill(card_bg)
        .border(1.0, card_border)
        .child(
            el().w(100.0)
                .h(100.0)
                .radius(24.0)
                .center()
                .fill(visual_bg)
                .child(el().w(72.0).h(72.0).pixels_fit(&px, SurfaceFit::Fit)),
        )
        .child(
            col()
                .items_center()
                .gap(4.0)
                .child(text(current.heading).font(type_::TITLE).color(heading_color))
                .child(text(current.description).font(type_::BODY).color(desc_color)),
        )
        .child(
            el().w(260.0)
                .h(4.0)
                .radius(999.0)
                .fill(track_bg)
                .child(
                    el().w((260.0 * progress).clamp(18.0, 260.0))
                        .h(4.0)
                        .radius(999.0)
                        .fill(track_fill),
                ),
        )
        .child(text(meta_str).font(type_::LABEL).color(meta_color))
        .child(el().h(space::S1))
        .child(steps_row)
}

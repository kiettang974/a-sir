//! Diagram domain metadata, variant cache, interactive node-note editing, and SVG/PNG rasterization.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use asr_core::diagram::ProcessDiagram;
use serde_json::{Map, Value, json};

pub const USER_NOTE_PREFIX: &str = "user_note_";

#[derive(Clone, Copy)]
pub struct DiagramStrategy {
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub preview_svg: &'static str,
}

#[derive(Clone, Copy)]
pub struct UncertaintyMode {
    pub id: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub preview_svg: &'static str,
}

pub const STRATEGY_GROUPS: &[&str] = &[
    "Quy trình & Sản phẩm",
    "Kỹ thuật & Dữ liệu",
    "Kinh doanh & Tư duy",
];

#[allow(dead_code)]
pub const QUICK_STRATEGY_IDS: &[&str] = &[
    "auto",
    "process-flow",
    "decision",
    "interaction",
    "architecture",
    "before-after",
];

pub const DIAGRAM_STRATEGIES: &[DiagramStrategy] = &[
    DiagramStrategy {
        id: "auto",
        group: "Quy trình & Sản phẩm",
        label: "Tự động theo nội dung",
        desc: "AI tự chọn dạng sơ đồ phù hợp nhất",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M24 5l2.2 5.8L32 13l-5.8 2.2L24 21l-2.2-5.8L16 13l5.8-2.2z" fill="currentColor" fill-opacity="0.14"/><path d="M11 21l1.2 3L15 25l-2.8 1-1.2 3-1.2-3L7 25l2.8-1z"/><path d="M36 20l1 2.2 2.2 1-2.2 1-1 2.2-1-2.2-2.2-1 2.2-1z"/></svg>"##,
    },
    DiagramStrategy {
        id: "process-flow",
        group: "Quy trình & Sản phẩm",
        label: "Swimlane theo vai trò",
        desc: "Quy trình nhiều bộ phận, vai trò",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="42" height="26" rx="2"/><line x1="17" y1="3" x2="17" y2="29" stroke-opacity="0.4"/><line x1="31" y1="3" x2="31" y2="29" stroke-opacity="0.4"/><line x1="3" y1="9" x2="45" y2="9" stroke-opacity="0.4"/><rect x="5.5" y="12" width="9" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="19.5" y="18" width="9" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="33.5" y="21" width="9" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><path d="M14.5 14.5h3v6h2"/><path d="M28.5 20.5h3v3h2"/></svg>"##,
    },
    DiagramStrategy {
        id: "state-machine",
        group: "Quy trình & Sản phẩm",
        label: "Vòng đời trạng thái",
        desc: "Chuyển trạng thái đơn hàng, hồ sơ",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="6" cy="16" r="2.6" fill="currentColor"/><rect x="13" y="11" width="11" height="10" rx="2" fill="currentColor" fill-opacity="0.14"/><rect x="30" y="5" width="11" height="8" rx="2"/><rect x="30" y="19" width="11" height="8" rx="2" stroke-dasharray="2 2"/><path d="M8.6 16H13M24 14l6-4M24 18l6 4"/></svg>"##,
    },
    DiagramStrategy {
        id: "explained-flow",
        group: "Quy trình & Sản phẩm",
        label: "Hướng dẫn từng bước",
        desc: "Cột bước đánh số kèm ví dụ bên cạnh",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="7" cy="8" r="2.5" fill="currentColor"/><rect x="12" y="4.5" width="14" height="7" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="31" y="4.5" width="13" height="7" rx="1.5" stroke-opacity="0.6"/><circle cx="7" cy="22" r="2.5" fill="currentColor"/><rect x="12" y="18.5" width="14" height="7" rx="1.5"/><rect x="31" y="18.5" width="13" height="7" rx="1.5" stroke-opacity="0.6"/><path d="M19 11.5v7M26 8h5M26 22h5" stroke-dasharray="2 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "decision",
        group: "Quy trình & Sản phẩm",
        label: "Cây quyết định",
        desc: "Điều kiện rẽ nhánh tới kết luận",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><polygon points="24,3 32,9 24,15 16,9" fill="currentColor" fill-opacity="0.14"/><rect x="5" y="21" width="13" height="7" rx="1.5"/><rect x="30" y="21" width="13" height="7" rx="1.5" fill="currentColor" fill-opacity="0.18"/><path d="M16 9H11.5v12M32 9h4.5v12"/></svg>"##,
    },
    DiagramStrategy {
        id: "before-after",
        group: "Quy trình & Sản phẩm",
        label: "Trước – Sau",
        desc: "So sánh hiện trạng và đề xuất mới",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="24" rx="2" stroke-dasharray="2 2" stroke-opacity="0.5"/><rect x="27" y="4" width="18" height="24" rx="2"/><rect x="6" y="10" width="12" height="5" rx="1" stroke-opacity="0.5"/><rect x="6" y="19" width="12" height="5" rx="1"/><rect x="30" y="10" width="12" height="5" rx="1" stroke-opacity="0.5"/><rect x="30" y="19" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.22"/><path d="M22 16h4m-1.5-2l1.5 2-1.5 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "failure-branch",
        group: "Quy trình & Sản phẩm",
        label: "Luồng chính & Nhánh lỗi",
        desc: "Đường thành công ở trên, nhánh lỗi/retry rẽ xuống",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="11" height="7" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="19" y="5" width="11" height="7" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="35" y="5" width="10" height="7" rx="1.5" fill="currentColor" fill-opacity="0.22"/><rect x="19" y="20" width="11" height="7" rx="1.5" stroke-dasharray="2 2"/><rect x="35" y="20" width="10" height="7" rx="1.5" stroke-dasharray="2 2"/><path d="M14 8.5h5M30 8.5h5M24.5 12v8M40 12v8"/></svg>"##,
    },
    DiagramStrategy {
        id: "two-views",
        group: "Quy trình & Sản phẩm",
        label: "Hai góc nhìn song song",
        desc: "Đối chiếu người dùng vs hệ thống (hoặc 2 vai trò)",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="24" rx="2"/><rect x="27" y="4" width="18" height="24" rx="2"/><rect x="6" y="9" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.18"/><rect x="6" y="19" width="12" height="5" rx="1"/><rect x="30" y="9" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.18"/><rect x="30" y="19" width="12" height="5" rx="1"/><path d="M18 11.5h12" stroke-dasharray="2 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "interaction",
        group: "Kỹ thuật & Dữ liệu",
        label: "Tuần tự tương tác (Sequence)",
        desc: "Ai gọi ai, luồng API / trao đổi",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="3" width="10" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="19" y="3" width="10" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="34" y="3" width="10" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><line x1="9" y1="8" x2="9" y2="29" stroke-dasharray="2 2" stroke-opacity="0.5"/><line x1="24" y1="8" x2="24" y2="29" stroke-dasharray="2 2" stroke-opacity="0.5"/><line x1="39" y1="8" x2="39" y2="29" stroke-dasharray="2 2" stroke-opacity="0.5"/><path d="M9 13h14m-2-2l2 2-2 2"/><path d="M24 19h14m-2-2l2 2-2 2"/><path d="M39 25H10m2-2l-2 2 2 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "architecture",
        group: "Kỹ thuật & Dữ liệu",
        label: "Kiến trúc hệ thống",
        desc: "Dịch vụ, luồng Ghi/Đọc, DB & hàng đợi",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="10" width="10" height="12" rx="1.5" fill="currentColor" fill-opacity="0.12"/><rect x="19" y="5" width="11" height="8" rx="1.5"/><rect x="19" y="19" width="11" height="8" rx="1.5"/><ellipse cx="40" cy="12" rx="4.5" ry="2"/><path d="M35.5 12v8c0 1.1 2 2 4.5 2s4.5-.9 4.5-2v-8"/><path d="M13 14l6-4M13 18l6 4M30 9l5.5 4M30 23l5.5-4"/></svg>"##,
    },
    DiagramStrategy {
        id: "layer-stack",
        group: "Kỹ thuật & Dữ liệu",
        label: "Kiến trúc phân tầng",
        desc: "Xếp lớp nền tảng → nghiệp vụ → kênh",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="4" width="36" height="6" rx="1.5"/><rect x="6" y="13" width="36" height="6" rx="1.5" fill="currentColor" fill-opacity="0.2"/><rect x="6" y="22" width="36" height="6" rx="1.5"/><path d="M24 10v3M24 19v3"/></svg>"##,
    },
    DiagramStrategy {
        id: "data-model",
        group: "Kỹ thuật & Dữ liệu",
        label: "Mô hình dữ liệu (ER)",
        desc: "Thực thể, khoá chính và quan hệ bảng",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="6" width="15" height="20" rx="1.5"/><line x1="3" y1="11.5" x2="18" y2="11.5"/><line x1="6" y1="16" x2="14" y2="16" stroke-opacity="0.5"/><line x1="6" y1="20" x2="15" y2="20" stroke-opacity="0.5"/><rect x="30" y="6" width="15" height="20" rx="1.5"/><line x1="30" y1="11.5" x2="45" y2="11.5"/><line x1="33" y1="16" x2="41" y2="16" stroke-opacity="0.5"/><line x1="33" y1="20" x2="42" y2="20" stroke-opacity="0.5"/><path d="M18 16h12M21 13.5v5M30 16l-3.5-2.5M30 16l-3.5 2.5"/></svg>"##,
    },
    DiagramStrategy {
        id: "incident",
        group: "Kỹ thuật & Dữ liệu",
        label: "Phân tích sự cố (4 chặng)",
        desc: "Chuyện gì → Vì sao → Tác động → Phòng ngừa",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="19" height="9" rx="1.5"/><rect x="26" y="5" width="19" height="9" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="3" y="18" width="19" height="9" rx="1.5"/><rect x="26" y="18" width="19" height="9" rx="1.5"/><circle cx="7" cy="9.5" r="2" fill="currentColor"/><circle cx="30" cy="9.5" r="2" fill="currentColor"/><circle cx="7" cy="22.5" r="2" fill="currentColor"/><circle cx="30" cy="22.5" r="2" fill="currentColor"/><path d="M22 9.5h4M22 22.5h4"/></svg>"##,
    },
    DiagramStrategy {
        id: "mechanism",
        group: "Kỹ thuật & Dữ liệu",
        label: "Cơ chế & Trục thời gian",
        desc: "Dải ô, timeout, hoạt động bên trong",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="25" x2="44" y2="25"/><path d="M42 23l2 2-2 2"/><rect x="6" y="7" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="14" y="14" width="18" height="5" rx="1" fill="currentColor" fill-opacity="0.22"/><line x1="32" y1="5" x2="32" y2="25" stroke-dasharray="2 2"/><line x1="10" y1="23" x2="10" y2="27"/><line x1="22" y1="23" x2="22" y2="27"/><line x1="34" y1="23" x2="34" y2="27"/></svg>"##,
    },
    DiagramStrategy {
        id: "vulnerability",
        group: "Kỹ thuật & Dữ liệu",
        label: "Lỗ hổng & Phòng vệ",
        desc: "Cơ chế bình thường → Điểm yếu → Tác động → Vá lỗi",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M24 4l13 4.5v7.5c0 6.5-5.5 10.5-13 12.5C16.5 26.5 11 22.5 11 16V8.5L24 4z" fill="currentColor" fill-opacity="0.14"/><path d="M19.5 16l3 3 6.5-6.5"/></svg>"##,
    },
    DiagramStrategy {
        id: "timeline",
        group: "Kỹ thuật & Dữ liệu",
        label: "Trục thời gian & Cột mốc",
        desc: "Diễn tiến sự kiện, mốc bàn giao hoặc lịch sử thay đổi",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="24" x2="44" y2="24"/><circle cx="10" cy="24" r="2" fill="currentColor"/><circle cx="24" cy="24" r="2" fill="currentColor"/><circle cx="38" cy="24" r="2" fill="currentColor"/><rect x="5" y="7" width="10" height="8" rx="1.5"/><rect x="19" y="7" width="10" height="8" rx="1.5" fill="currentColor" fill-opacity="0.2"/><rect x="33" y="7" width="10" height="8" rx="1.5"/><path d="M10 15v7M24 15v7M38 15v7" stroke-dasharray="2 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "funnel",
        group: "Kinh doanh & Tư duy",
        label: "Phễu chuyển đổi (Funnel)",
        desc: "Tỷ lệ rơi từng bước bán hàng / tuyển dụng",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><polygon points="6,4 42,4 37,11 11,11" fill="currentColor" fill-opacity="0.1"/><polygon points="12,13 36,13 32,20 16,20" fill="currentColor" fill-opacity="0.18"/><polygon points="17,22 31,22 28,28 20,28" fill="currentColor" fill-opacity="0.28"/></svg>"##,
    },
    DiagramStrategy {
        id: "matrix-2x2",
        group: "Kinh doanh & Tư duy",
        label: "Ma trận 2×2",
        desc: "So sánh ưu tiên, rủi ro – giá trị",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M8 27V4m-2 2l2-2 2 2"/><path d="M8 27h35m-2-2l2 2-2 2"/><rect x="12" y="6" width="13" height="8" rx="1"/><rect x="27" y="6" width="13" height="8" rx="1" fill="currentColor" fill-opacity="0.22"/><rect x="12" y="16" width="13" height="8" rx="1"/><rect x="27" y="16" width="13" height="8" rx="1"/></svg>"##,
    },
    DiagramStrategy {
        id: "threshold-plot",
        group: "Kinh doanh & Tư duy",
        label: "Biểu đồ ngưỡng & KPI",
        desc: "So sánh số liệu và điểm vượt ngưỡng",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M7 27V5M7 27h36"/><rect x="11" y="17" width="6" height="10" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="20" y="12" width="6" height="15" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="29" y="7" width="6" height="20" rx="1" fill="currentColor" fill-opacity="0.28"/><line x1="7" y1="11" x2="43" y2="11" stroke-dasharray="2 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "causal-loop",
        group: "Kinh doanh & Tư duy",
        label: "Vòng lặp nhân quả",
        desc: "Tác động qua lại & điểm đòn bẩy",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="17" y="3" width="14" height="6" rx="2" fill="currentColor" fill-opacity="0.14"/><rect x="17" y="23" width="14" height="6" rx="2"/><path d="M31 6c7 2 8 15 1 19m2-1l-2 1 1-2"/><path d="M17 26c-7-2-8-15-1-19m-2 1l2-1-1 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "concept-map",
        group: "Kinh doanh & Tư duy",
        label: "Bản đồ khái niệm",
        desc: "Tổng hợp kiến thức & liên kết ý chính có động từ nối",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="24" cy="16" rx="7" ry="4.5" fill="currentColor" fill-opacity="0.2"/><rect x="3" y="5" width="10" height="6" rx="1.5"/><rect x="3" y="21" width="10" height="6" rx="1.5"/><rect x="35" y="5" width="10" height="6" rx="1.5"/><rect x="35" y="21" width="10" height="6" rx="1.5"/><path d="M13 9l5 4M13 23l5-4M30 13l5-4M30 19l5 4"/></svg>"##,
    },
    DiagramStrategy {
        id: "concept",
        group: "Kinh doanh & Tư duy",
        label: "Giải thích khái niệm",
        desc: "Từ ví dụ đời thường / ẩn dụ → cơ chế thực tế",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="13" cy="14" r="6" fill="currentColor" fill-opacity="0.14"/><path d="M10.5 23h5"/><rect x="27" y="7" width="17" height="16" rx="2" fill="currentColor" fill-opacity="0.2"/><path d="M19 15h8m-2-2l2 2-2 2"/></svg>"##,
    },
    DiagramStrategy {
        id: "note",
        group: "Kinh doanh & Tư duy",
        label: "Ghi chú & Quyết định",
        desc: "Tóm lược bối cảnh, quyết định đã chốt và hành động",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="5" width="16" height="22" rx="2"/><line x1="7" y1="10" x2="17" y2="10"/><line x1="7" y1="15" x2="15" y2="15" stroke-opacity="0.5"/><rect x="26" y="5" width="18" height="10" rx="2" fill="currentColor" fill-opacity="0.2"/><rect x="26" y="18" width="18" height="9" rx="2"/><path d="M20 10h6M35 15v3"/></svg>"##,
    },
    DiagramStrategy {
        id: "idea",
        group: "Kinh doanh & Tư duy",
        label: "Trình bày ý tưởng (Pitch)",
        desc: "Vấn đề hiện tại → Ý tưởng cốt lõi → Giá trị mang lại",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="10" width="11" height="12" rx="1.5"/><rect x="18" y="6" width="12" height="20" rx="2" fill="currentColor" fill-opacity="0.22"/><rect x="34" y="10" width="11" height="12" rx="1.5" fill="currentColor" fill-opacity="0.12"/><path d="M14 16h4M30 16h4"/></svg>"##,
    },
];

pub const UNCERTAINTY_MODES: &[UncertaintyMode] = &[
    UncertaintyMode {
        id: "off",
        label: "Không vẽ trên sơ đồ",
        desc: "Giữ sơ đồ sạch, chỉ xem danh sách mục chưa chốt bên dưới",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="4" width="14" height="8" rx="1.5" fill="currentColor" fill-opacity="0.12"/><rect x="28" y="4" width="14" height="8" rx="1.5"/><path d="M20 8h8"/><line x1="6" y1="20" x2="42" y2="20" stroke-opacity="0.35"/><line x1="8" y1="25" x2="30" y2="25" stroke-opacity="0.5"/><line x1="8" y1="29" x2="24" y2="29" stroke-opacity="0.35"/></svg>"##,
    },
    UncertaintyMode {
        id: "footer",
        label: "Khung chân hình (PA 1)",
        desc: "Tự ghép khung nét đứt vàng dưới sơ đồ, không cần gọi AI",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="3" width="14" height="8" rx="1.5"/><rect x="28" y="3" width="14" height="8" rx="1.5"/><path d="M20 7h8"/><rect x="6" y="16" width="36" height="13" rx="2" stroke-dasharray="3 2" fill="currentColor" fill-opacity="0.16"/><line x1="10" y1="21" x2="32" y2="21"/><line x1="10" y1="25" x2="26" y2="25" stroke-opacity="0.6"/></svg>"##,
    },
    UncertaintyMode {
        id: "inline",
        label: "Nhánh nét đứt trong luồng (PA 2)",
        desc: "AI vẽ thẳng hộp/nhánh nét đứt vàng ngay tại bước liên quan",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="14" height="9" rx="1.5"/><rect x="30" y="4" width="14" height="9" rx="1.5"/><path d="M18 8.5h12"/><rect x="26" y="19" width="18" height="9" rx="1.5" stroke-dasharray="3 2" fill="currentColor" fill-opacity="0.18"/><path d="M11 13v10.5h15" stroke-dasharray="2 2"/></svg>"##,
    },
    UncertaintyMode {
        id: "badges-footer",
        label: "Mốc ?1, ?2 + Khung chú giải (PA 3)",
        desc: "Gắn chấm ?1, ?2 trên bước liên quan + bảng chú giải chân hình",
        preview_svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="4" width="14" height="8" rx="1.5"/><rect x="29" y="4" width="14" height="8" rx="1.5"/><path d="M19 8h10"/><circle cx="19" cy="4" r="3" fill="currentColor"/><circle cx="43" cy="4" r="3" fill="currentColor"/><rect x="5" y="17" width="38" height="12" rx="2" stroke-dasharray="3 2" fill="currentColor" fill-opacity="0.16"/><line x1="10" y1="21.5" x2="34" y2="21.5"/><line x1="10" y1="25.5" x2="28" y2="25.5" stroke-opacity="0.6"/></svg>"##,
    },
];

pub fn build_strategy_previews() -> BTreeMap<&'static str, rune::Pixels> {
    let mut map = BTreeMap::new();
    for s in DIAGRAM_STRATEGIES {
        let colored = s.preview_svg.replace("currentColor", "#1d4ed8");
        if let Ok((w, h, rgba)) = rune::image::svg_rgba(colored.as_bytes(), 144) {
            map.insert(s.id, rune::Pixels::from_rgba(w, h, rgba));
        }
    }
    map
}

pub fn build_uncertainty_previews() -> BTreeMap<&'static str, rune::Pixels> {
    let mut map = BTreeMap::new();
    for m in UNCERTAINTY_MODES {
        let colored = m.preview_svg.replace("currentColor", "#b45309");
        if let Ok((w, h, rgba)) = rune::image::svg_rgba(colored.as_bytes(), 144) {
            map.insert(m.id, rune::Pixels::from_rgba(w, h, rgba));
        }
    }
    map
}

pub fn strategy_label(id: &str) -> &'static str {
    DIAGRAM_STRATEGIES
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.label)
        .unwrap_or("Tự động theo nội dung")
}

pub fn uncertainty_label(id: &str) -> &'static str {
    UNCERTAINTY_MODES
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.label)
        .unwrap_or("Không vẽ trên sơ đồ")
}

pub fn variant_cache_key(strategy: &str, uncertainty_mode: &str, source: &str) -> String {
    format!("{source}::{strategy}::{uncertainty_mode}")
}

/// Strips persisted wrapper fields (`variants`, `activeKey`, `source`) so `ProcessDiagram` deserializes cleanly.
pub fn strip_variants(raw: &Value) -> Value {
    let Some(obj) = raw.as_object() else {
        return raw.clone();
    };
    let mut clean = obj.clone();
    clean.remove("variants");
    clean.remove("activeKey");
    clean.remove("source");
    Value::Object(clean)
}

/// Extracts cached variants from a saved diagram payload (`variants` map + the active diagram itself).
pub fn hydrate_variants(
    saved: &Value,
    default_source: &str,
) -> (BTreeMap<String, Value>, String, String, String) {
    let mut cache = BTreeMap::new();
    let source = saved
        .get("source")
        .and_then(|v| v.as_str())
        .unwrap_or(default_source)
        .to_owned();
    let strategy = saved
        .get("strategy")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_owned();
    let umode = saved
        .get("uncertaintyMode")
        .and_then(|v| v.as_str())
        .unwrap_or("off")
        .to_owned();

    if let Some(variants) = saved.get("variants").and_then(|v| v.as_object()) {
        for (k, v) in variants {
            cache.insert(k.clone(), strip_variants(v));
        }
    }
    let clean = strip_variants(saved);
    let key = variant_cache_key(&strategy, &umode, &source);
    cache.insert(key, clean);
    (cache, strategy, umode, source)
}

/// Builds a Tauri-compatible saved payload preserving all cached variants.
pub fn build_persist_payload(
    active_diagram: &Value,
    variants: &BTreeMap<String, Value>,
    strategy: &str,
    uncertainty_mode: &str,
    source: &str,
) -> Value {
    let mut obj = active_diagram
        .as_object()
        .cloned()
        .unwrap_or_default();
    obj.insert("strategy".into(), json!(strategy));
    obj.insert("uncertaintyMode".into(), json!(uncertainty_mode));
    obj.insert("source".into(), json!(source));
    let active_key = variant_cache_key(strategy, uncertainty_mode, source);
    obj.insert("activeKey".into(), json!(active_key));

    let mut vmap = Map::new();
    for (k, v) in variants {
        vmap.insert(k.clone(), strip_variants(v));
    }
    vmap.insert(active_key, strip_variants(active_diagram));
    obj.insert("variants".into(), Value::Object(vmap));
    Value::Object(obj)
}

#[derive(Clone, Debug)]
pub struct DiagramHitbox {
    pub base_id: String,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub is_user_note: bool,
    pub note_xy: Option<(f64, f64)>,
}

pub fn find_ve_node_color(val: &Value, target_id: &str) -> Option<String> {
    match val {
        Value::Array(arr) => {
            for item in arr {
                if let Some(c) = find_ve_node_color(item, target_id) {
                    return Some(c);
                }
            }
            None
        }
        Value::Object(obj) => {
            if obj.get("id").and_then(|v| v.as_str()) == Some(target_id)
                && let Some(c) = obj.get("color").and_then(|v| v.as_str())
            {
                return Some(c.to_owned());
            }
            for v in obj.values() {
                if matches!(v, Value::Array(_) | Value::Object(_))
                    && let Some(c) = find_ve_node_color(v, target_id)
                {
                    return Some(c);
                }
            }
            None
        }
        _ => None,
    }
}

pub fn find_ve_node_label(val: &Value, target_id: &str) -> Option<String> {
    match val {
        Value::Array(arr) => {
            for item in arr {
                if let Some(lbl) = find_ve_node_label(item, target_id) {
                    return Some(lbl);
                }
            }
            None
        }
        Value::Object(obj) => {
            if obj.get("id").and_then(|v| v.as_str()) == Some(target_id) {
                for field in ["text", "label", "title", "name"] {
                    if let Some(s) = obj.get(field).and_then(|v| v.as_str())
                        && !s.trim().is_empty()
                    {
                        return Some(s.trim().to_owned());
                    }
                }
            }
            for v in obj.values() {
                if matches!(v, Value::Array(_) | Value::Object(_))
                    && let Some(lbl) = find_ve_node_label(v, target_id)
                {
                    return Some(lbl);
                }
            }
            None
        }
        _ => None,
    }
}

pub fn find_attached_node_note(diagram: &Value, node_id: &str) -> Option<(String, Option<(f64, f64)>)> {
    let note_id = format!("{USER_NOTE_PREFIX}{node_id}");
    let elements = diagram.get("veElements").and_then(|v| v.as_array())?;
    let mut fallback = None;
    for item in elements {
        let Some(obj) = item.as_object() else { continue };
        if obj.get("t").and_then(|v| v.as_str()) != Some("note") {
            continue;
        }
        let Some(txt) = obj.get("text").and_then(|v| v.as_str()) else { continue };
        let xy = obj
            .get("x")
            .and_then(|v| v.as_f64())
            .zip(obj.get("y").and_then(|v| v.as_f64()));
        if obj.get("id").and_then(|v| v.as_str()) == Some(note_id.as_str()) {
            return Some((txt.to_owned(), xy));
        }
        if obj.get("to").and_then(|v| v.as_str()) == Some(node_id) && fallback.is_none() {
            fallback = Some((txt.to_owned(), xy));
        }
    }
    fallback
}

/// Inserts, updates, or deletes a sticky note attached to `node_id` inside `diagram["veElements"]`.
pub fn upsert_attached_node_note(
    diagram: &mut Value,
    node_id: &str,
    note_text: &str,
    position: Option<(f64, f64)>,
) {
    let note_id = format!("{USER_NOTE_PREFIX}{node_id}");
    let prev_xy = find_attached_node_note(diagram, node_id).and_then(|(_, xy)| xy);
    let node_color = diagram
        .get("veElements")
        .and_then(|ve| find_ve_node_color(ve, node_id))
        .unwrap_or_else(|| "muted".into());

    let Some(obj) = diagram.as_object_mut() else {
        return;
    };
    let mut list = obj
        .get("veElements")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    list.retain(|item| {
        let Some(o) = item.as_object() else { return true };
        !(o.get("t").and_then(|v| v.as_str()) == Some("note")
            && o.get("id").and_then(|v| v.as_str()) == Some(note_id.as_str()))
    });

    let trimmed = note_text.trim();
    if !trimmed.is_empty() {
        let mut note = Map::new();
        note.insert("t".into(), json!("note"));
        note.insert("id".into(), json!(note_id));
        note.insert("to".into(), json!(node_id));
        note.insert("text".into(), json!(trimmed));
        note.insert("size".into(), json!(14));
        note.insert("color".into(), json!(node_color));
        if let Some((x, y)) = position.or(prev_xy) {
            note.insert("x".into(), json!(x));
            note.insert("y".into(), json!(y));
        }
        list.push(Value::Object(note));
    }
    obj.insert("veElements".into(), Value::Array(list));
}

pub fn editable_base_id(raw_id: &str) -> Option<String> {
    let mut base = raw_id.strip_suffix("~txt").unwrap_or(raw_id);
    if let Some(stripped) = base.strip_prefix(USER_NOTE_PREFIX) {
        base = stripped;
    }
    if base.is_empty()
        || base.starts_with('_')
        || base == "uncertainties_footer"
        || base.starts_with("legend")
        || base.contains("->")
    {
        return None;
    }
    Some(base.to_owned())
}

pub fn node_label_for(diagram: &Value, base_id: &str) -> String {
    if let Some(ve) = diagram.get("veElements")
        && let Some(lbl) = find_ve_node_label(ve, base_id)
    {
        return lbl;
    }
    if let Some(nodes) = diagram.get("nodes").and_then(|v| v.as_array()) {
        for n in nodes {
            if n.get("id").and_then(|v| v.as_str()) == Some(base_id)
                && let Some(lbl) = n.get("label").and_then(|v| v.as_str())
                && !lbl.trim().is_empty()
            {
                return lbl.trim().to_owned();
            }
        }
    }
    base_id.to_owned()
}

/// Lists all attached user notes in the diagram: `(node_id, node_label, note_text)`.
pub fn list_attached_notes(diagram: &Value) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let Some(elements) = diagram.get("veElements").and_then(|v| v.as_array()) else {
        return out;
    };
    for item in elements {
        let Some(obj) = item.as_object() else { continue };
        if obj.get("t").and_then(|v| v.as_str()) != Some("note") {
            continue;
        }
        let Some(id) = obj.get("id").and_then(|v| v.as_str()) else { continue };
        let Some(node_id) = id.strip_prefix(USER_NOTE_PREFIX) else { continue };
        let Some(txt) = obj.get("text").and_then(|v| v.as_str()) else { continue };
        let label = node_label_for(diagram, node_id);
        out.push((node_id.to_owned(), label, txt.to_owned()));
    }
    out
}

const PATRICK_HAND_TTF: &[u8] = include_bytes!("../assets/PatrickHand-Regular.ttf");

static SYSTEM_FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();

pub fn system_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    SYSTEM_FONTS
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_font_data(PATRICK_HAND_TTF.to_vec());
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}

/// Tags `<g data-el-id="foo" ...>` with `id="el__foo"` so `usvg` preserves exact group bounding boxes,
/// and parses `data-note-x` / `data-note-y` coordinates for draggable user notes.
fn tag_svg_for_hitboxes(svg: &str) -> (String, BTreeMap<String, (f64, f64)>) {
    let mut note_xy = BTreeMap::new();
    let mut out = String::with_capacity(svg.len() + 256);
    let mut rest = svg;
    while let Some(pos) = rest.find("<g data-el-id=\"") {
        out.push_str(&rest[..pos]);
        let after_prefix = &rest[pos + "<g data-el-id=\"".len()..];
        let Some(end_quote) = after_prefix.find('"') else {
            out.push_str(&rest[pos..]);
            rest = "";
            break;
        };
        let el_id = &after_prefix[..end_quote];
        let tag_rest = &after_prefix[end_quote + 1..];
        let Some(tag_close) = tag_rest.find('>') else {
            out.push_str(&rest[pos..]);
            rest = "";
            break;
        };
        let attrs = &tag_rest[..tag_close];
        if let (Some(nx), Some(ny)) = (parse_attr_f64(attrs, "data-note-x="), parse_attr_f64(attrs, "data-note-y=")) {
            note_xy.insert(el_id.to_owned(), (nx, ny));
        }
        out.push_str("<g id=\"el__");
        out.push_str(el_id);
        out.push_str("\" data-el-id=\"");
        out.push_str(el_id);
        out.push('"');
        out.push_str(attrs);
        out.push('>');
        rest = &tag_rest[tag_close + 1..];
    }
    out.push_str(rest);
    (out, note_xy)
}

fn parse_attr_f64(attrs: &str, key: &str) -> Option<f64> {
    let idx = attrs.find(key)?;
    let after = &attrs[idx + key.len()..];
    let after = after.strip_prefix('"')?;
    let end = after.find('"')?;
    after[..end].parse::<f64>().ok()
}

fn collect_hitboxes(
    group: &resvg::usvg::Group,
    diagram: &Value,
    note_xy: &BTreeMap<String, (f64, f64)>,
    out: &mut Vec<DiagramHitbox>,
) {
    for node in group.children() {
        if let resvg::usvg::Node::Group(g) = node {
            if let Some(raw_id) = g.id().strip_prefix("el__")
                && let Some(base_id) = editable_base_id(raw_id)
                && let Some(bbox) = g.abs_bounding_box()
                && bbox.width() > 4.0
                && bbox.height() > 4.0
            {
                let is_user_note = raw_id.starts_with(USER_NOTE_PREFIX);
                let label = node_label_for(diagram, &base_id);
                out.push(DiagramHitbox {
                    base_id,
                    label,
                    x: bbox.x(),
                    y: bbox.y(),
                    w: bbox.width(),
                    h: bbox.height(),
                    is_user_note,
                    note_xy: note_xy.get(raw_id).copied(),
                });
            }
            collect_hitboxes(g, diagram, note_xy, out);
        }
    }
}

pub struct RasterizedDiagram {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub svg_size: (f32, f32),
    pub hitboxes: Vec<DiagramHitbox>,
}

/// Rasterizes the diagram SVG (light or dark) with Patrick Hand + system fonts,
/// extracts clickable node hitboxes, and optionally highlights `focus_node_id`.
pub fn rasterize_diagram_with_hitboxes(
    diagram_val: &Value,
    dark_mode: bool,
    focus_node_id: Option<&str>,
    max_dim: u32,
) -> Option<RasterizedDiagram> {
    let clean = strip_variants(diagram_val);
    let diag = serde_json::from_value::<ProcessDiagram>(clean).ok()?;
    let rendered = asr_core::diagram_render::render_diagram(&diag).ok()?;
    let base_svg = if dark_mode && !rendered.dark_svg.is_empty() {
        &rendered.dark_svg
    } else {
        &rendered.svg
    };
    let (tagged_svg, note_xy) = tag_svg_for_hitboxes(base_svg);

    let mut opt = resvg::usvg::Options::default();
    opt.font_family = "Patrick Hand".into();
    opt.fontdb = system_fontdb();

    let tree = resvg::usvg::Tree::from_str(&tagged_svg, &opt).ok()?;
    let size = tree.size();
    let (sw, sh) = (size.width().max(1.0), size.height().max(1.0));

    let mut hitboxes = Vec::new();
    collect_hitboxes(tree.root(), diagram_val, &note_xy, &mut hitboxes);

    // If a node is focused (e.g. from clicking an uncertainty item or editing a note), inject a highlight ring.
    let final_tree = if let Some(fid) = focus_node_id
        && let Some(hb) = hitboxes.iter().find(|h| !h.is_user_note && h.base_id == fid)
        && let Some(close_pos) = tagged_svg.rfind("</svg>")
    {
        let pad = 6.0;
        let highlight = format!(
            r##"<rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="#f59e0b" fill-opacity="0.14" stroke="#d97706" stroke-width="3" stroke-dasharray="6 4"/>"##,
            hb.x - pad,
            hb.y - pad,
            hb.w + pad * 2.0,
            hb.h + pad * 2.0
        );
        let mut highlighted = String::with_capacity(tagged_svg.len() + highlight.len());
        highlighted.push_str(&tagged_svg[..close_pos]);
        highlighted.push_str(&highlight);
        highlighted.push_str(&tagged_svg[close_pos..]);
        resvg::usvg::Tree::from_str(&highlighted, &opt).unwrap_or(tree)
    } else {
        tree
    };

    let scale = (max_dim as f32 / sw.max(sh)).min(2.0);
    let w = (sw * scale).ceil().max(1.0) as u32;
    let h = (sh * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let tf = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&final_tree, tf, &mut pixmap.as_mut());

    // tiny_skia produces premultiplied RGBA; unpremultiply for Rune Pixels::from_rgba.
    let mut rgba = pixmap.take();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }

    Some(RasterizedDiagram {
        width: w,
        height: h,
        rgba,
        svg_size: (sw, sh),
        hitboxes,
    })
}

/// Renders an SVG string to high-DPI PNG bytes (with white/dark paper background).
pub fn rasterize_svg_to_png(svg: &str, dark_mode: bool) -> Result<Vec<u8>, String> {
    let mut opt = resvg::usvg::Options::default();
    opt.font_family = "Patrick Hand".into();
    opt.fontdb = system_fontdb();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).map_err(|e| format!("SVG parse lỗi: {e}"))?;
    let size = tree.size();
    let (sw, sh) = (size.width().max(1.0), size.height().max(1.0));
    let scale = (2400.0 / sw.max(sh)).min(2.0);
    let w = (sw * scale).ceil().max(1.0) as u32;
    let h = (sh * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or_else(|| "Không tạo được ảnh PNG".to_owned())?;
    let bg = if dark_mode {
        resvg::tiny_skia::Color::from_rgba8(24, 24, 27, 255)
    } else {
        resvg::tiny_skia::Color::from_rgba8(253, 251, 247, 255)
    };
    pixmap.fill(bg);
    let tf = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, tf, &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| format!("Mã hoá PNG lỗi: {e}"))
}

/// Finds the best hitbox at SVG coordinate `(svg_x, svg_y)`, preferring user notes first, then smallest node.
pub fn hit_test(hitboxes: &[DiagramHitbox], svg_x: f32, svg_y: f32) -> Option<&DiagramHitbox> {
    let pad = 4.0;
    let mut best_note: Option<&DiagramHitbox> = None;
    let mut best_node: Option<&DiagramHitbox> = None;
    for hb in hitboxes {
        if svg_x >= hb.x - pad
            && svg_x <= hb.x + hb.w + pad
            && svg_y >= hb.y - pad
            && svg_y <= hb.y + hb.h + pad
        {
            let area = hb.w * hb.h;
            if hb.is_user_note {
                if best_note.is_none_or(|b| area < b.w * b.h) {
                    best_note = Some(hb);
                }
            } else if best_node.is_none_or(|b| area < b.w * b.h) {
                best_node = Some(hb);
            }
        }
    }
    best_note.or(best_node)
}

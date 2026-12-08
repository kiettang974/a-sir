import { invoke } from "@tauri-apps/api/core";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

import { el, whenViewRemoved } from "./dom";
import { icon } from "./icons";
import {
  type AiView,
  ensureMenuDismissListeners,
  formatProgressMeta,
  PROVIDER_NAME,
  PROVIDERS,
  type Provider,
  type RecordFlowNav,
  recordFlowTabs,
} from "./ipc";

export type DiagramStrategyId =
  | "auto"
  | "process-flow"
  | "state-machine"
  | "explained-flow"
  | "failure-branch"
  | "decision"
  | "before-after"
  | "two-views"
  | "interaction"
  | "architecture"
  | "layer-stack"
  | "data-model"
  | "incident"
  | "vulnerability"
  | "mechanism"
  | "timeline"
  | "funnel"
  | "matrix-2x2"
  | "threshold-plot"
  | "causal-loop"
  | "concept-map"
  | "concept"
  | "note"
  | "idea";

type DiagramStrategyGroup = "Quy trình & Sản phẩm" | "Kỹ thuật & Dữ liệu" | "Kinh doanh & Tư duy";

const QUICK_STRATEGY_IDS: DiagramStrategyId[] = [
  "auto",
  "process-flow",
  "decision",
  "interaction",
  "architecture",
  "before-after",
];

type DiagramStrategyOption = {
  id: DiagramStrategyId;
  group: DiagramStrategyGroup;
  label: string;
  desc: string;
  previewSvg: string;
};

const STRATEGY_GROUPS: DiagramStrategyGroup[] = [
  "Quy trình & Sản phẩm",
  "Kỹ thuật & Dữ liệu",
  "Kinh doanh & Tư duy",
];

const DIAGRAM_STRATEGIES: DiagramStrategyOption[] = [
  {
    id: "auto",
    group: "Quy trình & Sản phẩm",
    label: "Tự động theo nội dung",
    desc: "AI tự chọn dạng sơ đồ phù hợp nhất",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M24 5l2.2 5.8L32 13l-5.8 2.2L24 21l-2.2-5.8L16 13l5.8-2.2z" fill="currentColor" fill-opacity="0.14"/><path d="M11 21l1.2 3L15 25l-2.8 1-1.2 3-1.2-3L7 25l2.8-1z"/><path d="M36 20l1 2.2 2.2 1-2.2 1-1 2.2-1-2.2-2.2-1 2.2-1z"/></svg>`,
  },
  {
    id: "process-flow",
    group: "Quy trình & Sản phẩm",
    label: "Swimlane theo vai trò",
    desc: "Quy trình nhiều bộ phận, vai trò",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="42" height="26" rx="2"/><line x1="17" y1="3" x2="17" y2="29" stroke-opacity="0.4"/><line x1="31" y1="3" x2="31" y2="29" stroke-opacity="0.4"/><line x1="3" y1="9" x2="45" y2="9" stroke-opacity="0.4"/><rect x="5.5" y="12" width="9" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="19.5" y="18" width="9" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="33.5" y="21" width="9" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><path d="M14.5 14.5h3v6h2"/><path d="M28.5 20.5h3v3h2"/></svg>`,
  },
  {
    id: "state-machine",
    group: "Quy trình & Sản phẩm",
    label: "Vòng đời trạng thái",
    desc: "Chuyển trạng thái đơn hàng, hồ sơ",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="6" cy="16" r="2.6" fill="currentColor"/><rect x="13" y="11" width="11" height="10" rx="2" fill="currentColor" fill-opacity="0.14"/><rect x="30" y="5" width="11" height="8" rx="2"/><rect x="30" y="19" width="11" height="8" rx="2" stroke-dasharray="2 2"/><path d="M8.6 16H13M24 14l6-4M24 18l6 4"/></svg>`,
  },
  {
    id: "explained-flow",
    group: "Quy trình & Sản phẩm",
    label: "Hướng dẫn từng bước",
    desc: "Cột bước đánh số kèm ví dụ bên cạnh",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="7" cy="8" r="2.5" fill="currentColor"/><rect x="12" y="4.5" width="14" height="7" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="31" y="4.5" width="13" height="7" rx="1.5" stroke-opacity="0.6"/><circle cx="7" cy="22" r="2.5" fill="currentColor"/><rect x="12" y="18.5" width="14" height="7" rx="1.5"/><rect x="31" y="18.5" width="13" height="7" rx="1.5" stroke-opacity="0.6"/><path d="M19 11.5v7M26 8h5M26 22h5" stroke-dasharray="2 2"/></svg>`,
  },
  {
    id: "decision",
    group: "Quy trình & Sản phẩm",
    label: "Cây quyết định",
    desc: "Điều kiện rẽ nhánh tới kết luận",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><polygon points="24,3 32,9 24,15 16,9" fill="currentColor" fill-opacity="0.14"/><rect x="5" y="21" width="13" height="7" rx="1.5"/><rect x="30" y="21" width="13" height="7" rx="1.5" fill="currentColor" fill-opacity="0.18"/><path d="M16 9H11.5v12M32 9h4.5v12"/></svg>`,
  },
  {
    id: "before-after",
    group: "Quy trình & Sản phẩm",
    label: "Trước – Sau",
    desc: "So sánh hiện trạng và đề xuất mới",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="24" rx="2" stroke-dasharray="2 2" stroke-opacity="0.5"/><rect x="27" y="4" width="18" height="24" rx="2"/><rect x="6" y="10" width="12" height="5" rx="1" stroke-opacity="0.5"/><rect x="6" y="19" width="12" height="5" rx="1"/><rect x="30" y="10" width="12" height="5" rx="1" stroke-opacity="0.5"/><rect x="30" y="19" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.22"/><path d="M22 16h4m-1.5-2l1.5 2-1.5 2"/></svg>`,
  },
  {
    id: "failure-branch",
    group: "Quy trình & Sản phẩm",
    label: "Luồng chính & Nhánh lỗi",
    desc: "Đường thành công ở trên, nhánh lỗi/retry rẽ xuống",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="11" height="7" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="19" y="5" width="11" height="7" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="35" y="5" width="10" height="7" rx="1.5" fill="currentColor" fill-opacity="0.22"/><rect x="19" y="20" width="11" height="7" rx="1.5" stroke-dasharray="2 2"/><rect x="35" y="20" width="10" height="7" rx="1.5" stroke-dasharray="2 2"/><path d="M14 8.5h5M30 8.5h5M24.5 12v8M40 12v8"/></svg>`,
  },
  {
    id: "two-views",
    group: "Quy trình & Sản phẩm",
    label: "Hai góc nhìn song song",
    desc: "Đối chiếu người dùng vs hệ thống (hoặc 2 vai trò)",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="24" rx="2"/><rect x="27" y="4" width="18" height="24" rx="2"/><rect x="6" y="9" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.18"/><rect x="6" y="19" width="12" height="5" rx="1"/><rect x="30" y="9" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.18"/><rect x="30" y="19" width="12" height="5" rx="1"/><path d="M18 11.5h12" stroke-dasharray="2 2"/></svg>`,
  },
  {
    id: "interaction",
    group: "Kỹ thuật & Dữ liệu",
    label: "Tuần tự tương tác (Sequence)",
    desc: "Ai gọi ai, luồng API / trao đổi",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="3" width="10" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="19" y="3" width="10" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="34" y="3" width="10" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><line x1="9" y1="8" x2="9" y2="29" stroke-dasharray="2 2" stroke-opacity="0.5"/><line x1="24" y1="8" x2="24" y2="29" stroke-dasharray="2 2" stroke-opacity="0.5"/><line x1="39" y1="8" x2="39" y2="29" stroke-dasharray="2 2" stroke-opacity="0.5"/><path d="M9 13h14m-2-2l2 2-2 2"/><path d="M24 19h14m-2-2l2 2-2 2"/><path d="M39 25H10m2-2l-2 2 2 2"/></svg>`,
  },
  {
    id: "architecture",
    group: "Kỹ thuật & Dữ liệu",
    label: "Kiến trúc hệ thống",
    desc: "Dịch vụ, luồng Ghi/Đọc, DB & hàng đợi",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="10" width="10" height="12" rx="1.5" fill="currentColor" fill-opacity="0.12"/><rect x="19" y="5" width="11" height="8" rx="1.5"/><rect x="19" y="19" width="11" height="8" rx="1.5"/><ellipse cx="40" cy="12" rx="4.5" ry="2"/><path d="M35.5 12v8c0 1.1 2 2 4.5 2s4.5-.9 4.5-2v-8"/><path d="M13 14l6-4M13 18l6 4M30 9l5.5 4M30 23l5.5-4"/></svg>`,
  },
  {
    id: "layer-stack",
    group: "Kỹ thuật & Dữ liệu",
    label: "Kiến trúc phân tầng",
    desc: "Xếp lớp nền tảng → nghiệp vụ → kênh",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="4" width="36" height="6" rx="1.5"/><rect x="6" y="13" width="36" height="6" rx="1.5" fill="currentColor" fill-opacity="0.2"/><rect x="6" y="22" width="36" height="6" rx="1.5"/><path d="M24 10v3M24 19v3"/></svg>`,
  },
  {
    id: "data-model",
    group: "Kỹ thuật & Dữ liệu",
    label: "Mô hình dữ liệu (ER)",
    desc: "Thực thể, khoá chính và quan hệ bảng",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="6" width="15" height="20" rx="1.5"/><line x1="3" y1="11.5" x2="18" y2="11.5"/><line x1="6" y1="16" x2="14" y2="16" stroke-opacity="0.5"/><line x1="6" y1="20" x2="15" y2="20" stroke-opacity="0.5"/><rect x="30" y="6" width="15" height="20" rx="1.5"/><line x1="30" y1="11.5" x2="45" y2="11.5"/><line x1="33" y1="16" x2="41" y2="16" stroke-opacity="0.5"/><line x1="33" y1="20" x2="42" y2="20" stroke-opacity="0.5"/><path d="M18 16h12M21 13.5v5M30 16l-3.5-2.5M30 16l-3.5 2.5"/></svg>`,
  },
  {
    id: "incident",
    group: "Kỹ thuật & Dữ liệu",
    label: "Phân tích sự cố (4 chặng)",
    desc: "Chuyện gì → Vì sao → Tác động → Phòng ngừa",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="19" height="9" rx="1.5"/><rect x="26" y="5" width="19" height="9" rx="1.5" fill="currentColor" fill-opacity="0.14"/><rect x="3" y="18" width="19" height="9" rx="1.5"/><rect x="26" y="18" width="19" height="9" rx="1.5"/><circle cx="7" cy="9.5" r="2" fill="currentColor"/><circle cx="30" cy="9.5" r="2" fill="currentColor"/><circle cx="7" cy="22.5" r="2" fill="currentColor"/><circle cx="30" cy="22.5" r="2" fill="currentColor"/><path d="M22 9.5h4M22 22.5h4"/></svg>`,
  },
  {
    id: "mechanism",
    group: "Kỹ thuật & Dữ liệu",
    label: "Cơ chế & Trục thời gian",
    desc: "Dải ô, timeout, hoạt động bên trong",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="25" x2="44" y2="25"/><path d="M42 23l2 2-2 2"/><rect x="6" y="7" width="12" height="5" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="14" y="14" width="18" height="5" rx="1" fill="currentColor" fill-opacity="0.22"/><line x1="32" y1="5" x2="32" y2="25" stroke-dasharray="2 2"/><line x1="10" y1="23" x2="10" y2="27"/><line x1="22" y1="23" x2="22" y2="27"/><line x1="34" y1="23" x2="34" y2="27"/></svg>`,
  },
  {
    id: "vulnerability",
    group: "Kỹ thuật & Dữ liệu",
    label: "Lỗ hổng & Phòng vệ",
    desc: "Cơ chế bình thường → Điểm yếu → Tác động → Vá lỗi",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M24 4l13 4.5v7.5c0 6.5-5.5 10.5-13 12.5C16.5 26.5 11 22.5 11 16V8.5L24 4z" fill="currentColor" fill-opacity="0.14"/><path d="M19.5 16l3 3 6.5-6.5"/></svg>`,
  },
  {
    id: "timeline",
    group: "Kỹ thuật & Dữ liệu",
    label: "Trục thời gian & Cột mốc",
    desc: "Diễn tiến sự kiện, mốc bàn giao hoặc lịch sử thay đổi",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="24" x2="44" y2="24"/><circle cx="10" cy="24" r="2" fill="currentColor"/><circle cx="24" cy="24" r="2" fill="currentColor"/><circle cx="38" cy="24" r="2" fill="currentColor"/><rect x="5" y="7" width="10" height="8" rx="1.5"/><rect x="19" y="7" width="10" height="8" rx="1.5" fill="currentColor" fill-opacity="0.2"/><rect x="33" y="7" width="10" height="8" rx="1.5"/><path d="M10 15v7M24 15v7M38 15v7" stroke-dasharray="2 2"/></svg>`,
  },
  {
    id: "funnel",
    group: "Kinh doanh & Tư duy",
    label: "Phễu chuyển đổi (Funnel)",
    desc: "Tỷ lệ rơi từng bước bán hàng / tuyển dụng",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><polygon points="6,4 42,4 37,11 11,11" fill="currentColor" fill-opacity="0.1"/><polygon points="12,13 36,13 32,20 16,20" fill="currentColor" fill-opacity="0.18"/><polygon points="17,22 31,22 28,28 20,28" fill="currentColor" fill-opacity="0.28"/></svg>`,
  },
  {
    id: "matrix-2x2",
    group: "Kinh doanh & Tư duy",
    label: "Ma trận 2×2",
    desc: "So sánh ưu tiên, rủi ro – giá trị",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M8 27V4m-2 2l2-2 2 2"/><path d="M8 27h35m-2-2l2 2-2 2"/><rect x="12" y="6" width="13" height="8" rx="1"/><rect x="27" y="6" width="13" height="8" rx="1" fill="currentColor" fill-opacity="0.22"/><rect x="12" y="16" width="13" height="8" rx="1"/><rect x="27" y="16" width="13" height="8" rx="1"/></svg>`,
  },
  {
    id: "threshold-plot",
    group: "Kinh doanh & Tư duy",
    label: "Biểu đồ ngưỡng & KPI",
    desc: "So sánh số liệu và điểm vượt ngưỡng",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M7 27V5M7 27h36"/><rect x="11" y="17" width="6" height="10" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="20" y="12" width="6" height="15" rx="1" fill="currentColor" fill-opacity="0.14"/><rect x="29" y="7" width="6" height="20" rx="1" fill="currentColor" fill-opacity="0.28"/><line x1="7" y1="11" x2="43" y2="11" stroke-dasharray="2 2"/></svg>`,
  },
  {
    id: "causal-loop",
    group: "Kinh doanh & Tư duy",
    label: "Vòng lặp nhân quả",
    desc: "Tác động qua lại & điểm đòn bẩy",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="17" y="3" width="14" height="6" rx="2" fill="currentColor" fill-opacity="0.14"/><rect x="17" y="23" width="14" height="6" rx="2"/><path d="M31 6c7 2 8 15 1 19m2-1l-2 1 1-2"/><path d="M17 26c-7-2-8-15-1-19m-2 1l2-1-1 2"/></svg>`,
  },
  {
    id: "concept-map",
    group: "Kinh doanh & Tư duy",
    label: "Bản đồ khái niệm",
    desc: "Tổng hợp kiến thức & liên kết ý chính có động từ nối",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="24" cy="16" rx="7" ry="4.5" fill="currentColor" fill-opacity="0.2"/><rect x="3" y="5" width="10" height="6" rx="1.5"/><rect x="3" y="21" width="10" height="6" rx="1.5"/><rect x="35" y="5" width="10" height="6" rx="1.5"/><rect x="35" y="21" width="10" height="6" rx="1.5"/><path d="M13 9l5 4M13 23l5-4M30 13l5-4M30 19l5 4"/></svg>`,
  },
  {
    id: "concept",
    group: "Kinh doanh & Tư duy",
    label: "Giải thích khái niệm",
    desc: "Từ ví dụ đời thường / ẩn dụ → cơ chế thực tế",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><circle cx="13" cy="14" r="6" fill="currentColor" fill-opacity="0.14"/><path d="M10.5 23h5"/><rect x="27" y="7" width="17" height="16" rx="2" fill="currentColor" fill-opacity="0.2"/><path d="M19 15h8m-2-2l2 2-2 2"/></svg>`,
  },
  {
    id: "note",
    group: "Kinh doanh & Tư duy",
    label: "Ghi chú & Quyết định",
    desc: "Tóm lược bối cảnh, quyết định đã chốt và hành động",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="5" width="16" height="22" rx="2"/><line x1="7" y1="10" x2="17" y2="10"/><line x1="7" y1="15" x2="15" y2="15" stroke-opacity="0.5"/><rect x="26" y="5" width="18" height="10" rx="2" fill="currentColor" fill-opacity="0.2"/><rect x="26" y="18" width="18" height="9" rx="2"/><path d="M20 10h6M35 15v3"/></svg>`,
  },
  {
    id: "idea",
    group: "Kinh doanh & Tư duy",
    label: "Trình bày ý tưởng (Pitch)",
    desc: "Vấn đề hiện tại → Ý tưởng cốt lõi → Giá trị mang lại",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="10" width="11" height="12" rx="1.5"/><rect x="18" y="6" width="12" height="20" rx="2" fill="currentColor" fill-opacity="0.22"/><rect x="34" y="10" width="11" height="12" rx="1.5" fill="currentColor" fill-opacity="0.12"/><path d="M14 16h4M30 16h4"/></svg>`,
  },
];

function parsePreviewSvg(markup: string, className: string): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 48 32");
  const isGallery = className.includes("gallery");
  const isSm = className.includes("-sm");
  svg.setAttribute("width", isGallery ? "132" : isSm ? "24" : "44");
  svg.setAttribute("height", isGallery ? "88" : isSm ? "16" : "30");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.5");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("class", className);
  svg.setAttribute("aria-hidden", "true");
  const inner = markup.replace(/^<svg[^>]*>/i, "").replace(/<\/svg>\s*$/i, "");
  svg.innerHTML = inner;
  return svg;
}

export type UncertaintyDisplayMode = "off" | "footer" | "inline" | "badges-footer";

type UncertaintyModeOption = {
  id: UncertaintyDisplayMode;
  label: string;
  desc: string;
  previewSvg: string;
};

const UNCERTAINTY_MODES: UncertaintyModeOption[] = [
  {
    id: "off",
    label: "Không vẽ trên sơ đồ",
    desc: "Giữ sơ đồ sạch, chỉ xem danh sách mục chưa chốt bên dưới",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="4" width="14" height="8" rx="1.5" fill="currentColor" fill-opacity="0.12"/><rect x="28" y="4" width="14" height="8" rx="1.5"/><path d="M20 8h8"/><line x1="6" y1="20" x2="42" y2="20" stroke-opacity="0.35"/><line x1="8" y1="25" x2="30" y2="25" stroke-opacity="0.5"/><line x1="8" y1="29" x2="24" y2="29" stroke-opacity="0.35"/></svg>`,
  },
  {
    id: "footer",
    label: "Khung chân hình (PA 1)",
    desc: "Tự ghép khung nét đứt vàng dưới sơ đồ, không cần gọi AI",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="3" width="14" height="8" rx="1.5"/><rect x="28" y="3" width="14" height="8" rx="1.5"/><path d="M20 7h8"/><rect x="6" y="16" width="36" height="13" rx="2" stroke-dasharray="3 2" fill="currentColor" fill-opacity="0.16"/><line x1="10" y1="21" x2="32" y2="21"/><line x1="10" y1="25" x2="26" y2="25" stroke-opacity="0.6"/></svg>`,
  },
  {
    id: "inline",
    label: "Nhánh nét đứt trong luồng (PA 2)",
    desc: "AI vẽ thẳng hộp/nhánh nét đứt vàng ngay tại bước liên quan",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="14" height="9" rx="1.5"/><rect x="30" y="4" width="14" height="9" rx="1.5"/><path d="M18 8.5h12"/><rect x="26" y="19" width="18" height="9" rx="1.5" stroke-dasharray="3 2" fill="currentColor" fill-opacity="0.18"/><path d="M11 13v10.5h15" stroke-dasharray="2 2"/></svg>`,
  },
  {
    id: "badges-footer",
    label: "Mốc ?1, ?2 + Khung chú giải (PA 3)",
    desc: "Gắn chấm ?1, ?2 trên bước liên quan + bảng chú giải chân hình",
    previewSvg: `<svg viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="4" width="14" height="8" rx="1.5"/><rect x="29" y="4" width="14" height="8" rx="1.5"/><path d="M19 8h10"/><circle cx="19" cy="4" r="3" fill="currentColor"/><circle cx="43" cy="4" r="3" fill="currentColor"/><rect x="5" y="17" width="38" height="12" rx="2" stroke-dasharray="3 2" fill="currentColor" fill-opacity="0.16"/><line x1="10" y1="21.5" x2="34" y2="21.5"/><line x1="10" y1="25.5" x2="28" y2="25.5" stroke-opacity="0.6"/></svg>`,
  },
];

function findUncertaintyModeOption(id?: string | null): UncertaintyModeOption {
  return UNCERTAINTY_MODES.find((m) => m.id === id) ?? UNCERTAINTY_MODES[0];
}

function findStrategyOption(id?: string | null): DiagramStrategyOption {
  return DIAGRAM_STRATEGIES.find((s) => s.id === id) ?? DIAGRAM_STRATEGIES[0];
}

export type NodeKind = "start" | "step" | "decision" | "end";

export type DiagramNode = {
  id: string;
  kind: NodeKind;
  label: string;
  role: string;
};

export type DiagramEdge = {
  from: string;
  to: string;
  label: string;
};

export type DiagramUncertainty = {
  item: string;
  reason: string;
  nodeId?: string | null;
};

export type ProcessDiagram = {
  title: string;
  domain: string;
  summary: string;
  nodes: DiagramNode[];
  edges: DiagramEdge[];
  veElements?: unknown[];
  uncertainties: DiagramUncertainty[];
  provider?: string;
  model: string;
  strategy?: string | null;
  uncertaintyMode?: string | null;
  transcriptHash?: string | null;
  exampleId?: string;
};

type RenderedDiagram = {
  width: number;
  height: number;
  svg: string;
  darkSvg?: string;
  excalidrawJson: string;
  drawioXml: string;
};

function parseRustSvg(svgMarkup: string, zoom: number, width: number, height: number): SVGSVGElement {
  const doc = new DOMParser().parseFromString(svgMarkup, "image/svg+xml");
  const svg = doc.documentElement as unknown as SVGSVGElement;
  svg.setAttribute("width", String(Math.round(width * zoom)));
  svg.setAttribute("height", String(Math.round(height * zoom)));
  return document.importNode(svg, true);
}

async function rasterizeSvgToPng(svgMarkup: string, width: number, height: number): Promise<Uint8Array> {
  if (typeof document !== "undefined" && document.fonts?.ready) {
    await document.fonts.ready;
  }
  const scale = 2;
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(width * scale);
  canvas.height = Math.ceil(height * scale);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Không khởi tạo được bộ dựng ảnh PNG.");

  const blob = new Blob([svgMarkup], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const image = new Image();
      image.onload = () => resolve(image);
      image.onerror = () => reject(new Error("Không nạp được SVG để xuất PNG."));
      image.src = url;
    });
    ctx.scale(scale, scale);
    ctx.drawImage(img, 0, 0, width, height);
  } finally {
    URL.revokeObjectURL(url);
  }

  const outBlob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!outBlob) throw new Error("Không xuất được dữ liệu ảnh PNG.");
  return new Uint8Array(await outBlob.arrayBuffer());
}

type Links = {
  openSettings: () => void;
  openSummary: () => void;
  back: () => void;
  flow: RecordFlowNav;
};

type CachedDiagramEntry = {
  diagram: ProcessDiagram;
  rendered?: RenderedDiagram;
};

type SavedDiagramPayload = ProcessDiagram & {
  variants?: Record<string, ProcessDiagram>;
  activeKey?: string;
  source?: DiagramSource;
  initialDiagram?: ProcessDiagram;
  transcriptHash?: string | null;
  exampleId?: string;
};

type DiagramSource = "raw" | "cleaned";

type JobDiagramState = {
  running: boolean;
  startedAt: number | null;
  statusMessage: string;
  error: string | null;
  needsSettings: boolean;
  savedPath: string | null;
  diagram: ProcessDiagram | null;
  initialDiagram: ProcessDiagram | null;
  rendered: RenderedDiagram | null;
  selectedStrategy: DiagramStrategyId;
  uncertaintyMode: UncertaintyDisplayMode;
  source: DiagramSource;
  transcriptHash: string | null;
  loadedDiagramSource: DiagramSource | null;
  cache: Map<string, CachedDiagramEntry>;
  exportError: { format: "png" | "drawio" | "excalidraw" | "svg"; message: string } | null;
  exportNotice: string | null;
};

const EST_DIAGRAM_SECS = 25;
const DIAGRAM_VIEW_KEY = "asir.diagram-view.v1";

function readDiagramViewSettings(): { zoom: number; darkTheme: boolean } {
  try {
    const saved = JSON.parse(localStorage.getItem(DIAGRAM_VIEW_KEY) ?? "null") as Record<string, unknown> | null;
    return {
      zoom: typeof saved?.zoom === "number" && Number.isFinite(saved.zoom)
        ? Math.min(2.5, Math.max(0.35, saved.zoom))
        : 0.75,
      darkTheme: saved?.darkTheme === true,
    };
  } catch {
    return { zoom: 0.75, darkTheme: false };
  }
}

function saveDiagramViewSettings(zoom: number, darkTheme: boolean): void {
  try {
    localStorage.setItem(DIAGRAM_VIEW_KEY, JSON.stringify({ zoom, darkTheme }));
  } catch {
    // Keep diagram controls usable when storage is unavailable.
  }
}

const jobStates = new Map<number, JobDiagramState>();
const jobListeners = new Map<number, Set<() => void>>();

function cacheKey(
  strategy: DiagramStrategyId,
  mode: UncertaintyDisplayMode,
  source: DiagramSource = "raw",
  transcriptHash: string | null = null,
): string {
  return `${source}::${transcriptHash ?? ""}::${strategy}::${mode}`;
}

function findVeNodeText(val: unknown, targetId: string): { kind: "node"; text: string } | { kind: "skip" } | null {
  if (!val || typeof val !== "object") return null;
  if (Array.isArray(val)) {
    for (const item of val) {
      const found = findVeNodeText(item, targetId);
      if (found !== null) return found;
    }
    return null;
  }
  const obj = val as Record<string, unknown>;
  if (obj.id === targetId) {
    if (obj.t === "arrow" || obj.t === "line" || obj.t === "legend") {
      return { kind: "skip" };
    }
    for (const key of ["text", "label", "title", "name"] as const) {
      if (typeof obj[key] === "string") return { kind: "node", text: obj[key] as string };
    }
    return { kind: "node", text: "" };
  }
  for (const child of Object.values(obj)) {
    if (child && typeof child === "object") {
      const found = findVeNodeText(child, targetId);
      if (found !== null) return found;
    }
  }
  return null;
}

function findVeNodeKind(val: unknown, targetId: string): string | null {
  if (!val || typeof val !== "object") return null;
  if (Array.isArray(val)) {
    for (const item of val) {
      const kind = findVeNodeKind(item, targetId);
      if (kind) return kind;
    }
    return null;
  }
  const obj = val as Record<string, unknown>;
  if (obj.id === targetId) {
    return typeof obj.kind === "string" ? obj.kind : typeof obj.t === "string" ? obj.t : null;
  }
  for (const child of Object.values(obj)) {
    const kind = findVeNodeKind(child, targetId);
    if (kind) return kind;
  }
  return null;
}

function findVeNodeColor(val: unknown, targetId: string): string | null {
  if (!val || typeof val !== "object") return null;
  if (Array.isArray(val)) {
    for (const item of val) {
      const color = findVeNodeColor(item, targetId);
      if (color) return color;
    }
    return null;
  }
  const obj = val as Record<string, unknown>;
  if (obj.id === targetId) {
    return typeof obj.color === "string" ? obj.color : typeof obj.textColor === "string" ? obj.textColor : null;
  }
  for (const child of Object.values(obj)) {
    const color = findVeNodeColor(child, targetId);
    if (color) return color;
  }
  return null;
}

function syncUserNoteColors(diagram: ProcessDiagram): void {
  for (const item of diagram.veElements ?? []) {
    if (!item || typeof item !== "object") continue;
    const note = item as Record<string, unknown>;
    if (note.t !== "note" || typeof note.id !== "string" || !note.id.startsWith(USER_NOTE_PREFIX)) continue;
    const nodeId = typeof note.to === "string" ? note.to : note.id.slice(USER_NOTE_PREFIX.length);
    const color = findVeNodeColor(diagram.veElements, nodeId);
    if (color) note.color = color;
  }
}

const USER_NOTE_PREFIX = "user_note_";

function findAttachedNodeNote(diagram: ProcessDiagram, nodeId: string): Record<string, unknown> | undefined {
  const noteId = `${USER_NOTE_PREFIX}${nodeId}`;
  let fallback: Record<string, unknown> | undefined;
  for (const item of diagram.veElements ?? []) {
    if (!item || typeof item !== "object") continue;
    const obj = item as Record<string, unknown>;
    if (obj.t !== "note" || typeof obj.text !== "string") continue;
    if (obj.id === noteId) return obj;
    if (obj.to === nodeId) fallback ??= obj;
  }
  return fallback;
}

function upsertAttachedNodeNote(
  diagram: ProcessDiagram,
  nodeId: string,
  noteText: string,
  position?: { x: number; y: number },
): void {
  const noteId = `${USER_NOTE_PREFIX}${nodeId}`;
  const list = Array.isArray(diagram.veElements) ? [...diagram.veElements] : [];
  const previous = findAttachedNodeNote(diagram, nodeId);
  const filtered = list.filter((item) => {
    if (!item || typeof item !== "object") return true;
    const obj = item as Record<string, unknown>;
    return !(obj.t === "note" && obj.id === noteId);
  });
  const trimmed = noteText.trim();
  if (trimmed) {
    const note: Record<string, unknown> = {
      t: "note",
      id: noteId,
      to: nodeId,
      text: trimmed,
      size: 14,
      color: findVeNodeColor(diagram.veElements, nodeId) ?? "muted",
    };
    const x = position?.x ?? previous?.x;
    const y = position?.y ?? previous?.y;
    if (typeof x === "number" && typeof y === "number") Object.assign(note, { x, y });
    filtered.push(note);
  }
  diagram.veElements = filtered;
}

function findEditableNodeText(
  diagram: ProcessDiagram,
  rawId: string,
  svgEl?: SVGSVGElement,
): { id: string; text: string } | null {
  let baseId = rawId.endsWith("~txt") ? rawId.slice(0, -4) : rawId;
  if (baseId.startsWith(USER_NOTE_PREFIX)) {
    baseId = baseId.slice(USER_NOTE_PREFIX.length);
  }
  if (
    !baseId ||
    baseId.startsWith("_") ||
    baseId === "uncertainties_footer" ||
    baseId.startsWith("legend") ||
    baseId.includes("->")
  ) {
    return null;
  }
  if (diagram.veElements && diagram.veElements.length > 0) {
    const found = findVeNodeText(diagram.veElements, baseId);
    if (found?.kind === "skip") return null;
    if (found?.kind === "node") return { id: baseId, text: found.text };
  }
  const legacyNode = diagram.nodes.find((n) => n.id === baseId);
  if (legacyNode) return { id: baseId, text: legacyNode.label };

  // Macro-expanded nodes (e.g. flow steps, cards, timeline stages) carry a real data-el-id in SVG.
  if (svgEl) {
    const targetG =
      svgEl.querySelector<SVGGElement>(`g[data-el-id="${CSS.escape(baseId)}"]`) ??
      svgEl.querySelector<SVGGElement>(`g[data-el-id="${CSS.escape(rawId)}"]`);
    if (targetG) {
      const hasShapeOrText = targetG.querySelector("rect, polygon, ellipse, circle, text") !== null;
      const txtG = svgEl.querySelector<SVGGElement>(`g[data-el-id="${CSS.escape(`${baseId}~txt`)}"]`);
      if (hasShapeOrText || txtG) {
        const label = (txtG?.textContent ?? targetG.textContent ?? "").replace(/\s+/g, " ").trim();
        return { id: baseId, text: label || baseId };
      }
    }
  }
  return null;
}

function stripVariants(raw: SavedDiagramPayload): ProcessDiagram {
  const { variants: _v, activeKey: _k, source: _s, ...clean } = raw;
  return clean;
}

function hydrateCacheFromSaved(st: JobDiagramState, saved: SavedDiagramPayload): ProcessDiagram {
  if (saved.variants && typeof saved.variants === "object") {
    for (const v of Object.values(saved.variants)) {
      if (v && typeof v === "object") {
        const variant = stripVariants(v as SavedDiagramPayload);
        const strategy = findStrategyOption(variant.strategy).id;
        const mode = findUncertaintyModeOption(variant.uncertaintyMode).id;
        st.cache.set(cacheKey(strategy, mode, saved.source ?? "raw", saved.transcriptHash ?? null), {
          diagram: variant,
        });
      }
    }
  }
  const active = stripVariants(saved);
  syncUserNoteColors(active);
  const strategy = findStrategyOption(active.strategy).id;
  const mode = findUncertaintyModeOption(active.uncertaintyMode).id;
  const key = cacheKey(strategy, mode, saved.source ?? "raw", saved.transcriptHash ?? null);
  if (!st.cache.has(key)) {
    st.cache.set(key, { diagram: active });
  }
  st.selectedStrategy = strategy;
  st.uncertaintyMode = mode;
  return active;
}

function buildPersistPayload(
  st: JobDiagramState,
  active: ProcessDiagram,
  strategy: DiagramStrategyId,
  mode: UncertaintyDisplayMode,
): SavedDiagramPayload {
  const key = cacheKey(strategy, mode, st.source, st.transcriptHash);
  const cleanActive = stripVariants(active as SavedDiagramPayload);
  const existing = st.cache.get(key);
  st.cache.set(key, { diagram: cleanActive, rendered: existing?.rendered });
  const variants: Record<string, ProcessDiagram> = {};
  for (const [k, entry] of st.cache.entries()) {
    variants[k] = stripVariants(entry.diagram as SavedDiagramPayload);
  }
  return {
    ...cleanActive,
    variants,
    activeKey: key,
    source: st.source,
    initialDiagram: st.initialDiagram ?? active,
  };
}

function hasCachedStrategy(st: JobDiagramState, strategy: DiagramStrategyId): boolean {
  if (st.uncertaintyMode === "off" || st.uncertaintyMode === "footer") {
    const prefix = `${st.source}::${st.transcriptHash ?? ""}::${strategy}::`;
    for (const k of st.cache.keys()) {
      if (k.startsWith(prefix)) return true;
    }
    return false;
  }
  return st.cache.has(cacheKey(strategy, st.uncertaintyMode, st.source, st.transcriptHash));
}

function getState(id: number): JobDiagramState {
  let st = jobStates.get(id);
  if (!st) {
    st = {
      running: false,
      startedAt: null,
      statusMessage: "",
      error: null,
      needsSettings: false,
      savedPath: null,
      diagram: null,
      initialDiagram: null,
      rendered: null,
      selectedStrategy: "auto",
      uncertaintyMode: "off",
      source: "raw",
      transcriptHash: null,
      loadedDiagramSource: null,
      cache: new Map(),
      exportError: null,
      exportNotice: null,
    };
    jobStates.set(id, st);
  }
  return st;
}

function notify(id: number) {
  const listeners = jobListeners.get(id);
  if (!listeners) return;
  for (const fn of listeners) fn();
}

export function getDiagramButtonState(id: number): "idle" | "running" | "ready" | "error" {
  const st = getState(id);
  if (st.running) return "running";
  if (st.diagram && st.rendered) return "ready";
  if (st.error) return "error";
  return "idle";
}

function pickConfiguredProvider(ai: AiView | null): { provider: Provider; name: string; model: string } | null {
  if (!ai) return null;
  const usable = PROVIDERS.filter((p) => Boolean(ai.keys[p]));
  if (usable.length === 0) return null;
  const provider = usable.includes(ai.defaultProvider) ? ai.defaultProvider : usable[0];
  return {
    provider,
    name: PROVIDER_NAME[provider],
    model: ai.models[provider]?.trim() || "",
  };
}

function subscribe(id: number, fn: () => void): () => void {
  let set = jobListeners.get(id);
  if (!set) {
    set = new Set();
    jobListeners.set(id, set);
  }
  set.add(fn);
  return () => {
    set?.delete(fn);
    if (set?.size === 0) jobListeners.delete(id);
  };
}

function sanitizeFileStem(raw: string): string {
  const cleaned = raw
    .trim()
    .replace(/[\\/:*?"<>|]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  return cleaned || "so-do-quy-trinh";
}

function errorNeedsSettings(message: string): boolean {
  const lower = message.toLowerCase();
  return (
    lower.includes("api key") ||
    lower.includes("chưa có api key") ||
    lower.includes("không có quyền") ||
    lower.includes("hết hạn mức") ||
    lower.includes("limit: 0") ||
    lower.includes("giới hạn ngữ cảnh") ||
    lower.includes("model")
  );
}

/** Runs diagram generation for `id` independently of whichever recording is currently on screen. */
async function runGeneration(
  id: number,
  providerName: string,
  modelName: string,
  strategy?: DiagramStrategyId,
  uncertaintyMode?: UncertaintyDisplayMode,
  force = false,
) {
  const st = getState(id);
  if (st.running) return;
  const chosen = strategy ?? st.selectedStrategy ?? "auto";
  const chosenUncertainty = uncertaintyMode ?? st.uncertaintyMode ?? "off";
  st.selectedStrategy = chosen;
  st.uncertaintyMode = chosenUncertainty;
  const opt = findStrategyOption(chosen);
  const isRegenerate = st.diagram !== null;
  const tag = modelName ? `${providerName} (${modelName})` : providerName;
  const styleHint = chosen === "auto" ? "" : ` theo kiểu ${opt.label}`;
  st.running = true;
  st.startedAt = Date.now();
  st.error = null;
  st.needsSettings = false;
  st.exportError = null;
  st.exportNotice = null;
  st.statusMessage = isRegenerate
    ? `Đang vẽ lại sơ đồ${styleHint} bằng ${tag}…`
    : `Đang phân tích văn bản và vẽ sơ đồ${styleHint} bằng ${tag}…`;
  notify(id);

  try {
    const nextDiagram = await invoke<ProcessDiagram>("generate_diagram", {
      id,
      strategy: chosen === "auto" ? null : chosen,
      uncertaintyMode: chosenUncertainty,
      source: st.source,
      force,
    });
    let nextRendered: RenderedDiagram;
    try {
      nextRendered = await invoke<RenderedDiagram>("render_diagram", { diagram: nextDiagram });
    } catch (renderErr) {
      throw new Error(
        `Dựng hình sơ đồ thất bại: ${renderErr instanceof Error ? renderErr.message : String(renderErr)}`,
      );
    }

    const normalizedDiagram: ProcessDiagram = {
      ...nextDiagram,
      strategy: chosen === "auto" ? null : chosen,
      uncertaintyMode: chosenUncertainty,
    };
    st.transcriptHash = nextDiagram.transcriptHash ?? null;
    st.initialDiagram = {
      ...JSON.parse(JSON.stringify(normalizedDiagram)) as ProcessDiagram,
      exampleId: crypto.randomUUID(),
    };
    const key = cacheKey(chosen, chosenUncertainty, st.source, st.transcriptHash);
    st.cache.set(key, { diagram: normalizedDiagram, rendered: nextRendered });
    const payload = buildPersistPayload(st, normalizedDiagram, chosen, chosenUncertainty);

    let savedPath: string;
    try {
      savedPath = await invoke<string>("save_diagram", { id, diagram: payload });
    } catch (saveErr) {
      throw new Error(
        `Không lưu được sơ đồ mới vào máy (${String(saveErr)}). Bản sơ đồ trước đó vẫn được giữ nguyên.`,
      );
    }

    st.diagram = normalizedDiagram;
    st.rendered = nextRendered;
    st.savedPath = savedPath;
    st.error = null;
    st.needsSettings = false;
    st.exportNotice = null;
  } catch (e) {
    const raw = e instanceof Error ? e.message : String(e);
    st.error = isRegenerate ? `Tạo lại sơ đồ thất bại: ${raw}` : raw;
    st.needsSettings = errorNeedsSettings(raw);
  } finally {
    st.running = false;
    st.startedAt = null;
    st.statusMessage = "";
    notify(id);
  }
}

export function diagramPane(
  id: number,
  name: string,
  hasTranscriptText: boolean,
  links: Links,
): HTMLElement {
  const head = el("header", { className: "reader-head record-head" });
  const tabs = recordFlowTabs("diagram", links.flow);
  const scroll = el("div", { className: "diagram-scroll" });
  const pane = el("section", { className: "reader" }, head, tabs, scroll);

  let ai: AiView | null = null;
  let loadedLocal = false;
  let loadError: string | null = null;
  const viewSettings = readDiagramViewSettings();
  let zoom = viewSettings.zoom;
  let darkTheme = viewSettings.darkTheme;
  let loadingTimer: number | null = null;

  const activeSvgMarkup = (rendered: RenderedDiagram): string =>
    darkTheme && rendered.darkSvg ? rendered.darkSvg : rendered.svg;

  const stopLoadingTimer = () => {
    if (loadingTimer !== null) {
      window.clearInterval(loadingTimer);
      loadingTimer = null;
    }
  };

  const renderLoadingStage = (st: JobDiagramState): HTMLElement => {
    const fill = el("i");
    const bar = el("div", { className: "bar" }, fill);
    const meta = el("p", { className: "diagram-loading-meta" });

    const tick = () => {
      const started = st.startedAt ?? Date.now();
      const elapsedS = Math.max(0, Math.floor((Date.now() - started) / 1000));
      const pct = Math.min(94, Math.max(8, Math.round((elapsedS / EST_DIAGRAM_SECS) * 90) + 6));
      fill.style.width = `${pct}%`;
      const remain = EST_DIAGRAM_SECS - elapsedS;
      meta.textContent = formatProgressMeta(elapsedS, remain);
    };

    tick();
    stopLoadingTimer();
    loadingTimer = window.setInterval(() => {
      if (!pane.isConnected || !getState(id).running) {
        stopLoadingTimer();
        return;
      }
      tick();
    }, 1000);

    return el(
      "div",
      { className: "diagram-stage-wrap", role: "status", ariaLive: "polite" },
      el(
        "div",
        { className: "diagram-stage diagram-stage-loading" },
        el("div", { className: "diagram-spinner", ariaHidden: "true" }),
        el("p", {
          className: "diagram-loading-title",
          textContent: st.diagram ? "Đang vẽ lại sơ đồ…" : "Đang tạo sơ đồ…",
        }),
        st.statusMessage
          ? el("p", { className: "diagram-loading-sub", textContent: st.statusMessage })
          : null,
        el("div", { className: "diagram-loading-bar" }, bar),
        meta,
      ),
    );
  };

  const openModal = (diagram: ProcessDiagram, rendered: RenderedDiagram, trigger: HTMLElement) => {
    let modalZoom = 1;
    let modalZoomManual = false;
    let layoutObserver: ResizeObserver | null = null;
    let currentDiagram = diagram;
    let currentRendered = rendered;
    let cleanupNodeEditing: (() => void) | null = null;
    const stage = el("div", { className: "diagram-modal-stage" });
    const modalStageWrap = el("div", { className: "diagram-modal-stage-wrap" }, stage);
    const zoomLabel = el("span", { className: "diagram-zoom-val" });

    const renderModalSvg = () => {
      cleanupNodeEditing?.();
      cleanupNodeEditing = null;
      zoomLabel.textContent = `${Math.round(modalZoom * 100)}%`;
      stage.className = `diagram-modal-stage${darkTheme ? " dark" : ""}`;
      const modalSvg = parseRustSvg(
        activeSvgMarkup(currentRendered),
        modalZoom,
        currentRendered.width,
        currentRendered.height,
      );
      stage.replaceChildren(modalSvg);
      cleanupNodeEditing = attachNodeEditing(
        modalStageWrap,
        stage,
        modalSvg,
        currentDiagram,
        (nextDiagram, nextRendered) => {
          currentDiagram = nextDiagram;
          currentRendered = nextRendered;
          renderModalSvg();
        },
      );
    };

    const close = () => {
      layoutObserver?.disconnect();
      layoutObserver = null;
      cleanupNodeEditing?.();
      cleanupNodeEditing = null;
      backdrop.close();
      backdrop.remove();
      if (!trigger.isConnected) {
        pane.querySelector<HTMLElement>(".diagram-expand")?.focus();
      }
    };

    const modalHead = el(
      "header",
      { className: "diagram-modal-head" },
      el("h3", { textContent: diagram.title || name }),
      el(
        "div",
        { className: "diagram-zoom-group" },
        el("button", {
          className: "btn-ghost diagram-zoom-btn",
          title: "Thu nhỏ",
          ariaLabel: "Thu nhỏ sơ đồ",
          textContent: "−",
          onclick: () => {
            modalZoomManual = true;
            modalZoom = Math.max(0.2, Math.round((modalZoom - 0.15) * 100) / 100);
            renderModalSvg();
          },
        }),
        zoomLabel,
        el("button", {
          className: "btn-ghost diagram-zoom-btn",
          title: "Phóng to",
          ariaLabel: "Phóng to sơ đồ",
          textContent: "+",
          onclick: () => {
            modalZoomManual = true;
            modalZoom = Math.min(2.5, Math.round((modalZoom + 0.15) * 100) / 100);
            renderModalSvg();
          },
        }),
        el("span", { className: "diagram-stage-sep" }),
        el("button", {
          className: "btn-ghost diagram-zoom-btn",
          title: darkTheme ? "Chuyển sang nền sáng" : "Chuyển sang nền tối (Excalidraw Dark)",
          ariaLabel: darkTheme ? "Chuyển sang nền sáng" : "Chuyển sang nền tối",
          onclick: (ev: MouseEvent) => {
            darkTheme = !darkTheme;
            saveDiagramViewSettings(zoom, darkTheme);
            const btn = ev.currentTarget as HTMLButtonElement | null;
            if (btn) {
              btn.replaceChildren(icon(darkTheme ? "sun" : "moon", 16));
              btn.title = darkTheme ? "Chuyển sang nền sáng" : "Chuyển sang nền tối (Excalidraw Dark)";
              btn.setAttribute("aria-label", darkTheme ? "Chuyển sang nền sáng" : "Chuyển sang nền tối");
            }
            renderModalSvg();
            draw();
          },
        }, icon(darkTheme ? "sun" : "moon", 16)),
        el("span", { className: "diagram-stage-sep" }),
        el("button", {
          className: "btn-ghost",
          textContent: "Xuất PNG",
          onclick: () => void exportFile("png"),
        }),
        el("button", {
          className: "btn-ghost",
          textContent: "Xuất .drawio",
          onclick: () => void exportFile("drawio"),
        }),
        el("button", {
          className: "btn-primary",
          textContent: "Đóng",
          onclick: close,
        }),
      ),
    );

    const modalMode = findUncertaintyModeOption(diagram.uncertaintyMode ?? getState(id).uncertaintyMode).id;
    const modalUncertainties = el("div");
    const refreshModalUncertainties = () => {
      const next = renderUncertaintiesBlock(
        diagram,
        modalMode,
        stage.querySelector<SVGSVGElement>("svg"),
        (u, idx) => focusUncertaintyOnStage(stage, diagram, u, idx, modalMode, false),
        "diagram-modal-uncertainties",
      );
      if (next) {
        modalUncertainties.replaceWith(next);
      }
    };
    const dialog = el(
      "div",
      {
        className: "diagram-modal diagram-fullscreen-modal",
      },
      modalHead,
      modalStageWrap,
      modalUncertainties,
    );
    const backdrop = el(
      "dialog",
      {
        className: "diagram-modal-backdrop",
        ariaLabel: diagram.title || "Xem sơ đồ phóng to",
        ariaModal: "true",
        onclick: (ev) => { if (ev.target === backdrop) close(); },
        oncancel: (ev) => {
          ev.preventDefault();
          if (!modalStageWrap.querySelector(".diagram-inline-note")) close();
        },
      },
      dialog,
    );
    trigger.focus();
    document.body.append(backdrop);
    backdrop.showModal();
    renderModalSvg();
    refreshModalUncertainties();
    const fitToStage = () => {
      if (modalZoomManual || modalStageWrap.querySelector(".diagram-inline-note")) return;
      const availableWidth = Math.max(1, stage.clientWidth - 48);
      const availableHeight = Math.max(1, stage.clientHeight - 48);
      const nextZoom = Math.max(
        0.2,
        Math.min(1, availableWidth / currentRendered.width, availableHeight / currentRendered.height),
      );
      if (Math.abs(nextZoom - modalZoom) < 0.005) return;
      modalZoom = nextZoom;
      renderModalSvg();
    };
    fitToStage();
    layoutObserver = new ResizeObserver(fitToStage);
    layoutObserver.observe(stage);
  };

  const activeAi = () => pickConfiguredProvider(ai);
  const hasAnyAiKey = () => activeAi() !== null;

  const exportFile = async (format: "png" | "drawio" | "excalidraw" | "svg") => {
    const st = getState(id);
    if (!st.rendered || !st.diagram) return;
    st.exportError = null;
    st.exportNotice = null;
    draw();

    const ext = format;
    const filterName =
      format === "png"
        ? "Ảnh PNG"
        : format === "drawio"
          ? "Sơ đồ draw.io"
          : format === "excalidraw"
            ? "Sơ đồ Excalidraw"
            : "Ảnh vector SVG";
    const defaultPath = `${sanitizeFileStem(st.diagram.title || name)}.${ext}`;
    try {
      const chosen = await saveDialog({
        defaultPath,
        filters: [{ name: filterName, extensions: [ext] }],
      });
      if (!chosen) return;

      let bytes: Uint8Array;
      if (format === "png") {
        bytes = await rasterizeSvgToPng(activeSvgMarkup(st.rendered), st.rendered.width, st.rendered.height);
      } else if (format === "drawio") {
        bytes = new TextEncoder().encode(st.rendered.drawioXml);
      } else if (format === "excalidraw") {
        bytes = new TextEncoder().encode(st.rendered.excalidrawJson);
      } else {
        bytes = new TextEncoder().encode(activeSvgMarkup(st.rendered));
      }
      await invoke<string>("export_diagram_file", {
        path: chosen,
        bytes: Array.from(bytes),
      });
      try {
        await invoke("record_diagram_export", {
          id,
          initial: { ...(st.initialDiagram ?? st.diagram), source: st.source },
          finalDiagram: st.diagram,
          format: ext,
        });
        st.exportNotice = `Đã xuất tệp .${ext}: ${chosen.split(/[\\/]/).pop() ?? chosen}`;
      } catch (e) {
        st.exportNotice = `Đã xuất file, nhưng chưa lưu được ví dụ học: ${e}`;
      }
    } catch (e) {
      st.exportError = {
        format,
        message: String(e),
      };
    }
    draw();
  };

  const normalizeWords = (raw: string): string[] =>
    raw
      .toLowerCase()
      .normalize("NFC")
      .replace(/[^\p{L}\p{N}\s]+/gu, " ")
      .split(/\s+/)
      .filter((w) => w.length >= 2);

  const findElementByDataId = (svgEl: SVGSVGElement, rawId: string): SVGGraphicsElement | null => {
    const trimmed = rawId.trim();
    if (!trimmed) return null;
    for (const node of svgEl.querySelectorAll<SVGGraphicsElement>("[data-el-id]")) {
      if (node.getAttribute("data-el-id") === trimmed) return node;
    }
    return null;
  };

  const upgradeTextToShape = (svgEl: SVGSVGElement, textEl: SVGTextElement): SVGGraphicsElement => {
    const group = textEl.closest<SVGGraphicsElement>("[data-el-id]");
    const gid = group?.getAttribute("data-el-id") ?? "";
    if (gid.endsWith("~txt")) {
      const parentShape = findElementByDataId(svgEl, gid.slice(0, -4));
      if (parentShape) return parentShape;
    }
    return group ?? textEl;
  };

  const findUncertaintyTarget = (
    svgEl: SVGSVGElement,
    diagram: ProcessDiagram,
    u: DiagramUncertainty,
    idx: number,
    mode: UncertaintyDisplayMode,
  ): SVGGraphicsElement | null => {
    // Mode "footer" (PA 1): jump directly to the rendered footer card.
    if (mode === "footer") {
      const footer = findElementByDataId(svgEl, "uncertainties_footer");
      if (footer) return footer;
    }

    // Direct binding is only meaningful for a visible process node. Start/end
    // markers render as unlabeled circles, so they can never be jump targets.
    if (u.nodeId) {
      const veKind = findVeNodeKind(diagram.veElements, u.nodeId);
      const legacyKind = diagram.nodes.find((node) => node.id === u.nodeId)?.kind;
      const isFlowMarker = veKind === "start" || veKind === "end" || legacyKind === "start" || legacyKind === "end";
      if (!isFlowMarker) {
        const direct = findElementByDataId(svgEl, u.nodeId);
        if (direct) return direct;
      }
    }

    // If this diagram uses explicit nodeId links and this item intentionally has none,
    // treat it as a general/non-visual note (do not fuzzy-guess onto another node).
    const diagramUsesNodeIds = diagram.uncertainties.some((item) => Boolean(item.nodeId?.trim()));
    if (diagramUsesNodeIds && !u.nodeId?.trim()) {
      return null;
    }

    const texts = Array.from(svgEl.querySelectorAll<SVGTextElement>("text"));
    if (texts.length === 0) return null;

    const badgeTag = `?${idx + 1}`;
    const exactBadge = texts.find((t) => (t.textContent ?? "").trim() === badgeTag);
    if (exactBadge) return upgradeTextToShape(svgEl, exactBadge);

    const isLegendLabel = (raw: string) => {
      const s = raw.trim().toLowerCase();
      return s === "cần xác nhận" || s === "đã chốt" || s === "chú giải";
    };
    const isWarnStyled = (t: SVGTextElement) => {
      const fill = (t.getAttribute("fill") ?? "").toLowerCase();
      return (
        fill.includes("d97706") ||
        fill.includes("b45309") ||
        fill.includes("e8590c") ||
        fill.includes("f59e0b") ||
        fill.includes("warn")
      );
    };

    const queryWords = new Set(normalizeWords(u.item));
    if (queryWords.size === 0) return null;
    const minOverlap = queryWords.size === 1 ? 1 : 2;
    let best: SVGTextElement | null = null;
    let bestScore = 0;

    for (const t of texts) {
      const content = (t.textContent ?? "").trim();
      if (!content || isLegendLabel(content)) continue;
      // Legacy fallback only matches warn-styled or question-marked nodes, never unrelated black steps.
      if (!isWarnStyled(t) && !content.includes("?")) continue;
      const words = normalizeWords(content);
      let overlap = 0;
      for (const w of words) {
        if (queryWords.has(w)) overlap += 1;
      }
      if (overlap < minOverlap) continue;
      const warnBonus = isWarnStyled(t) ? 2.5 : 0;
      const qBonus = content.includes("?") ? 1.5 : 0;
      const score = overlap * 3 + warnBonus + qBonus;
      if (score > bestScore) {
        bestScore = score;
        best = t;
      }
    }
    if (best) return upgradeTextToShape(svgEl, best);
    return null;
  };

  const focusUncertaintyOnStage = (
    stageEl: HTMLElement | null,
    diagram: ProcessDiagram,
    u: DiagramUncertainty,
    idx: number,
    mode: UncertaintyDisplayMode,
    scrollStageIntoView = true,
  ): boolean => {
    if (!stageEl || mode === "off") return false;
    const svgEl = stageEl.querySelector<SVGSVGElement>("svg");
    if (!svgEl) return false;
    const target = findUncertaintyTarget(svgEl, diagram, u, idx, mode);
    if (!target) return false;

    const behavior = matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth";
    if (scrollStageIntoView) {
      stageEl.scrollIntoView({ behavior, block: "center" });
    }

    const stageRect = stageEl.getBoundingClientRect();
    const targetRect = target.getBoundingClientRect();
    const centerLeft =
      stageEl.scrollLeft + (targetRect.left - stageRect.left) + targetRect.width / 2 - stageEl.clientWidth / 2;
    const centerTop =
      stageEl.scrollTop + (targetRect.top - stageRect.top) + targetRect.height / 2 - stageEl.clientHeight / 2;
    stageEl.scrollTo({
      left: Math.max(0, centerLeft),
      top: Math.max(0, centerTop),
      behavior,
    });

    svgEl.querySelectorAll(".diagram-focus-ring").forEach((n) => n.remove());
    svgEl.querySelectorAll(".diagram-focus-shake").forEach((n) => n.classList.remove("diagram-focus-shake"));

    const shakeNodes: Element[] = [target];
    const targetId = target.getAttribute("data-el-id");
    if (targetId && !targetId.endsWith("~txt")) {
      const textGroup = findElementByDataId(svgEl, `${targetId}~txt`);
      if (textGroup) shakeNodes.push(textGroup);
    }
    for (const node of shakeNodes) {
      node.classList.add("diagram-focus-shake");
    }
    window.setTimeout(() => {
      for (const node of shakeNodes) {
        node.classList.remove("diagram-focus-shake");
      }
    }, 1500);

    try {
      const bbox = target.getBBox();
      const isTextOnly = target.tagName.toLowerCase() === "text";
      const padX = isTextOnly ? Math.max(24, bbox.width * 0.25) : 10;
      const padY = isTextOnly ? Math.max(20, bbox.height * 0.45) : 10;
      const ring = document.createElementNS("http://www.w3.org/2000/svg", "rect");
      ring.setAttribute("class", "diagram-focus-ring");
      ring.setAttribute("x", String(bbox.x - padX));
      ring.setAttribute("y", String(bbox.y - padY));
      ring.setAttribute("width", String(bbox.width + padX * 2));
      ring.setAttribute("height", String(bbox.height + padY * 2));
      ring.setAttribute("rx", "12");
      svgEl.append(ring);
      window.setTimeout(() => ring.remove(), 2200);
    } catch {
      // Ignore getBBox errors on detached SVGs.
    }
    return true;
  };

  const renderUncertaintiesBlock = (
    diagram: ProcessDiagram,
    mode: UncertaintyDisplayMode,
    svgEl: SVGSVGElement | null,
    onJump: (u: DiagramUncertainty, idx: number) => boolean,
    extraClass = "",
  ): HTMLElement | null => {
    if (diagram.uncertainties.length === 0) return null;
    const copyUncertainty = async (text: string, button: HTMLButtonElement) => {
      try {
        await writeText(text);
        button.classList.add("copied");
        button.dataset.tip = "Đã chép";
        button.setAttribute("aria-label", "Đã chép");
        window.setTimeout(() => {
          if (!button.isConnected) return;
          button.classList.remove("copied");
          button.dataset.tip = "Sao chép";
          button.setAttribute("aria-label", "Sao chép");
        }, 1400);
      } catch {
        button.dataset.tip = "Lỗi sao chép";
        button.setAttribute("aria-label", "Lỗi sao chép");
      }
    };
    const uncertaintyText = (u: DiagramUncertainty, idx: number) =>
      `?${idx + 1} ${u.item || "Chi tiết chưa rõ"}${u.reason ? `: ${u.reason}` : ""}`;

    return el(
      "div",
      { className: `diagram-uncertainties-wrap${extraClass ? ` ${extraClass}` : ""}` },
      el(
        "details",
        { className: "diagram-uncertainties" },
        el(
          "summary",
          { className: "diagram-uncertainties-summary" },
          el("span", { textContent: `Cần xác nhận (${diagram.uncertainties.length})` }),
          el("span", { className: "diagram-uncertainties-toggle", ariaHidden: "true" }, icon("chevronDown", 20)),
        ),
        el(
          "ul",
          { className: "diagram-uncertainty-list" },
          ...diagram.uncertainties.map((u, idx) => {
            const hasTarget =
              mode !== "off" &&
              svgEl !== null &&
              findUncertaintyTarget(svgEl, diagram, u, idx, mode) !== null;
            const copyButton = el(
              "button",
              {
                className: "icon-btn-sm diagram-uncertainty-copy",
                type: "button",
                title: "Sao chép",
                onclick: (ev: MouseEvent) => {
                  ev.stopPropagation();
                  void copyUncertainty(uncertaintyText(u, idx), ev.currentTarget as HTMLButtonElement);
                },
              },
              icon("copy", 15),
            );
            copyButton.setAttribute("aria-label", "Sao chép");
            return el(
              "li",
              {},
              el("span", { className: "diagram-q-badge", textContent: `?${idx + 1}` }),
              el("strong", { textContent: u.item || "Chi tiết chưa rõ" }),
              u.reason ? el("span", { textContent: `: ${u.reason}` }) : null,
              hasTarget
                ? el("button", {
                    className: "link diagram-jump-link",
                    textContent: mode === "footer" ? "Xem ở khung chú giải" : "Xem trên biểu đồ",
                    onclick: (ev: MouseEvent) => {
                      ev.preventDefault();
                      onJump(u, idx);
                    },
                  })
                : null,
              copyButton,
            );
          }),
        ),
      ),
      (() => {
        const button = el(
          "button",
          {
            className: "icon-btn diagram-uncertainties-copy-all",
            type: "button",
            title: "Sao chép tất cả",
            onclick: () => {
              const text = diagram.uncertainties.map(uncertaintyText).join("\n");
              void copyUncertainty(text, button);
            },
          },
          icon("copy", 15),
        );
        button.setAttribute("aria-label", "Sao chép tất cả");
        return button;
      })(),
    );
  };

  const triggerGenerate = (
    strategy?: DiagramStrategyId,
    uncertaintyMode?: UncertaintyDisplayMode,
    force = false,
  ) => {
    if (!hasTranscriptText) return;
    const picked = activeAi();
    if (!picked) {
      const st = getState(id);
      st.error = "Thêm API key để tạo sơ đồ.";
      st.needsSettings = true;
      draw();
      return;
    }
    void runGeneration(id, picked.name, picked.model, strategy, uncertaintyMode, force);
  };

  const activateCachedVariant = async (
    strategy: DiagramStrategyId,
    mode: UncertaintyDisplayMode,
    entry: CachedDiagramEntry,
    notice?: string | null,
  ) => {
    const st = getState(id);
    const diagram: ProcessDiagram = {
      ...entry.diagram,
      strategy: strategy === "auto" ? null : strategy,
      uncertaintyMode: mode,
    };
    const rendered =
      entry.rendered && entry.diagram.uncertaintyMode === mode
        ? entry.rendered
        : await invoke<RenderedDiagram>("render_diagram", { diagram });
    st.cache.set(cacheKey(strategy, mode, st.source, st.transcriptHash), { diagram, rendered });
    st.selectedStrategy = strategy;
    st.uncertaintyMode = mode;
    st.diagram = diagram;
    st.rendered = rendered;
    st.error = null;
    st.exportError = null;
    st.exportNotice = notice ?? null;
    try {
      const payload = buildPersistPayload(st, diagram, strategy, mode);
      st.savedPath = await invoke<string>("save_diagram", { id, diagram: payload });
    } catch {
      // Keep working in memory even if disk persistence fails.
    }
    draw();
  };

  const applyStrategy = async (strategy: DiagramStrategyId) => {
    const st = getState(id);
    if (!st.diagram) {
      st.selectedStrategy = strategy;
      draw();
      scroll.querySelector<HTMLElement>(".diagram-strategy-trigger")?.focus();
      return;
    }
    const mode = st.uncertaintyMode;
    const exact = st.cache.get(cacheKey(strategy, mode, st.source, st.transcriptHash));
    if (exact) {
      await activateCachedVariant(strategy, mode, exact);
      return;
    }
    if (mode === "off" || mode === "footer") {
      const prefix = `${st.source}::${st.transcriptHash ?? ""}::${strategy}::`;
      for (const [k, entry] of st.cache.entries()) {
        if (k.startsWith(prefix)) {
          await activateCachedVariant(strategy, mode, entry);
          return;
        }
      }
    }
    st.selectedStrategy = strategy;
    triggerGenerate(strategy, mode);
  };

  const applyUncertaintyMode = async (mode: UncertaintyDisplayMode) => {
    const st = getState(id);
    st.uncertaintyMode = mode;
    if (!st.diagram) {
      draw();
      return;
    }
    // Modes "off" and "footer" re-render immediately in Rust with zero AI calls.
    // Prefer restoring an existing clean cached variant (e.g. "off") when switching back from PA 2/3.
    if (mode === "off" || mode === "footer") {
      const exact = st.cache.get(cacheKey(st.selectedStrategy, mode, st.source, st.transcriptHash));
      if (exact) {
        await activateCachedVariant(
          st.selectedStrategy,
          mode,
          exact,
          mode === "footer"
            ? "Đã ghép khung Cần xác nhận vào chân sơ đồ."
            : "Đã chuyển sang bản sơ đồ không vẽ phần Cần xác nhận.",
        );
        return;
      }
      const cleanBase =
        mode === "footer"
          ? st.cache.get(cacheKey(st.selectedStrategy, "off", st.source, st.transcriptHash))?.diagram ?? st.diagram
          : st.diagram;
      const updated: ProcessDiagram = { ...cleanBase, uncertaintyMode: mode };
      try {
        const nextRendered = await invoke<RenderedDiagram>("render_diagram", { diagram: updated });
        st.cache.set(cacheKey(st.selectedStrategy, mode, st.source, st.transcriptHash), {
          diagram: updated,
          rendered: nextRendered,
        });
        const payload = buildPersistPayload(st, updated, st.selectedStrategy, mode);
        st.savedPath = await invoke<string>("save_diagram", { id, diagram: payload });
        st.diagram = updated;
        st.rendered = nextRendered;
        st.exportNotice =
          mode === "footer"
            ? "Đã ghép khung Cần xác nhận vào chân sơ đồ."
            : "Đã ẩn khung Cần xác nhận khỏi sơ đồ.";
      } catch (e) {
        st.error = `Không cập nhật được hiển thị Cần xác nhận: ${e}`;
      }
      draw();
      return;
    }
    // Modes "inline" and "badges-footer": reuse cached variant for this (strategy, mode) if available.
    const cached = st.cache.get(cacheKey(st.selectedStrategy, mode, st.source, st.transcriptHash));
    if (cached) {
      await activateCachedVariant(st.selectedStrategy, mode, cached);
      return;
    }
    triggerGenerate(st.selectedStrategy, mode);
  };

  const renderUncertaintyDropdown = (st: JobDiagramState): HTMLElement => {
    ensureMenuDismissListeners();
    const current = findUncertaintyModeOption(st.uncertaintyMode);
    const details = el("details", { className: "diagram-type-menu" }) as HTMLDetailsElement;
    const summary = el(
      "summary",
      {
        className: `btn-ghost diagram-type-trigger${st.running ? " disabled" : ""}`,
        title: "Hiện mục xác nhận",
        ariaDisabled: String(st.running),
        onclick: (event) => { if (st.running) event.preventDefault(); },
      },
      parsePreviewSvg(current.previewSvg, "diagram-type-thumb-sm"),
      el("span", { className: "diagram-type-trigger-label", textContent: `Cần xác nhận: ${current.label}` }),
      el("span", { className: "diagram-type-caret", textContent: "▾" }),
    );
    summary.setAttribute("aria-label", `Hiển thị Cần xác nhận (${current.label})`);

    const panel = el(
      "div",
      { className: "diagram-type-panel", role: "group", ariaLabel: "Cách hiển thị Cần xác nhận" },
      ...UNCERTAINTY_MODES.map((opt) =>
        el(
          "button",
          {
            className: `diagram-type-item${opt.id === current.id ? " active" : ""}`,
            ariaPressed: String(opt.id === current.id),
            disabled: st.running,
            onclick: () => {
              details.open = false;
              summary.focus();
              void applyUncertaintyMode(opt.id);
            },
          },
          el("span", { className: "diagram-type-thumb" }, parsePreviewSvg(opt.previewSvg, "diagram-type-svg")),
          el(
            "span",
            { className: "diagram-type-meta" },
            el("span", { className: "diagram-type-name", textContent: opt.label }),
            el("span", { className: "diagram-type-desc", textContent: opt.desc }),
          ),
        ),
      ),
    );
    details.append(summary, panel);
    return details;
  };

  const openStrategyGalleryModal = (st: JobDiagramState, trigger: HTMLElement) => {
    let activeGroup: DiagramStrategyGroup | "Tất cả" = "Tất cả";
    let searchQuery = "";
    const currentId = findStrategyOption(st.selectedStrategy).id;
    const grid = el("div", { className: "diagram-gallery-grid" });
    const tabsWrap = el("div", { className: "diagram-gallery-tabs", role: "group", ariaLabel: "Lọc theo nhóm mẫu sơ đồ" });
    const search = el("input", {
      id: "diagram-gallery-search",
      className: "search-box-input",
      type: "text",
      autofocus: true,
      oninput: (event) => {
        searchQuery = (event.currentTarget as HTMLInputElement).value.trim().toLocaleLowerCase("vi");
        renderGallery();
      },
    });
    const searchBar = el(
      "div",
      { className: "diagram-gallery-search" },
      el(
        "div",
        { className: "search-box" },
        el(
          "div",
          { className: "search-box-field" },
          el("label", {
            htmlFor: search.id,
            className: "field-label",
            textContent: "Tìm theo tên hoặc mô tả sơ đồ",
          }),
          search,
        ),
        el(
          "button",
          {
            type: "button",
            className: "search-box-clear",
            title: "Xóa nội dung tìm kiếm",
            ariaLabel: "Xóa nội dung tìm kiếm",
            onclick: () => {
              search.value = "";
              searchQuery = "";
              renderGallery();
              search.focus();
            },
          },
          icon("close", 13),
        ),
      ),
    );

    const close = () => {
      backdrop.close();
      backdrop.remove();
    };

    const renderGallery = () => {
      const groups: (DiagramStrategyGroup | "Tất cả")[] = ["Tất cả", ...STRATEGY_GROUPS];
      tabsWrap.replaceChildren(
        ...groups.map((g) =>
          el("button", {
            className: `settings-tab${activeGroup === g ? " active" : ""}`,
            textContent: g,
            ariaPressed: String(activeGroup === g),
            onclick: () => {
              activeGroup = g;
              renderGallery();
              tabsWrap.querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
            },
          }),
        ),
      );

      const items =
        activeGroup === "Tất cả"
          ? DIAGRAM_STRATEGIES
          : DIAGRAM_STRATEGIES.filter((s) => s.group === activeGroup);
      const matchingItems = searchQuery
        ? items.filter((s) => `${s.label} ${s.desc}`.toLocaleLowerCase("vi").includes(searchQuery))
        : items;

      grid.replaceChildren(
        ...(matchingItems.length
          ? matchingItems.map((opt) => {
          const cached = hasCachedStrategy(st, opt.id);
          const isCurrent = opt.id === currentId;
          return el(
            "button",
            {
              className: `diagram-gallery-card${isCurrent ? " active" : ""}`,
              disabled: st.running || !hasTranscriptText,
              onclick: () => {
                close();
                void applyStrategy(opt.id);
              },
            },
            el(
              "div",
              { className: "diagram-gallery-preview" },
              parsePreviewSvg(opt.previewSvg, "diagram-gallery-svg"),
            ),
            el(
              "div",
              { className: "diagram-gallery-body" },
              el(
                "div",
                { className: "diagram-type-name" },
                el("span", { textContent: opt.label }),
                cached ? el("span", { className: "diagram-type-cached", textContent: "Đã có" }) : null,
              ),
              el("p", { className: "diagram-gallery-desc", textContent: opt.desc }),
              el("span", { className: "diagram-gallery-group", textContent: opt.group }),
            ),
          );
            })
          : [el("p", { className: "diagram-gallery-empty", textContent: "Không tìm thấy mẫu sơ đồ phù hợp." })]),
      );
    };

    const modalHead = el(
      "header",
      { className: "diagram-modal-head" },
      el("h3", { textContent: `Chọn mẫu sơ đồ (${DIAGRAM_STRATEGIES.length} mẫu)` }),
      el("button", { className: "btn-ghost", textContent: "Đóng", onclick: close }),
    );
    const dialog = el(
      "div",
      {
        className: "diagram-modal diagram-gallery-modal",
      },
      modalHead,
      tabsWrap,
      searchBar,
      grid,
    );
    const backdrop = el(
      "dialog",
      {
        className: "diagram-modal-backdrop",
        ariaLabel: "Thư viện mẫu sơ đồ",
        ariaModal: "true",
        onclick: (ev) => { if (ev.target === backdrop) close(); },
        oncancel: (ev) => {
          ev.preventDefault();
          close();
        },
      },
      dialog,
    );
    trigger.focus();
    document.body.append(backdrop);
    renderGallery();
    backdrop.showModal();
  };

  const renderStrategyDropdown = (st: JobDiagramState): HTMLElement => {
    ensureMenuDismissListeners();
    const current = findStrategyOption(st.selectedStrategy);
    const details = el("details", { className: "diagram-type-menu" }) as HTMLDetailsElement;
    const summary = el(
      "summary",
      {
        className: `btn-ghost diagram-type-trigger diagram-strategy-trigger${st.running ? " disabled" : ""}`,
        title: st.diagram ? "Đổi kiểu và tạo lại sơ đồ" : "Chọn kiểu sơ đồ",
        ariaDisabled: String(st.running),
        onclick: (event) => { if (st.running) event.preventDefault(); },
      },
      parsePreviewSvg(current.previewSvg, "diagram-type-thumb-sm"),
      el("span", { className: "diagram-type-trigger-label", textContent: `Kiểu: ${current.label}` }),
      el("span", { className: "diagram-type-caret", textContent: "▾" }),
    );
    summary.setAttribute("aria-label", `Đổi kiểu sơ đồ (hiện tại: ${current.label})`);

    const quickIds = QUICK_STRATEGY_IDS.includes(current.id)
      ? QUICK_STRATEGY_IDS
      : [...QUICK_STRATEGY_IDS, current.id];
    const quickOptions = quickIds
      .map((sid) => DIAGRAM_STRATEGIES.find((s) => s.id === sid))
      .filter((s): s is DiagramStrategyOption => Boolean(s));

    const panel = el(
      "div",
      { className: "diagram-type-panel", role: "group", ariaLabel: "Chọn kiểu sơ đồ" },
      el("div", { className: "diagram-type-group", textContent: "Dùng nhiều nhất" }),
      ...quickOptions.map((opt) => {
        const cached = hasCachedStrategy(st, opt.id);
        return el(
          "button",
          {
            className: `diagram-type-item${opt.id === current.id ? " active" : ""}`,
            ariaPressed: String(opt.id === current.id),
            disabled: st.running || !hasTranscriptText,
            onclick: () => {
              details.open = false;
              summary.focus();
              void applyStrategy(opt.id);
            },
          },
          el("span", { className: "diagram-type-thumb" }, parsePreviewSvg(opt.previewSvg, "diagram-type-svg")),
          el(
            "span",
            { className: "diagram-type-meta" },
            el(
              "span",
              { className: "diagram-type-name" },
              el("span", { textContent: opt.label }),
              cached ? el("span", { className: "diagram-type-cached", textContent: "Đã có" }) : null,
            ),
            el("span", { className: "diagram-type-desc", textContent: opt.desc }),
          ),
        );
      }),
      el(
        "button",
        {
          className: "diagram-type-more",
          disabled: st.running || !hasTranscriptText,
          onclick: () => {
            details.open = false;
            openStrategyGalleryModal(st, summary);
          },
        },
        el("span", { className: "diagram-type-more-plus", textContent: "+" }),
        el("span", { textContent: `Xem tất cả ${DIAGRAM_STRATEGIES.length} mẫu hình minh hoạ…` }),
      ),
    );
    details.append(summary, panel);
    return details;
  };

  const attachNodeEditing = (
    stageWrap: HTMLElement,
    stageEl: HTMLElement,
    svgEl: SVGSVGElement,
    diagram: ProcessDiagram,
    onSaved?: (nextDiagram: ProcessDiagram, nextRendered: RenderedDiagram) => void,
  ): (() => void) => {
    let activeInline: HTMLElement | null = null;
    let saving = false;
    let suppressClick = false;
    let cancelDrag: (() => void) | undefined;
    const closeInline = () => {
      activeInline?.remove();
      activeInline = null;
    };

    const groups = svgEl.querySelectorAll<SVGGElement>("g[data-el-id]");
    for (const g of groups) {
      const rawId = g.getAttribute("data-el-id") ?? "";
      if (findEditableNodeText(diagram, rawId, svgEl)) {
        g.classList.add("diagram-node-editable");
        if (g.hasAttribute("data-note-x")) g.classList.add("diagram-saved-note");
      }
    }

    const saveNote = async (nodeId: string, text: string, position?: { x: number; y: number }) => {
      const st = getState(id);
      if (saving || st.diagram !== diagram) return;
      saving = true;
      const strategy = st.selectedStrategy;
      const mode = st.uncertaintyMode;
      const cloned: ProcessDiagram = JSON.parse(JSON.stringify(diagram));
      upsertAttachedNodeNote(cloned, nodeId, text, position);
      try {
        const nextRendered = await invoke<RenderedDiagram>("render_diagram", { diagram: cloned });
        if (st.diagram !== diagram) return;
        const payload = buildPersistPayload({ ...st, cache: new Map(st.cache) }, cloned, strategy, mode);
        st.savedPath = await invoke<string>("save_diagram", { id, diagram: payload });
        st.cache.set(cacheKey(strategy, mode, st.source, st.transcriptHash), { diagram: cloned, rendered: nextRendered });
        if (st.diagram === diagram) {
          st.diagram = cloned;
          st.rendered = nextRendered;
          onSaved?.(cloned, nextRendered);
          draw();
        }
      } catch (e) {
        st.error = `Không lưu được ghi chú nút: ${e}`;
        draw();
      } finally {
        saving = false;
      }
    };

    const onStagePointerDown = (ev: PointerEvent) => {
      suppressClick = false;
      if (ev.button !== 0 || !ev.isPrimary || saving || activeInline || cancelDrag) return;
      const group = (ev.target as Element | null)?.closest<SVGGElement>("g.diagram-saved-note");
      const matrix = svgEl.getScreenCTM();
      if (!group || !matrix) return;
      const nodeId = (group.dataset.elId ?? "").slice(USER_NOTE_PREFIX.length);
      const note = findAttachedNodeNote(diagram, nodeId)?.text;
      const x = Number(group.getAttribute("data-note-x"));
      const y = Number(group.getAttribute("data-note-y"));
      if (typeof note !== "string" || !note.trim() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const inverse = matrix.inverse();
      const startClient = { x: ev.clientX, y: ev.clientY };
      const delta = (event: PointerEvent) => {
        // Transform a vector (w=0), so scrolling/layout translation during a drag
        // cannot be mistaken for movement of the note itself.
        const vector = new DOMPoint(
          event.clientX - startClient.x,
          event.clientY - startClient.y,
          0,
          0,
        ).matrixTransform(inverse);
        return { x: vector.x, y: vector.y };
      };
      let moved = false;
      let frame = 0;
      let latestOffset = { x: 0, y: 0 };
      const applyOffset = () => {
        frame = 0;
        group.setAttribute("transform", `translate(${latestOffset.x} ${latestOffset.y})`);
      };
      const onLostPointerCapture = () => stop();
      const move = (event: PointerEvent) => {
        if (event.pointerId !== ev.pointerId) return;
        if (!moved && Math.hypot(event.clientX - ev.clientX, event.clientY - ev.clientY) < 4) return;
        moved = true;
        latestOffset = delta(event);
        if (!frame) frame = requestAnimationFrame(applyOffset);
        group.classList.add("diagram-note-dragging");
      };
      const stop = (clearTransform = true) => {
        if (frame) cancelAnimationFrame(frame);
        frame = 0;
        group.removeEventListener("pointermove", move);
        group.removeEventListener("pointerup", drop);
        group.removeEventListener("lostpointercapture", onLostPointerCapture);
        if (group.hasPointerCapture(ev.pointerId)) group.releasePointerCapture(ev.pointerId);
        if (clearTransform) group.removeAttribute("transform");
        group.classList.remove("diagram-note-dragging");
        cancelDrag = undefined;
      };
      const drop = (event: PointerEvent) => {
        if (event.pointerId !== ev.pointerId) return;
        latestOffset = delta(event);
        if (frame) cancelAnimationFrame(frame);
        frame = 0;
        if (moved) applyOffset();
        stop(false);
        if (!moved) return;
        suppressClick = true;
        void saveNote(nodeId, note, { x: x + latestOffset.x, y: y + latestOffset.y })
          .finally(() => group.removeAttribute("transform"));
      };
      cancelDrag = stop;
      group.setPointerCapture(ev.pointerId);
      group.addEventListener("pointermove", move);
      group.addEventListener("pointerup", drop);
      group.addEventListener("lostpointercapture", onLostPointerCapture);
    };

    const onStageClick = (ev: MouseEvent) => {
      if (suppressClick || saving) return;
      const clickedGroup = (ev.target as Element | null)?.closest<SVGGElement>("g[data-el-id]");
      if (!clickedGroup) {
        closeInline();
        return;
      }
      const rawId = clickedGroup.getAttribute("data-el-id") ?? "";
      const found = findEditableNodeText(diagram, rawId, svgEl);
      if (!found) {
        closeInline();
        return;
      }
      ev.stopPropagation();
      closeInline();

      const noteText = findAttachedNodeNote(diagram, found.id)?.text;
      const existingNote = typeof noteText === "string" ? noteText : "";
      const isClickingExistingNote = rawId.startsWith(USER_NOTE_PREFIX);
      const editor = el("div", {
        className: "diagram-inline-note",
        contentEditable: "true",
        role: "textbox",
        ariaMultiLine: "true",
        spellcheck: false,
        ariaLabel: `Ghi chú cho ${found.text}`,
        onclick: (pev: MouseEvent) => pev.stopPropagation(),
      });
      editor.dataset.placeholder = "Ghi chú…";
      editor.innerText = existingNote;

      let finished = false;
      const commit = () => {
        if (finished) return;
        finished = true;
        const trimmed = (editor.innerText ?? "").replace(/\r\n/g, "\n").trim();
        closeInline();
        if (trimmed !== existingNote.trim()) void saveNote(found.id, trimmed);
      };

      editor.addEventListener("keydown", (kev) => {
        if (kev.key === "Escape") {
          kev.preventDefault();
          kev.stopPropagation();
          finished = true;
          closeInline();
        }
      });
      editor.addEventListener("blur", commit);

      const wrapRect = stageWrap.getBoundingClientRect();
      const targetRect = clickedGroup.getBoundingClientRect();
      const rawLeft = isClickingExistingNote
        ? targetRect.left - wrapRect.left - 4
        : targetRect.right - wrapRect.left + 16;
      const rawTop = isClickingExistingNote
        ? targetRect.top - wrapRect.top - 4
        : targetRect.top - wrapRect.top + Math.max(0, (targetRect.height - 32) / 2);
      const left = Math.max(12, Math.min(wrapRect.width - 216, rawLeft));
      const top = Math.max(48, Math.min(wrapRect.height - 64, rawTop));
      editor.style.left = `${Math.round(left)}px`;
      editor.style.top = `${Math.round(top)}px`;
      stageWrap.append(editor);
      activeInline = editor;
      editor.focus();
      const sel = window.getSelection();
      if (sel) {
        const range = document.createRange();
        range.selectNodeContents(editor);
        range.collapse(false);
        sel.removeAllRanges();
        sel.addRange(range);
      }
    };

    stageEl.addEventListener("click", onStageClick);
    stageEl.addEventListener("pointerdown", onStagePointerDown);
    return () => {
      cancelDrag?.();
      closeInline();
      stageEl.removeEventListener("click", onStageClick);
      stageEl.removeEventListener("pointerdown", onStagePointerDown);
    };
  };

  const renderSourceSelect = (st: JobDiagramState): HTMLElement => {
    const sel = el(
      "select",
      {
        className: "field diagram-source-select",
        id: "diagram-source",
        ariaLabel: "Nguồn văn bản",
        disabled: st.running,
        onchange: () => {
          const nextSource = (sel.value === "cleaned" ? "cleaned" : "raw") as DiagramSource;
          if (nextSource === st.source) return;
          st.source = nextSource;
          st.transcriptHash = null;
          st.loadedDiagramSource = nextSource;
          st.diagram = null;
          st.initialDiagram = null;
          st.rendered = null;
          st.error = null;
          st.exportError = null;
          st.exportNotice = null;
          draw();
          triggerGenerate(st.selectedStrategy, st.uncertaintyMode);
          pane.querySelector<HTMLSelectElement>("#diagram-source")?.focus();
        },
      },
      el("option", {
        value: "raw",
        selected: st.source === "raw",
        textContent: "Bản chép gốc",
      }),
      el("option", {
        value: "cleaned",
        selected: st.source === "cleaned",
        textContent: "Bản làm sạch",
      }),
    ) as HTMLSelectElement;
    return sel;
  };

  const renderNoticeBanner = (st: JobDiagramState): HTMLElement | null => {
    if (st.running) return null;
    if (st.error) {
      return el(
        "div",
        { className: "diagram-banner bad", role: "alert" },
        el("span", { textContent: st.error }),
        el(
          "div",
          { className: "diagram-banner-actions" },
          st.needsSettings
            ? el("button", {
                className: "link",
                textContent: "Mở Cấu hình",
                onclick: links.openSettings,
              })
            : null,
          st.diagram && hasTranscriptText && hasAnyAiKey()
            ? el("button", {
                className: "link",
                textContent: "Thử lại",
                onclick: () => triggerGenerate(undefined, undefined, true),
              })
            : null,
        ),
      );
    }
    if (st.exportError) {
      const fmt = st.exportError.format;
      return el(
        "div",
        { className: "diagram-banner bad", role: "alert" },
        el("span", { textContent: st.exportError.message }),
        el(
          "div",
          { className: "diagram-banner-actions" },
          el("button", {
            className: "link",
            textContent: "Chọn nơi lưu khác",
            onclick: () => void exportFile(fmt),
          }),
        ),
      );
    }
    if (st.exportNotice) {
      return el(
        "div",
        { className: "diagram-banner", role: "status" },
        el("span", { textContent: st.exportNotice }),
      );
    }
    return null;
  };

  const draw = () => {
    if (!pane.isConnected && loadedLocal) return;
    stopLoadingTimer();
    const st = getState(id);
    const diagramTab = tabs.querySelector<HTMLButtonElement>("#record-flow-diagram");
    if (diagramTab) diagramTab.textContent = st.running ? "Đang vẽ sơ đồ…" : "Sơ đồ";

    if (!loadedLocal) {
      head.replaceChildren(
        el("div", { className: "reader-head-top" }, el("h2", { textContent: name })),
      );
      scroll.replaceChildren(
        el("p", { className: "hint", textContent: "Đang mở dữ liệu sơ đồ trên máy…" }),
      );
      return;
    }

    if (st.diagram && st.rendered) {
      const rendered = st.rendered;
      const diagram = st.diagram;

      const picked = activeAi();
      const restoreStrategyFocus = head.contains(document.activeElement)
        && document.activeElement?.classList.contains("diagram-strategy-trigger");
      head.replaceChildren(
        el("div", { className: "reader-head-top" }, el("h2", { textContent: diagram.title || name })),
        el(
          "div",
          { className: "reader-actions" },
          el(
            "button",
            {
              className: "btn-primary",
              disabled: st.running,
              title: "Xuất PNG",
              onclick: () => void exportFile("png"),
            },
            el("span", { textContent: "Xuất PNG" }),
          ),
          el(
            "button",
            {
              className: "btn-ghost",
              disabled: st.running,
              title: "Xuất draw.io",
              onclick: () => void exportFile("drawio"),
            },
            el("span", { textContent: "Xuất .drawio" }),
          ),
          el(
            "button",
            {
              className: "btn-ghost",
              disabled: st.running,
              title: "Xuất Excalidraw (sửa tiếp từng node & chữ)",
              onclick: () => void exportFile("excalidraw"),
            },
            el("span", { textContent: "Xuất .excalidraw" }),
          ),
          el(
            "button",
            {
              className: "btn-ghost",
              disabled: st.running,
              title: "Xuất SVG vector",
              onclick: () => void exportFile("svg"),
            },
            el("span", { textContent: "Xuất .svg" }),
          ),
          renderStrategyDropdown(st),
          renderUncertaintyDropdown(st),
          renderSourceSelect(st),
          el(
            "button",
            {
              className: "btn-ghost",
              disabled: st.running || !hasTranscriptText,
              title: picked
                ? `Gửi văn bản đến ${picked.name}${picked.model ? ` (${picked.model})` : ""} để tạo lại`
                : "Tạo lại sơ đồ bằng AI đã cấu hình",
              onclick: () => triggerGenerate(undefined, undefined, true),
            },
            icon("sync", 15),
            el("span", { textContent: st.running ? "Đang tạo lại…" : "Tạo lại" }),
          ),
          st.savedPath
            ? el(
                "button",
                {
                  className: "btn-ghost",
                  title: "Mở thư mục",
                  onclick: () => void revealItemInDir(st.savedPath!),
                },
                icon("folder", 15),
                el("span", { textContent: "Mở thư mục" }),
              )
            : null,
        ),
      );
      if (restoreStrategyFocus) head.querySelector<HTMLElement>(".diagram-strategy-trigger")?.focus();

      const svg = parseRustSvg(activeSvgMarkup(rendered), zoom, rendered.width, rendered.height);

      const stageControls = el(
        "div",
        { className: "diagram-stage-controls" },
        el("button", {
          className: "btn-ghost diagram-zoom-btn",
          title: "Thu nhỏ",
          ariaLabel: "Thu nhỏ sơ đồ",
          textContent: "−",
          onclick: () => {
            zoom = Math.max(0.35, Math.round((zoom - 0.15) * 100) / 100);
            saveDiagramViewSettings(zoom, darkTheme);
            draw();
          },
        }),
        el("span", { className: "diagram-zoom-val", textContent: `${Math.round(zoom * 100)}%` }),
        el("button", {
          className: "btn-ghost diagram-zoom-btn",
          title: "Phóng to",
          ariaLabel: "Phóng to sơ đồ",
          textContent: "+",
          onclick: () => {
            zoom = Math.min(2.5, Math.round((zoom + 0.15) * 100) / 100);
            saveDiagramViewSettings(zoom, darkTheme);
            draw();
          },
        }),
        el("span", { className: "diagram-stage-sep" }),
        el("button", {
          className: "btn-ghost diagram-zoom-btn",
          title: darkTheme ? "Chuyển sang nền sáng" : "Chuyển sang nền tối (Excalidraw Dark)",
          ariaLabel: darkTheme ? "Chuyển sang nền sáng" : "Chuyển sang nền tối",
          onclick: () => {
            darkTheme = !darkTheme;
            saveDiagramViewSettings(zoom, darkTheme);
            draw();
          },
        }, icon(darkTheme ? "sun" : "moon", 16)),
        el("span", { className: "diagram-stage-sep" }),
        el(
          "button",
          {
            className: "btn-ghost diagram-zoom-btn diagram-expand",
            title: "Xem toàn màn hình",
            ariaLabel: "Xem sơ đồ toàn màn hình",
            onclick: (ev) => openModal(diagram, rendered, ev.currentTarget as HTMLButtonElement),
          },
          icon("expand", 14),
        ),
      );

      const stageEl = st.running ? null : el("div", { className: `diagram-stage${darkTheme ? " dark" : ""}` }, svg);
      const stageWrap = st.running
        ? renderLoadingStage(st)
        : el(
            "div",
            { className: "diagram-stage-wrap" },
            stageControls,
            stageEl,
          );
      if (!st.running && stageEl) {
        attachNodeEditing(stageWrap, stageEl, svg, diagram);
      }

      const uncertaintiesSection = st.running
        ? null
        : renderUncertaintiesBlock(diagram, st.uncertaintyMode, svg, (u, idx) =>
            focusUncertaintyOnStage(stageEl, diagram, u, idx, st.uncertaintyMode, true),
          );

      const children = [
        renderNoticeBanner(st),
        diagram.summary
          ? el(
              "section",
              { className: "diagram-summary-panel", ariaLabel: "Tóm tắt sơ đồ" },
              el("h3", { className: "diagram-summary-heading", textContent: "Tóm tắt sơ đồ" }),
              el("p", { className: "diagram-summary", textContent: diagram.summary }),
            )
          : null,
        stageWrap,
        uncertaintiesSection,
      ].filter((node): node is HTMLElement => node !== null);
      scroll.replaceChildren(...children);
      return;
    }

    head.replaceChildren(el("div", { className: "reader-head-top" }, el("h2", { textContent: name })));

    const provider = activeAi();
    const missingKey = provider === null;
    const emptyChildren = [
      loadError ? el("p", { className: "status-inline bad", textContent: loadError }) : null,
      renderNoticeBanner(st),
      st.running ? renderLoadingStage(st) : null,
      provider && hasTranscriptText && !st.running
        ? el(
            "section",
            { className: "task-setup diagram-setup" },
            el("h3", { textContent: "Tạo sơ đồ" }),
            el("div", { className: "task-options" },
              el("label", { className: "field-label", htmlFor: "diagram-source", textContent: "Nguồn văn bản" }),
              renderSourceSelect(st),
              renderStrategyDropdown(st),
            ),
            el("div", { className: "actions wrap task-actions" }, el("button", {
              className: "btn-primary",
              textContent: st.error ? "Thử tạo lại" : "Tạo sơ đồ",
              onclick: () => triggerGenerate(undefined, undefined, Boolean(st.error)),
            })),
          )
        : null,
      missingKey && !st.error
        ? el(
            "div",
            { className: "diagram-banner bad", role: "alert" },
            el("span", {
              textContent: "Thêm API key để tạo sơ đồ.",
            }),
            el("button", {
              className: "link",
              textContent: "Mở Cấu hình",
              onclick: links.openSettings,
            }),
          )
        : null,
      !hasTranscriptText
        ? el("p", {
            className: "status-inline bad",
            textContent: "Văn bản đang trống nên chưa thể tạo sơ đồ.",
          })
        : null,
    ].filter((node): node is HTMLElement => node !== null);

    scroll.replaceChildren(...emptyChildren);
  };

  const unsubscribe = subscribe(id, draw);
  whenViewRemoved(pane, () => {
    stopLoadingTimer();
    unsubscribe();
  });

  draw();

  void (async () => {
    try {
      const [settings, saved] = await Promise.all([
        invoke<AiView>("ai_settings"),
        invoke<SavedDiagramPayload | null>("load_diagram", { id }).catch((e) => {
          loadError = String(e);
          return null;
        }),
      ]);
      ai = settings;
      const st = getState(id);
      if (st.diagram && st.transcriptHash) {
        const currentHash = await invoke<string>("diagram_source_hash", { id, source: st.source });
        if (currentHash !== st.transcriptHash) {
          st.diagram = null;
          st.initialDiagram = null;
          st.rendered = null;
          st.transcriptHash = currentHash;
          st.loadedDiagramSource = st.source;
          triggerGenerate(st.selectedStrategy, st.uncertaintyMode);
        }
      }
      if (!st.diagram && saved && !st.loadedDiagramSource) {
        try {
          const savedSource = saved.source ?? "raw";
          const currentHash = await invoke<string>("diagram_source_hash", { id, source: savedSource });
          if (saved.transcriptHash !== currentHash) {
            st.source = savedSource;
            st.transcriptHash = currentHash;
            st.loadedDiagramSource = savedSource;
            st.selectedStrategy = findStrategyOption(saved.strategy).id;
            st.uncertaintyMode = findUncertaintyModeOption(saved.uncertaintyMode).id;
            loadedLocal = true;
            draw();
            triggerGenerate(st.selectedStrategy, st.uncertaintyMode);
            return;
          }
          st.source = savedSource;
          st.transcriptHash = currentHash;
          const active = hydrateCacheFromSaved(st, saved);
          st.loadedDiagramSource = st.source;
          const rendered = await invoke<RenderedDiagram>("render_diagram", { diagram: active });
          st.rendered = rendered;
          st.diagram = active;
          st.initialDiagram = saved.initialDiagram ?? active;
          st.cache.set(cacheKey(st.selectedStrategy, st.uncertaintyMode, saved.source ?? "raw", currentHash), {
            diagram: active,
            rendered,
          });
        } catch (e) {
          loadError = `Sơ đồ đã lưu không hợp lệ: ${e instanceof Error ? e.message : String(e)}`;
        }
      }
      loadedLocal = true;
      draw();
    } catch (e) {
      loadError = String(e);
      loadedLocal = true;
      draw();
    }
  })();

  return pane;
}

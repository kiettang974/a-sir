import "@fontsource/be-vietnam-pro/vietnamese-400.css";
import "@fontsource/be-vietnam-pro/latin-400.css";
import "@fontsource/be-vietnam-pro/vietnamese-500.css";
import "@fontsource/be-vietnam-pro/latin-500.css";
import "@fontsource/be-vietnam-pro/vietnamese-600.css";
import "@fontsource/be-vietnam-pro/latin-600.css";
import "@fontsource/literata/vietnamese-400.css";
import "@fontsource/literata/latin-400.css";
import "./assets/fonts/fonts.css";
import "./style.css";

import { aiCleanPane, contextTabBody, getAiCleanButtonState } from "./context";
import { diagramPane, getDiagramButtonState } from "./diagram";
import { el } from "./dom";
import { icon } from "./icons";
import {
  type MenuAction,
  type LocalModelProgress,
  overflowMenu,
  progressBar,
  type RecordFlowNav,
  recordFlowTabs,
} from "./ipc";
import { isNoteGenerating, notePane, subscribeNoteRuns } from "./note";
import { onboardingPane } from "./onboarding";
import { settingsPane } from "./settings";
import { hasSeenTour, startOnboardingTour } from "./tour";
import { checkAndPromptAppUpdate } from "./updates";

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { ask, message, open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

type JobState =
  | { kind: "queued" }
  | { kind: "running"; percent: number; eta_s: number | null; phase: "loadingModel" | "preparingAudio" | "findingSilences" | "transcribing" }
  | { kind: "done"; txt: string; srt: string }
  | { kind: "failed"; message: string }
  | { kind: "cancelled" };
type Job = {
  id: number;
  source: string;
  title: string | null;
  titleCustomized?: boolean;
  mergeSources?: { name: string; durationS?: number | null; durationMs?: number }[];
  model?: string | null;
  group?: string | null;
  recordingType?: "meeting" | "interview" | "selfNote" | "lecture" | null;
  language?: "auto" | "vi" | "en" | null;
  speakerCount?: number | null;
  transcriptionStyle?: "standard" | "verbatim" | "cleanReadable" | "unclearAudio" | "interviewQa" | "customerSupportCall" | "technical" | "legal" | "medical" | "financial" | "bilingual";
  mergedSources?: { name: string; durationMs?: number; durationS?: number | null }[];
  state: JobState;
};
type Recording = {
  path: string;
  title: string;
  recordedAt: number | null;
  durationS: number | null;
  onDisk: boolean;
};
type MemoList =
  | { status: "ok"; recordings: Recording[] }
  | { status: "noPermission" }
  | { status: "failed"; message: string };
type Queue = { jobs: Job[]; groups: string[]; paused: boolean; busy: boolean };
type Snapshot = Queue & {
  modelsReady: boolean;
  outputDir: string;
  audioExtensions: string[];
  modelLabels: Record<string, string>;
};
type Line = { start: string; text: string };

/** Formats the core can read; it refuses anything else, so the picker and drop zone match. */
let audioExtensions: string[] = [];
let modelLabels: Record<string, string> = {};
const root = document.querySelector<HTMLDivElement>("#app")!;
const hasVoiceMemos = /Mac/i.test(navigator.platform || navigator.userAgent);

let jobs: Job[] = [];
let groups: string[] = [];
let paused = false;
/** Work is waiting or running and not paused, as the core reports it. */
let busy = false;
let modelsReady = false;
let selected: number | null = null;
let creatingGroup = false;
let newGroupName = "";
let searchingQueue = false;
let queueSearchQuery = "";
const collapsedGroups = new Set<string>();
const collapsedMergedSources = new Set<number>();
let mergeSelection: number[] = [];
let mergeInProgress = false;
let renamingJobId: number | null = null;
let renamingJobName = "";
let renamingJobTarget: "queue" | "header" = "queue";
let pendingJobTitleClick: { id: number; timer: number } | null = null;
const MAX_MERGE_SELECTION = 5;
let selectedGroup: string | null = null;
let openColorGroup: string | null = null;

type GroupColor = "none" | "blue" | "gray" | "green" | "orange" | "purple" | "red" | "yellow";
const GROUP_COLORS: { id: GroupColor; label: string }[] = [
  { id: "blue", label: "Xanh dương" },
  { id: "gray", label: "Xám" },
  { id: "green", label: "Xanh lá" },
  { id: "orange", label: "Cam" },
  { id: "purple", label: "Tím" },
  { id: "red", label: "Đỏ" },
  { id: "yellow", label: "Vàng" },
  { id: "none", label: "Không màu" },
];

function groupFolderIcon(color: GroupColor, size = 19): SVGSVGElement {
  const folder = icon("folder", size);
  folder.classList.add("group-folder-icon");
  if (color !== "none") folder.classList.add(color);
  return folder;
}
const GROUP_COLOR_KEY = "asr-group-colors";
function loadGroupColors(): Record<string, GroupColor> {
  try {
    const raw = localStorage.getItem(GROUP_COLOR_KEY);
    return raw ? (JSON.parse(raw) as Record<string, GroupColor>) : {};
  } catch {
    return {};
  }
}
const groupColors: Record<string, GroupColor> = loadGroupColors();
function setGroupColor(name: string, color: GroupColor) {
  if (color === "none") delete groupColors[name];
  else groupColors[name] = color;
  try {
    localStorage.setItem(GROUP_COLOR_KEY, JSON.stringify(groupColors));
  } catch {
    // Ignore storage quota issues.
  }
}
function groupColorOf(name: string): GroupColor {
  return groupColors[name] ?? "none";
}
type PointerDrag = {
  jobId: number;
  label: string;
  startX: number;
  startY: number;
  active: boolean;
  sourceEl: HTMLElement;
  ghost: HTMLElement | null;
  targetGroup: string | null | undefined;
};
let pointerDrag: PointerDrag | null = null;
let suppressClickOnce = false;
let pendingQueueRender = false;
let transcript: { id: number; text: string; lines: Line[] } | null = null;
let readerNote = "";
let view: "reader" | "memos" | "settings" | "note" | "aiClean" | "diagram" | "liveRecording" = "reader";
let liveRecording = false;
let liveRecordingType: "meeting" | "interview" | "selfNote" | "lecture" = "meeting";
const LIVE_LANGUAGE = "auto" as const;
const LIVE_SPEAKER_COUNT = 0;
let liveStarting = false;
let liveOperationText = "";
let livePreview = "";
let liveStartedAt = 0;
let liveClock: ReturnType<typeof setInterval> | undefined;
let readerTab: "transcript" | "context" = "transcript";
let pendingSettingsTab: "speech" | "ai" | "minutes" | "glossary" | "storage" | "update" | undefined;
let memos: MemoList | null = null;
let memoFilter = "";
const memoChosen = new Set<string>();
let download: { percent: number } | { error: string } | null = null;

const jobName = (job: Job) => job.title ?? baseName(job.source);
function markCleanTitleLocally(id: number) {
  const job = jobs.find((item) => item.id === id);
  if (!job || job.titleCustomized) return;
  const suffix = " (Đã làm sạch)";
  const title = jobName(job);
  if (!title.endsWith(suffix)) job.title = `${title}${suffix}`;
}

const baseName = (path: string) => path.split("/").pop() ?? path;

function duration(seconds: number): string {
  if (seconds < 60) return "dưới 1 phút";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} phút`;
  return `${Math.floor(minutes / 60)} giờ ${minutes % 60} phút`;
}

function statusText(state: JobState): string {
  switch (state.kind) {
    case "queued":
      return paused ? "Đang tạm dừng" : "Đang chờ";
    case "running": {
      if (paused) return `Đang tạm dừng ở ${state.percent}%`;
      const phase = { loadingModel: "Đang nạp model", preparingAudio: "Đang chuẩn bị audio", findingSilences: "Đang phân tích khoảng lặng", transcribing: "Đang chép lời" }[state.phase];
      const eta = state.eta_s === null ? "" : `, còn khoảng ${duration(state.eta_s)}`;
      return `${phase} · ${state.percent}%${eta}`;
    }
    case "done":
      return "Đã xong";
    case "failed":
      return state.message;
    case "cancelled":
      return "Đã huỷ";
  }
}

function jobStatusLine(job: Job): string {
  const base = statusText(job.state);
  const tag = job.model ? modelLabels[job.model] ?? job.model : "";
  return tag ? `${base} · ${tag}` : base;
}

async function rerunJob(id: number) {
  try {
    const newId = await invoke<number>("rerun", { id });
    select(newId);
  } catch (e) {
    await message(String(e), { title: "Chưa chạy lại được", kind: "warning" });
  }
}

async function openJobLocation(job: Job) {
  try {
    await revealItemInDir(job.source);
  } catch (error) {
    await message(String(error), { title: "Không mở được vị trí", kind: "warning" });
  }
}

async function runJobAction(job: Job) {
  if (liveRecording || liveStarting) {
    await message("Hãy dừng ghi âm trực tiếp trước khi bắt đầu chép lời.", { title: "Đang ghi âm", kind: "info" });
    return;
  }
  try {
    if (job.state.kind === "queued") {
      await invoke("start_job", { id: job.id });
    } else if (job.state.kind === "running") {
      await invoke("cancel", { id: job.id });
    } else if (job.state.kind === "done") {
      const newId = await invoke<number>("rerun", { id: job.id });
      await invoke("start_job", { id: newId });
      select(newId);
    } else if (job.state.kind === "failed" || job.state.kind === "cancelled") {
      await invoke("retry", { id: job.id });
      await invoke("start_job", { id: job.id });
    }
  } catch (e) {
    await message(String(e), { title: "Chưa chạy được bản ghi", kind: "warning" });
  }
}

function toggleMergeSelection(id: number, selectedForMerge: boolean) {
  if (selectedForMerge) {
    if (mergeSelection.length >= MAX_MERGE_SELECTION) {
      void message("Bạn chỉ có thể chọn tối đa 5 file để ghép.", { title: "Đã đủ 5 file", kind: "info" });
      refreshQueueOnly();
      return;
    }
    mergeSelection = [...mergeSelection, id];
  } else {
    mergeSelection = mergeSelection.filter((selectedId) => selectedId !== id);
  }
  refreshQueueOnly();
}

async function mergeSelectedRecords() {
  if (mergeInProgress || mergeSelection.length < 2 || mergeSelection.length > MAX_MERGE_SELECTION) return;
  const ids = [...mergeSelection];
  mergeInProgress = true;
  refreshQueueOnly();
  try {
    const id = await invoke<number>("merge_jobs", { ids });
    mergeSelection = mergeSelection.filter((selectedId) => !ids.includes(selectedId));
    await select(id);
  } catch (e) {
    await message(String(e), { title: "Chưa ghép được file", kind: "warning" });
  } finally {
    mergeInProgress = false;
    refreshQueueOnly();
  }
}

async function saveJobName(id: number, focusAfter = false) {
  const target = renamingJobTarget;
  const title = renamingJobName.trim();
  renamingJobId = null;
  renamingJobName = "";
  if (!title) {
    if (target === "header") render();
    else refreshQueueOnly();
    return;
  }
  try {
    await invoke("rename_job", { id, title });
    if (view === "reader" && selected === id) render();
    else refreshQueueOnly();
    if (focusAfter) {
      const focusId = target === "header" ? `job-header-title-${id}` : `job-open-${id}`;
      document.getElementById(focusId)?.focus({ preventScroll: true });
    }
  } catch (e) {
    renamingJobId = id;
    renamingJobName = title;
    renamingJobTarget = target;
    if (target === "header") render();
    else refreshQueueOnly();
    const inputId = target === "header" ? `job-header-rename-input-${id}` : `job-rename-input-${id}`;
    document.getElementById(inputId)?.focus({ preventScroll: true });
    await message(String(e), { title: "Chưa đổi được tên", kind: "warning" });
  }
}

function saveRenameWhenClickingOutside(event: MouseEvent) {
  const id = renamingJobId;
  if (id === null) return;
  const form = root.querySelector<HTMLElement>(".job-rename-form");
  if (form && event.target instanceof Node && form.contains(event.target)) return;
  window.setTimeout(() => {
    if (renamingJobId === id) void saveJobName(id);
  }, 0);
}

function beginJobRename(job: Job, target: "queue" | "header" = "queue") {
  if (pendingJobTitleClick) window.clearTimeout(pendingJobTitleClick.timer);
  pendingJobTitleClick = null;
  renamingJobId = job.id;
  renamingJobName = jobName(job);
  renamingJobTarget = target;
  if (target === "header") render();
  else refreshQueueOnly();
  const inputId = target === "header" ? `job-header-rename-input-${job.id}` : `job-rename-input-${job.id}`;
  const input = document.getElementById(inputId) as HTMLInputElement | null;
  input?.focus({ preventScroll: true });
  input?.select();
}

function jobRenameForm(job: Job, target: "queue" | "header"): HTMLFormElement {
  const inputId = target === "header" ? `job-header-rename-input-${job.id}` : `job-rename-input-${job.id}`;
  const focusId = target === "header" ? `job-header-title-${job.id}` : `job-open-${job.id}`;
  return el(
    "form",
    {
      className: "job-rename-form",
      onsubmit: (event: SubmitEvent) => {
        event.preventDefault();
        void saveJobName(job.id, true);
      },
    },
    el("input", {
      id: inputId,
      className: "field job-rename-input",
      value: renamingJobName,
      ariaLabel: "Tên bản ghi",
      oninput: (event: Event) => { renamingJobName = (event.target as HTMLInputElement).value; },
      onkeydown: (event: KeyboardEvent) => {
        if (event.key === "Enter") {
          event.preventDefault();
          void saveJobName(job.id, true);
        } else if (event.key === "Escape") {
          event.preventDefault();
          renamingJobId = null;
          renamingJobName = "";
          if (target === "header") render();
          else refreshQueueOnly();
          document.getElementById(focusId)?.focus({ preventScroll: true });
        }
      },
    }),
  ) as HTMLFormElement;
}

function activateJobTitle(job: Job, event: MouseEvent) {
  if (suppressClickOnce) return;
  if (event.detail === 0) {
    select(job.id);
    return;
  }
  if (pendingJobTitleClick?.id === job.id) {
    window.clearTimeout(pendingJobTitleClick.timer);
    pendingJobTitleClick = null;
    beginJobRename(job);
    return;
  }
  if (pendingJobTitleClick) window.clearTimeout(pendingJobTitleClick.timer);
  pendingJobTitleClick = {
    id: job.id,
    timer: window.setTimeout(() => { pendingJobTitleClick = null; }, 500),
  };
  select(job.id);
}

function jobRow(job: Job): HTMLElement {
  const { state } = job;
  const mergedSources = (job.mergedSources ?? job.mergeSources ?? []).map((source) => ({
    name: source.name,
    durationMs: source.durationMs || (source.durationS ?? 0) * 1000,
  }));
  const hasMergedSources = mergedSources.length > 0;
  const sourcesExpanded = hasMergedSources && !collapsedMergedSources.has(job.id);
  const sourcesToggleId = `job-sources-${job.id}`;
  const open = el(
    "button",
    {
      id: `job-open-${job.id}`,
      className: "job-open",
      ariaCurrent: job.id === selected ? "true" : null,
      title: "Nhấp đúp để đổi tên",
      onclick: (event: MouseEvent) => activateJobTitle(job, event),
    },
    el("span", { className: "job-name", textContent: jobName(job) }),
  );
  const menuItems: MenuAction[] = [];
  menuItems.push({
    label: "Đổi tên",
    onClick: () => beginJobRename(job),
  });
  menuItems.push({ label: "Mở vị trí", onClick: () => openJobLocation(job) });
  if (state.kind === "running") {
    menuItems.push({ label: "Dừng chép lời", danger: true, onClick: () => invoke("cancel", { id: job.id }) });
  } else if (state.kind === "queued") {
    menuItems.push({ label: "Chép lời", disabled: liveRecording || liveStarting, onClick: () => runJobAction(job) });
    menuItems.push({ label: "Xoá", danger: true, onClick: () => forget(job.id) });
  } else if (state.kind === "failed" || state.kind === "cancelled") {
    menuItems.push({ label: "Thử lại", onClick: () => invoke("retry", { id: job.id }) });
    menuItems.push({ label: "Chép lời lại ngay", disabled: liveRecording || liveStarting, onClick: () => runJobAction(job) });
    menuItems.push({ label: "Xoá", danger: true, onClick: () => forget(job.id) });
  } else {
    menuItems.push({ label: "Chép lời lại", disabled: liveRecording || liveStarting, onClick: () => runJobAction(job) });
    menuItems.push({ label: "Xoá", danger: true, onClick: () => forget(job.id) });
  }

  const summaryId = `job-actions-${job.id}`;
  const menu = overflowMenu(`Thao tác cho ${jobName(job)}`, menuItems);
  menu.classList.add("job-menu-wrap");
  const summary = menu.querySelector("summary")!;
  summary.id = summaryId;
  const renameForm = renamingJobId === job.id && renamingJobTarget === "queue"
    ? jobRenameForm(job, "queue")
    : null;

  const mergedToggle = hasMergedSources
    ? el("button", {
        id: sourcesToggleId,
        type: "button",
        className: "job-merged-toggle",
        title: sourcesExpanded ? "Thu gọn file nguồn" : "Hiện file nguồn",
        ariaLabel: `${sourcesExpanded ? "Ẩn" : "Hiện"} ${mergedSources.length} file nguồn của ${jobName(job)}`,
        ariaExpanded: String(sourcesExpanded),
        onclick: (event: Event) => {
          event.stopPropagation();
          if (sourcesExpanded) collapsedMergedSources.add(job.id);
          else collapsedMergedSources.delete(job.id);
          refreshQueueOnly();
          document.getElementById(sourcesToggleId)?.focus({ preventScroll: true });
        },
      },
        icon("merge", 13),
        el("span", { textContent: `Đã ghép · ${mergedSources.length} tệp` }),
        icon(sourcesExpanded ? "chevronDown" : "chevronRight", 12),
      )
    : null;

  const mergedSourceList = sourcesExpanded
    ? el(
        "div",
        { className: "job-merged-source-list", ariaLabel: `File nguồn đã ghép theo thứ tự của ${jobName(job)}` },
        el("p", { className: "job-source-heading", textContent: "Ghép theo thứ tự từ:" }),
        el(
          "ol",
          { className: "job-source-items" },
          ...mergedSources.map((source, index) =>
            el(
              "li",
              { className: "job-source-item" },
              el("span", { className: "job-source-index", textContent: `${index + 1}.` }),
              el("span", { className: "job-source-name", title: source.name, textContent: source.name }),
              el("time", { className: "job-source-duration", textContent: formatSourceDuration(source.durationMs) }),
            ),
          ),
        ),
      )
    : null;

  const row = el(
    "li",
    {
      className: `job${job.id === selected ? " selected" : ""}${state.kind === "failed" ? " failed" : ""}${hasMergedSources ? " merged" : ""}`,
      onclick: (event: MouseEvent) => {
        const target = event.target;
        if (target instanceof Element && target.closest(".job-open, .job-merge-select, .job-menu-wrap, .job-merged-toggle, .job-rename-form")) return;
        if (suppressClickOnce) return;
        select(job.id);
      },
      onpointerdown: (e: PointerEvent) => {
        if (e.button !== 0 || groups.length === 0) return;
        if ((e.target as Element | null)?.closest(".job-menu-wrap, .job-actions, .job-merge-select, .job-merged-toggle, .job-rename-form")) return;
        pointerDrag = {
          jobId: job.id,
          label: jobName(job),
          startX: e.clientX,
          startY: e.clientY,
          active: false,
          sourceEl: row,
          ghost: null,
          targetGroup: undefined,
        };
      },
    },
    el(
      "div",
      { className: "job-top-row" },
      el("label", { className: "job-merge-select", onclick: (e: Event) => e.stopPropagation() },
        el("input", {
          type: "checkbox",
          checked: mergeSelection.includes(job.id),
          disabled: mergeInProgress || state.kind === "running",
          ariaLabel: `Chọn ${jobName(job)} để ghép`,
          onchange: (e: Event) => toggleMergeSelection(job.id, (e.target as HTMLInputElement).checked),
        }),
      ),
      renameForm ?? open,
      el(
        "div",
        { className: "job-actions" },
        menu,
      ),
    ),
    el(
      "div",
      { className: "job-info-row" },
      mergedToggle,
      el("span", { className: `job-status status-${state.kind}`, textContent: jobStatusLine(job) }),
      state.kind === "running" ? progressBar(state.percent) : null,
    ),
    mergedSourceList,
  );
  return row;
}

function formatSourceDuration(durationMs: number): string {
  const totalSeconds = Math.floor(durationMs / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

async function forget(id: number) {
  try {
    await invoke("remove", { id });
    mergeSelection = mergeSelection.filter((selectedId) => selectedId !== id);
    refreshQueueOnly();
  } catch (e) {
    await message(String(e), { title: "Chưa xoá được bản ghi", kind: "warning" });
  }
}

async function forgetSelected() {
  const ids = mergeSelection.filter((id) => jobs.some((job) => job.id === id && job.state.kind !== "running"));
  if (ids.length === 0) return;
  const yes = await ask(
    `Xoá ${ids.length} bản ghi đã chọn khỏi danh sách? File đã lưu trên máy vẫn được giữ nguyên.`,
    { title: "Xoá bản ghi đã chọn?", kind: "warning", okLabel: "Xoá", cancelLabel: "Giữ lại" },
  );
  if (!yes) return;
  const failed: number[] = [];
  for (const id of ids) {
    try {
      await invoke("remove", { id });
    } catch {
      failed.push(id);
    }
  }
  mergeSelection = mergeSelection.filter((id) => !ids.includes(id) || failed.includes(id));
  refreshQueueOnly();
  if (failed.length) {
    await message(`Chưa xoá được ${failed.length} bản ghi.`, { title: "Chưa xoá hết", kind: "warning" });
  }
}

async function select(id: number) {
  resetReaderAudioIfChanged(id);
  view = "reader";
  readerTab = "transcript";
  selected = id;
  readerNote = "";
  transcript = null;
  render();
  const job = jobs.find((j) => j.id === id);
  if (job?.state.kind !== "done") return;
  try {
    const read = await invoke<{ text: string; lines: Line[] }>("read_transcript", { id });
    if (selected !== id) return;
    transcript = { id, ...read };
  } catch (e) {
    if (selected !== id) return;
    readerNote = String(e);
  }
  if (view === "reader" && readerTab === "transcript") render();
}

async function addFiles(group?: string) {
  const picked = await open({
    multiple: true,
    filters: [
      { name: "Âm thanh, video & văn bản", extensions: [...audioExtensions, "txt", "md"] },
      { name: "Văn bản (.txt, .md)", extensions: ["txt", "md"] },
    ],
  });
  if (picked) await enqueue(picked, group);
}

async function addTextFiles(group?: string) {
  const picked = await open({
    multiple: true,
    filters: [{ name: "Văn bản (.txt, .md)", extensions: ["txt", "md"] }],
  });
  if (picked) await enqueue(picked, group);
}

/** The core refuses files already waiting or in a format it can't read, and says why. */
async function reportSkipped(skipped: string[]) {
  if (skipped.length) {
    await message(skipped.join("\n"), { title: "Vài file chưa thêm được", kind: "warning" });
  }
}

async function enqueue(paths: string[], group?: string) {
  await reportSkipped(await invoke<string[]>("enqueue", { paths, group: group ?? null }));
}

function refreshQueueOnly() {
  const q = root.querySelector(".queue");
  if (!q) return;
  const active = document.activeElement;
  const focusedId = active instanceof HTMLElement && q.contains(active) ? active.id : "";
  const openMenuId = q.querySelector<HTMLDetailsElement>(".job-menu-wrap[open] summary")?.id ?? "";
  const listTop = q.querySelector(".jobs")?.scrollTop ?? 0;
  const next = queuePane();
  q.replaceWith(next);
  const list = next.querySelector(".jobs");
  if (list) list.scrollTop = listTop;
  if (openMenuId) {
    const summary = next.querySelector<HTMLElement>(`#${CSS.escape(openMenuId)}`);
    const details = summary?.closest("details");
    if (details) details.open = true;
  }
  if (focusedId) document.getElementById(focusedId)?.focus({ preventScroll: true });
}

function refreshQueueListOnly() {
  const list = root.querySelector(".queue .jobs");
  if (list) list.replaceWith(queueList());
}

function matchesQueueSearch(text: string): boolean {
  const q = queueSearchQuery.trim().normalize("NFC").toLowerCase();
  if (!q) return true;
  return text.normalize("NFC").toLowerCase().includes(q);
}

async function submitNewGroup() {
  const trimmed = newGroupName.trim();
  if (!trimmed) return;
  try {
    const createdName = await invoke<string>("create_group", { name: trimmed });
    const selectedIds = [...mergeSelection];
    const failedIds: number[] = [];
    let moveError = "";
    for (const id of selectedIds) {
      try {
        await invoke("set_job_group", { id, group: createdName });
      } catch (error) {
        failedIds.push(id);
        moveError ||= String(error);
      }
    }
    mergeSelection = failedIds;
    selectedGroup = null;
    collapsedGroups.delete(createdName);
    creatingGroup = false;
    newGroupName = "";
    refreshQueueOnly();
    document.getElementById("queue-create-group-toggle")?.focus();
    if (failedIds.length > 0) {
      const failedNames = jobs.filter((job) => failedIds.includes(job.id)).map(jobName).join(", ");
      await message(
        `Đã tạo nhóm “${createdName}”, nhưng chưa chuyển được ${failedIds.length} bản ghi: ${failedNames}. ${moveError}`,
        { title: "Chưa chuyển hết bản ghi vào nhóm", kind: "warning" },
      );
    }
  } catch (e) {
    await message(String(e), { title: "Chưa tạo được nhóm", kind: "warning" });
  }
}

async function moveJobToGroup(id: number, group: string | null) {
  try {
    await invoke("set_job_group", { id, group });
    return true;
  } catch (e) {
    await message(String(e), { title: "Chưa chuyển nhóm được", kind: "warning" });
    return false;
  }
}

async function removeGroup(name: string) {
  const yes = await ask(
    `Xoá nhóm "${name}"? Các bản ghi bên trong sẽ chuyển về mục Chưa phân nhóm; file đã lưu trên máy vẫn được giữ nguyên.`,
    { title: "Xoá nhóm?", kind: "warning", okLabel: "Xoá nhóm", cancelLabel: "Giữ lại" },
  );
  if (!yes) return;
  try {
    await invoke("delete_group", { name });
    collapsedGroups.delete(name);
    if (selectedGroup === name) selectedGroup = null;
    if (openColorGroup === name) openColorGroup = null;
    setGroupColor(name, "none");
  } catch (e) {
    await message(String(e), { title: "Chưa xoá được nhóm", kind: "warning" });
  }
}

async function clearQueue() {
  const removable = jobs.filter((j) => j.state.kind !== "running");
  if (removable.length === 0) return;
  const yes = await ask(
    `Xoá ${removable.length} bản ghi khỏi danh sách? File văn bản đã lưu trên máy vẫn được giữ nguyên.`,
    { title: "Dọn danh sách bản ghi?", kind: "warning", okLabel: "Xoá", cancelLabel: "Giữ lại" },
  );
  if (!yes) return;
  try {
    await invoke("clear_queue");
    const removedIds = new Set(removable.map((job) => job.id));
    mergeSelection = mergeSelection.filter((id) => !removedIds.has(id));
    refreshQueueOnly();
  } catch (e) {
    await message(String(e), { title: "Chưa dọn được danh sách", kind: "warning" });
  }
}

function clearDragHighlight() {
  root.querySelectorAll(".group-block.drag-over").forEach((n) => n.classList.remove("drag-over"));
}

function setDragHighlight(target: HTMLElement | null) {
  root.querySelectorAll(".group-block.drag-over").forEach((n) => {
    if (n !== target) n.classList.remove("drag-over");
  });
  if (target) target.classList.add("drag-over");
}

function queueList(): HTMLElement {
  const hasQuery = searchingQueue && queueSearchQuery.trim().length > 0;
  const filteredJobs = hasQuery ? jobs.filter((j) => matchesQueueSearch(jobName(j))) : jobs;

  if (groups.length === 0) {
    selectedGroup = null;
    if (filteredJobs.length > 0) return el("ul", { className: "jobs" }, ...filteredJobs.map(jobRow));
    return el("div", { className: "jobs" }, el("p", {
      className: "queue-empty",
      role: "status",
      textContent: hasQuery ? "Không tìm thấy bản ghi hoặc nhóm phù hợp." : "Chưa có bản ghi. Bấm nút thêm file để bắt đầu.",
    }));
  }
  if (selectedGroup && !groups.includes(selectedGroup)) {
    selectedGroup = null;
  }

  const container = el("div", { className: "jobs grouped-jobs" });
  const baseGroups = selectedGroup ? [selectedGroup] : groups;
  const visibleGroups = hasQuery
    ? baseGroups.filter(
        (name) =>
          matchesQueueSearch(name) ||
          filteredJobs.some((j) => j.group === name),
      )
    : baseGroups;

  for (const name of visibleGroups) {
    const groupJobs = (hasQuery && !matchesQueueSearch(name) ? filteredJobs : jobs).filter(
      (j) => j.group === name,
    );
    const isActive = selectedGroup === name;
    const collapsed = !hasQuery && collapsedGroups.has(name);
    const color = groupColorOf(name);
    const folderIcon = groupFolderIcon(color);
    const groupKey = encodeURIComponent(name);
    const colorToggleId = `group-color-${groupKey}`;
    const colorPicker =
      openColorGroup === name
        ? el(
            "div",
            {
              className: "group-color-picker",
              role: "group",
              ariaLabel: `Màu nhãn nhóm ${name}`,
              onclick: (e: MouseEvent) => e.stopPropagation(),
            },
            ...GROUP_COLORS.map((c) =>
              el(
                "button",
                {
                  className: `group-color-opt${color === c.id ? " active" : ""}`,
                  title: c.label,
                  ariaLabel: `Đổi màu nhóm ${name} thành ${c.label}`,
                  ariaPressed: String(color === c.id),
                  onclick: (e: MouseEvent) => {
                    e.stopPropagation();
                    setGroupColor(name, c.id);
                    openColorGroup = null;
                    refreshQueueOnly();
                    document.getElementById(colorToggleId)?.focus();
                  },
                },
                groupFolderIcon(c.id, 18),
              ),
            ),
          )
        : null;

    const block = el(
      "div",
      { className: "group-block" },
      el(
        "div",
        { className: `group-head${isActive ? " group-active" : ""}` },
        el(
          "button",
          {
            id: `group-collapse-${groupKey}`,
            className: "group-chevron",
            title: collapsed ? "Mở rộng nhóm" : "Thu gọn nhóm",
            ariaLabel: collapsed ? `Mở rộng nhóm ${name}` : `Thu gọn nhóm ${name}`,
            ariaExpanded: String(!collapsed),
            onclick: (e: MouseEvent) => {
              e.stopPropagation();
              if (collapsed) collapsedGroups.delete(name);
              else collapsedGroups.add(name);
              refreshQueueOnly();
            },
          },
          icon(collapsed ? "chevronRight" : "chevronDown", 13),
        ),
        el(
          "button",
          {
            id: colorToggleId,
            className: "group-color-btn",
            title: "Chọn màu nhóm",
            ariaLabel: `Chọn màu nhãn cho nhóm ${name}`,
            ariaExpanded: String(openColorGroup === name),
            onclick: (e: MouseEvent) => {
              e.stopPropagation();
              openColorGroup = openColorGroup === name ? null : name;
              refreshQueueOnly();
            },
          },
          folderIcon,
        ),
        el(
          "button",
          {
            id: `group-filter-${groupKey}`,
            className: "group-toggle",
            ariaPressed: String(isActive),
            title: isActive ? "Bấm để xem lại tất cả nhóm" : `Lọc xem riêng nhóm "${name}"`,
            onclick: () => {
              if (!isActive) collapsedGroups.delete(name);
              selectedGroup = isActive ? null : name;
              openColorGroup = null;
              refreshQueueOnly();
            },
          },
          el("span", { className: "group-name", textContent: name }),
          el("span", { className: "group-count", textContent: String(groupJobs.length) }),
        ),
        el(
          "div",
          { className: "group-actions" },
          el(
            "button",
            {
              className: "icon-btn-sm",
              title: "Thêm file",
              ariaLabel: `Thêm file vào nhóm ${name}`,
              onclick: () => addFiles(name),
            },
            icon("plus", 13),
          ),
          el(
            "button",
            {
              className: "icon-btn-sm",
              title: "Mở thư mục",
              ariaLabel: `Mở thư mục ${name}`,
              onclick: () => invoke("open_group_dir", { name }),
            },
            icon("folder", 13),
          ),
          el(
            "button",
            {
              className: "icon-btn-sm danger",
              title: `Xoá nhóm "${name}"`,
              ariaLabel: `Xoá nhóm ${name}`,
              onclick: () => removeGroup(name),
            },
            icon("trash", 13),
          ),
        ),
      ),
      colorPicker,
      collapsed
        ? null
        : groupJobs.length > 0
          ? el("ul", { className: "group-jobs" }, ...groupJobs.map(jobRow))
          : el("p", { className: "group-empty", textContent: "Kéo bản ghi hoặc thả file vào đây" }),
    );
    block.dataset.dropGroup = name;
    container.append(block);
  }

  const ungrouped = filteredJobs.filter((j) => !j.group || !groups.includes(j.group));
  if (!selectedGroup && (ungrouped.length > 0 || (!hasQuery && jobs.length > 0))) {
    const ungroupedBlock = el(
      "div",
      { className: "group-block ungrouped" },
      el(
        "div",
        { className: "group-head ungrouped-head" },
        el("span", { className: "group-name", textContent: "Chưa phân nhóm" }),
        el("span", { className: "group-count", textContent: String(ungrouped.length) }),
      ),
      ungrouped.length > 0
        ? el("ul", { className: "group-jobs" }, ...ungrouped.map(jobRow))
        : null,
    );
    ungroupedBlock.dataset.dropGroup = "";
    container.append(ungroupedBlock);
  }

  if (container.childElementCount === 0) {
    container.append(el("p", {
      className: "queue-empty",
      role: "status",
      textContent: "Không tìm thấy bản ghi hoặc nhóm phù hợp.",
    }));
  }
  return container;
}

function queuePane(): HTMLElement {
  const hasRemovable = jobs.some((j) => j.state.kind !== "running");
  let groupInput: HTMLInputElement | null = null;
  if (creatingGroup) {
    groupInput = el("input", {
      className: "field group-input",
      id: "new-group-name",
      value: newGroupName,
      oninput: (e: Event) => {
        newGroupName = (e.target as HTMLInputElement).value;
      },
      onkeydown: (e: KeyboardEvent) => {
        if (e.isComposing) return;
        if (e.key === "Enter") {
          e.preventDefault();
          submitNewGroup();
        } else if (e.key === "Escape") {
          creatingGroup = false;
          newGroupName = "";
          refreshQueueOnly();
          document.getElementById("queue-create-group-toggle")?.focus();
        }
      },
    });
  }

  let searchInput: HTMLInputElement | null = null;
  if (searchingQueue) {
    searchInput = el("input", {
      className: "search-box-input",
      type: "text",
      id: "queue-search",
      value: queueSearchQuery,
      oninput: (e: Event) => {
        queueSearchQuery = (e.target as HTMLInputElement).value;
        refreshQueueListOnly();
      },
      onkeydown: (e: KeyboardEvent) => {
        if (e.isComposing) return;
        if (e.key === "Escape") {
          searchingQueue = false;
          queueSearchQuery = "";
          render();
          document.getElementById("nav-search-toggle")?.focus();
        }
      },
    }) as HTMLInputElement;
  }

  const canPauseQueue = busy || (paused && jobs.some((job) => job.state.kind === "queued" || job.state.kind === "running"));
  const toggleGroupCreation = () => {
    creatingGroup = !creatingGroup;
    if (!creatingGroup) newGroupName = "";
    refreshQueueOnly();
    if (creatingGroup) document.getElementById("new-group-name")?.focus();
  };
  const queueHeaderActions = el(
    "div",
    { className: "queue-header-actions" },
    el(
      "button",
      {
        id: "queue-create-group-toggle",
        className: "btn-ghost queue-create-group",
        title: creatingGroup ? "Đóng tạo nhóm" : "Tạo nhóm",
        ariaLabel: creatingGroup ? "Đóng tạo nhóm" : "Tạo nhóm",
        onclick: toggleGroupCreation,
      },
      icon(creatingGroup ? "close" : "folderPlus", 16),
    ),
    mergeSelection.length
      ? el("button", {
          className: "btn-ghost danger-btn queue-header-action",
          title: "Xoá đã chọn",
          ariaLabel: `Xoá ${mergeSelection.length} bản ghi đã chọn`,
          disabled: mergeSelection.every((id) => jobs.find((job) => job.id === id)?.state.kind === "running"),
          onclick: () => void forgetSelected(),
        }, icon("trash", 16))
      : hasRemovable
        ? el("button", {
            className: "btn-ghost danger-btn queue-header-action",
            title: "Dọn danh sách",
            ariaLabel: "Dọn danh sách bản ghi",
            onclick: () => void clearQueue(),
          }, icon("trash", 16))
        : null,
    mergeSelection.length
      ? el("button", {
          className: "btn-primary queue-header-action",
          title: "Ghép file đã chọn",
          ariaLabel: `Ghép ${mergeSelection.length} file đã chọn`,
          disabled: mergeInProgress || mergeSelection.length < 2 || mergeSelection.length > MAX_MERGE_SELECTION,
          onclick: () => void mergeSelectedRecords(),
        }, icon("merge", 16))
      : null,
    canPauseQueue
      ? el("button", {
          className: "btn-ghost queue-header-action",
          title: paused ? "Tiếp tục hàng chờ" : "Tạm dừng hàng chờ",
          ariaLabel: paused ? "Tiếp tục chép lời trong hàng chờ" : "Tạm dừng chép lời trong hàng chờ",
          disabled: (liveRecording || liveStarting) && paused,
          onclick: () => { void invoke("set_paused", { paused: !paused }); },
        }, icon(paused ? "play" : "pause", 16))
      : null,
  );

  return el(
    "aside",
    { className: "queue", ariaLabel: "Danh sách bản ghi" },
    el(
      "header",
      { className: "queue-head" },
      el(
        "div",
        { className: "queue-title" },
        el("h1", { textContent: "Bản ghi" }),
        queueHeaderActions,
      ),
    ),
    mergeInProgress
      ? el("p", { className: "queue-operation-status", role: "status", textContent: `Đang ghép ${mergeSelection.length || 2} file…` })
      : null,
    searchingQueue && searchInput
      ? el(
          "div",
          { className: "search-box queue-search" },
          el(
            "div",
            { className: "search-box-field" },
            el("label", { htmlFor: "queue-search", className: "field-label", textContent: "Tìm bản ghi hoặc nhóm" }),
            searchInput,
          ),
          el(
            "button",
            {
              className: "search-box-clear",
              title: "Đóng tìm kiếm",
              ariaLabel: "Đóng tìm kiếm",
              onclick: () => {
                searchingQueue = false;
                queueSearchQuery = "";
                render();
                document.getElementById("nav-search-toggle")?.focus();
              },
            },
            icon("close", 13),
          ),
        )
      : null,
    creatingGroup && groupInput
      ? el(
          "div",
          { className: "group-create" },
          el("label", { htmlFor: "new-group-name", className: "field-label", textContent: "Tên nhóm" }),
          groupInput,
          el("button", { className: "link", textContent: "Tạo", onclick: submitNewGroup }),
          el("button", {
            className: "link",
            textContent: "Huỷ",
            onclick: () => {
              creatingGroup = false;
              newGroupName = "";
              refreshQueueOnly();
              document.getElementById("queue-create-group-toggle")?.focus();
            },
          }),
        )
      : null,
    selectedGroup && groups.includes(selectedGroup)
      ? el(
          "div",
          { className: "group-filter-bar" },
          el(
            "span",
            { className: "group-filter-label" },
            groupFolderIcon(groupColorOf(selectedGroup), 19),
            el("span", { textContent: selectedGroup }),
          ),
          el("button", {
            className: "link",
            textContent: "Xem tất cả",
            onclick: () => {
              selectedGroup = null;
              refreshQueueOnly();
            },
          }),
        )
      : null,
    queueList(),
  );
}

async function openMemos() {
  view = "memos";
  selected = null;
  memos = null;
  render();
  try {
    memos = await invoke<MemoList>("list_voice_memos");
  } catch (e) {
    memos = { status: "failed", message: String(e) };
  }
  if (view !== "memos") return;
  render();
}

function clock(seconds: number): string {
  const s = Math.round(seconds);
  const mm = String(Math.floor(s / 60) % 60).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${mm}:${ss}` : `${Math.floor(s / 60)}:${ss}`;
}

const inQueue = (path: string) =>
  jobs.some((j) => j.source === path && j.state.kind !== "failed" && j.state.kind !== "cancelled");

function matchesFilter(r: Recording): boolean {
  const query = memoFilter.trim().normalize("NFC").toLowerCase();
  return !query || r.title.normalize("NFC").toLowerCase().includes(query);
}

function memoRow(r: Recording): HTMLElement {
  const blocked = !r.onDisk || inQueue(r.path);
  const box = el("input", {
    type: "checkbox",
    checked: memoChosen.has(r.path) && !blocked,
    disabled: blocked,
    onchange: () => {
      if (box.checked) memoChosen.add(r.path);
      else memoChosen.delete(r.path);
      refreshMemoControls();
    },
  });
  const when = r.recordedAt === null ? "" : new Date(r.recordedAt * 1000).toLocaleDateString("vi-VN");
  const hint = !r.onDisk ? "Chưa tải về từ iCloud" : inQueue(r.path) ? "Đã có trong danh sách" : "";
  return el(
    "li",
    {},
    el(
      "label",
      { className: `memo${blocked ? " blocked" : ""}` },
      box,
      el("span", { className: "memo-title", textContent: r.title }),
      el("span", { className: "memo-meta", textContent: hint || when }),
      el("span", { className: "memo-length", textContent: r.durationS === null ? "" : clock(r.durationS) }),
    ),
  );
}

function memoPick(recordings: Recording[]): Recording[] {
  return recordings.filter((r) => memoChosen.has(r.path) && r.onDisk && !inQueue(r.path));
}

/** Updates the rows and buttons only. The filter box stays, so Vietnamese typing isn't interrupted. */
function refreshMemoControls() {
  if (memos?.status !== "ok") return;
  const list = root.querySelector(".memos");
  const start = root.querySelector<HTMLButtonElement>(".memo-start");
  const all = root.querySelector<HTMLButtonElement>(".memo-all");
  if (!list || !start || !all) return;
  const visible = memos.recordings.filter(matchesFilter);
  const top = list.scrollTop;
  list.replaceChildren(...visible.map(memoRow));
  list.scrollTop = top;
  const picked = memoPick(memos.recordings).length;
  start.textContent = picked ? `Chép lời ${picked} bản ghi` : "Chép lời";
  start.disabled = picked === 0;
  const selectable = visible.filter((r) => r.onDisk && !inQueue(r.path));
  all.textContent =
    selectable.length && selectable.every((r) => memoChosen.has(r.path)) ? "Bỏ chọn" : "Chọn tất cả";
}

function memosPane(): HTMLElement {
  if (memos === null) {
    return el("section", { className: "invite" }, el("div", {}, el("p", { textContent: "Đang đọc danh sách bản ghi." })));
  }
  if (memos.status === "noPermission") {
    return el(
      "section",
      { className: "invite" },
      el(
        "div",
        {},
        el("h2", { textContent: "Cho phép app đọc bản ghi của Ghi âm" }),
        el("p", {
          textContent:
            "Hệ thống yêu cầu quyền Truy cập toàn bộ ổ đĩa để đọc bản ghi từ app Ghi âm. Ứng dụng chỉ đọc các bản ghi bạn chọn và xử lý hoàn toàn trên máy.",
        }),
        el(
          "ol",
          { className: "steps" },
          el("li", { textContent: "Mở Cài đặt hệ thống bằng nút bên dưới." }),
          el("li", { textContent: "Bật A-Sir trong danh sách. Nếu chưa có, bấm dấu + và chọn app." }),
          el("li", { textContent: "Quay lại đây và mở lại app." }),
        ),
        el(
          "div",
          { className: "actions" },
          el("button", {
            className: "add",
            textContent: "Mở Cài đặt hệ thống",
            onclick: () => invoke("open_full_disk_settings"),
          }),
          el("button", { className: "link", textContent: "Mở lại app", onclick: () => invoke("relaunch") }),
        ),
      ),
    );
  }
  if (memos.status === "failed") {
    return el(
      "section",
      { className: "invite" },
      el(
        "div",
        {},
        el("h2", { textContent: "Không đọc được danh sách bản ghi" }),
        el("p", { className: "problem problem-text", textContent: memos.message }),
        el("button", { className: "add", textContent: "Thử lại", onclick: openMemos }),
      ),
    );
  }
  if (memos.recordings.length === 0) {
    return el(
      "section",
      { className: "invite" },
      el(
        "div",
        {},
        el("h2", { textContent: "Chưa có bản ghi nào trong app Ghi âm" }),
        el("p", { textContent: "Bản ghi mới sẽ hiện ở đây sau khi đồng bộ." }),
      ),
    );
  }
  const recordings = memos.recordings;
  const pane = el(
    "section",
    { className: "reader" },
    el(
      "header",
      { className: "reader-head memo-head" },
      el("h2", { textContent: `App Ghi âm (${recordings.length})` }),
      el(
        "div",
        { className: "memo-tools" },
        el(
          "div",
          { className: "memo-search" },
          el("label", { htmlFor: "memo-filter", className: "field-label", textContent: "Tìm bản ghi theo tên" }),
          el("input", {
            className: "memo-filter",
            id: "memo-filter",
            type: "search",
            value: memoFilter,
            oninput: (e: Event) => {
              memoFilter = (e.target as HTMLInputElement).value;
              refreshMemoControls();
            },
          }),
        ),
        el("button", {
          className: "link memo-all",
          onclick: () => {
            const selectable = recordings.filter((r) => matchesFilter(r) && r.onDisk && !inQueue(r.path));
            const clear = selectable.every((r) => memoChosen.has(r.path));
            for (const r of selectable) {
              if (clear) memoChosen.delete(r.path);
              else memoChosen.add(r.path);
            }
            refreshMemoControls();
          },
        }),
      ),
    ),
    el("ul", { className: "memos" }),
    el(
      "footer",
      { className: "memo-foot" },
      el("button", {
        className: "add memo-start",
        onclick: async () => {
          const choices = memoPick(recordings).map(({ path, title }) => ({ path, title }));
          for (const { path } of choices) memoChosen.delete(path);
          await reportSkipped(await invoke<string[]>("enqueue_voice_memos", { choices }));
          refreshMemoControls();
        },
      }),
    ),
  );
  return pane;
}

function parseTimestampSeconds(raw: string): number {
  const parts = raw
    .trim()
    .split(":")
    .map((p) => Number.parseFloat(p));
  if (parts.some((n) => !Number.isFinite(n))) return 0;
  if (parts.length === 3) return parts[0] * 3600 + parts[1] * 60 + parts[2];
  if (parts.length === 2) return parts[0] * 60 + parts[1];
  return parts[0] ?? 0;
}

const readerPlayerDock = el("div", { className: "player" });
readerPlayerDock.hidden = true;
const readerAudio = el("audio", { controls: true, preload: "metadata" });
const readerAudioProblem = el("span", { className: "problem" });
readerPlayerDock.append(readerAudio, readerAudioProblem);
let readerAudioJobId: number | null = null;
let readerAudioPendingSeek: number | null = null;

function resetReaderAudioIfChanged(jobId: number | null) {
  if (readerAudioJobId === jobId) return;
  readerAudioJobId = jobId;
  readerAudioPendingSeek = null;
  readerAudio.pause();
  readerAudio.removeAttribute("src");
  readerAudio.load();
  readerAudioProblem.textContent = "";
  readerPlayerDock.hidden = true;
}

function seekReaderAudio(seconds: number) {
  const target = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
  if (readerAudio.readyState >= 1) {
    const clamped = Number.isFinite(readerAudio.duration)
      ? Math.min(target, readerAudio.duration)
      : target;
    readerAudio.currentTime = clamped;
    readerAudio.play().catch(() => {});
  } else {
    readerAudioPendingSeek = target;
    readerAudio.load();
  }
}

readerAudio.onloadedmetadata = () => {
  readerAudio.hidden = false;
  readerAudioProblem.textContent = "";
  if (readerAudioPendingSeek !== null) {
    const target = readerAudioPendingSeek;
    readerAudioPendingSeek = null;
    const clamped = Number.isFinite(readerAudio.duration)
      ? Math.min(target, readerAudio.duration)
      : target;
    readerAudio.currentTime = clamped;
    readerAudio.play().catch(() => {});
  }
};

readerAudio.onerror = () => {
  readerAudioPendingSeek = null;
  readerAudio.hidden = true;
  const code = readerAudio.error?.code;
  readerAudioProblem.textContent =
    code === 2
      ? "Lỗi kết nối nội bộ khi đọc file ghi âm."
      : code === 3
        ? "Không giải mã được file ghi âm này."
        : "Không phát được file ghi âm này.";
};

async function playReaderAt(jobId: number, seconds: number) {
  if (readerAudioJobId !== jobId) {
    resetReaderAudioIfChanged(jobId);
  }
  readerPlayerDock.hidden = false;
  readerAudioProblem.textContent = "";
  readerAudio.hidden = false;
  if (!readerAudio.getAttribute("src")) {
    try {
      const src = await invoke<string>("allow_job_audio", { id: jobId });
      if (readerAudioJobId !== jobId) return;
      readerAudioPendingSeek = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
      readerAudio.src =
        src.startsWith("http://") || src.startsWith("https://") ? src : convertFileSrc(src);
      return;
    } catch (e) {
      if (readerAudioJobId !== jobId) return;
      readerAudio.hidden = true;
      readerAudioProblem.textContent = String(e);
      return;
    }
  }
  seekReaderAudio(seconds);
}

function transcriptLines(jobId: number, lines: Line[]): HTMLElement[] {
  return lines.map(({ start, text }, index) => {
    const displayTime = start.replace(/^00:/, "");
    const timeEl = start
      ? el("button", {
          type: "button",
          className: "line-time",
          textContent: displayTime,
          title: `Nghe lại từ ${displayTime}`,
          ariaLabel: `Nghe lại từ ${displayTime}`,
          onclick: () => void playReaderAt(jobId, parseTimestampSeconds(start)),
        })
      : el("span", { className: "line-time-empty" });

    let lastSaved = text;
    let saveTimer: number | undefined;
    const saveLine = async (nextText: string) => {
      const normalized = nextText.replace(/\r?\n/g, " ").replace(/\s+/g, " ").trim();
      if (normalized === lastSaved) return;
      try {
        const updated = await invoke<{ text: string; lines: Line[] }>("update_transcript_line", {
          id: jobId,
          index,
          text: normalized,
        });
        lastSaved = normalized;
        if (transcript?.id === jobId) {
          transcript = { id: jobId, ...updated };
        }
      } catch (e) {
        readerNote = `Chưa lưu được chỉnh sửa: ${e}`;
        render();
      }
    };

    const textEl = el("p", {
      className: "line-text",
      textContent: text,
      contentEditable: "true",
      role: "textbox",
      spellcheck: false,
      ariaLabel: displayTime ? `Nội dung tại ${displayTime}` : `Dòng ${index + 1}`,
      oninput: () => {
        window.clearTimeout(saveTimer);
        saveTimer = window.setTimeout(() => {
          void saveLine(textEl.textContent ?? "");
        }, 700);
      },
      onblur: () => {
        window.clearTimeout(saveTimer);
        void saveLine(textEl.textContent ?? "");
      },
      onkeydown: (ev: KeyboardEvent) => {
        if (ev.isComposing) return;
        if (ev.key === "Enter" && !ev.shiftKey) {
          ev.preventDefault();
          textEl.blur();
        } else if (ev.key === "Escape") {
          textEl.textContent = lastSaved;
          textEl.blur();
        }
      },
    });

    return el("div", { className: "line" }, timeEl, textEl);
  });
}

function readerPane(): HTMLElement {
  const job = jobs.find((j) => j.id === selected);
  if (!job) return invite();
  const state = job.state;
  if (state.kind !== "done") {
    const title =
      state.kind === "failed"
        ? "Chưa chép lời được bản ghi này"
        : state.kind === "cancelled"
          ? "File này đã được huỷ"
          : "Văn bản sẽ hiện ở đây khi xong";
    return el(
      "section",
      { className: "invite" },
      el(
        "div",
        {},
        el("h2", { textContent: title }),
        el("p", { className: state.kind === "failed" ? "problem problem-text" : "", textContent: `${jobName(job)}: ${statusText(state)}` }),
      ),
    );
  }
  const shown = transcript?.id === job.id ? transcript : null;
  const text = shown?.text ?? null;
  return el(
    "section",
    { className: "reader" },
    el(
      "header",
      { className: "reader-head record-head" },
      el("div", { className: "reader-head-top" }, readerJobTitle(job)),
      readerTab === "transcript" ? el(
        "div",
        { className: "reader-actions" },
        el(
          "button",
          {
            className: "btn-primary",
            title: "Chép toàn bộ văn bản",
            disabled: text === null,
            onclick: async () => {
              await writeText(text ?? "");
              note("Đã sao chép bản chép lời.");
            },
          },
          icon("copy", 15),
          el("span", { textContent: "Sao chép" }),
        ),
        el(
          "button",
          {
            className: "btn-ghost",
            title: "Chép lời lại",
            onclick: () => rerunJob(job.id),
          },
          icon("sync", 15),
          el("span", { textContent: "Chép lời lại" }),
        ),
        el(
          "button",
          {
            className: "btn-ghost",
            title: "Mở thư mục",
            onclick: () => revealItemInDir(state.txt),
          },
          icon("folder", 15),
          el("span", { textContent: "Mở thư mục" }),
        ),
      ) : null,
    ),
    recordFlowTabs(readerTab === "context" ? "context" : "transcript", flowNavFor(job)),
    readerTab === "context"
      ? contextTabBody(job.id)
      : el(
          "div",
          { className: "reader-body" },
          readerNote ? el("p", { className: "note", textContent: readerNote }) : null,
          el(
            "article",
            { className: "transcript" },
            ...(shown === null ? [] : transcriptLines(job.id, shown.lines)),
          ),
          readerPlayerDock,
        ),
  );
}

function readerJobTitle(job: Job): HTMLElement {
  if (renamingJobId === job.id && renamingJobTarget === "header") {
    return jobRenameForm(job, "header");
  }
  return el(
    "h2",
    {},
    el("button", {
      id: `job-header-title-${job.id}`,
      className: "reader-title-edit",
      type: "button",
      title: "Bấm để đổi tên",
      onclick: () => beginJobRename(job, "header"),
    }, jobName(job)),
  );
}

function flowNavFor(job: Job): RecordFlowNav {
  const cleanState = getAiCleanButtonState(job.id);
  const diagramState = getDiagramButtonState(job.id);
  return {
    openTranscript: () => {
      if (view === "reader" && readerTab === "transcript") return;
      view = "reader";
      readerTab = "transcript";
      render();
    },
    openContext: () => {
      if (view === "reader" && readerTab === "context") return;
      view = "reader";
      readerTab = "context";
      render();
    },
    openClean: () => {
      view = "aiClean";
      render();
    },
    openSummary: () => {
      view = "note";
      render();
    },
    openDiagram: () => {
      view = "diagram";
      render();
    },
    cleanLabel: cleanState === "running" ? "Đang làm sạch…" : "Bản làm sạch",
    noteLabel: isNoteGenerating(job.id) ? "Đang tạo biên bản…" : "Biên bản",
    diagramLabel: diagramState === "running" ? "Đang vẽ sơ đồ…" : "Sơ đồ",
  };
}

subscribeNoteRuns((jobId) => {
  if (selected !== jobId) return;
  const noteTab = root.querySelector("#record-flow-note");
  if (noteTab) {
    noteTab.textContent = isNoteGenerating(jobId) ? "Đang tạo biên bản…" : "Biên bản";
  }
});

function note(message: string) {
  readerNote = message;
  render();
}

function invite(): HTMLElement {
  const finished = jobs.find((job) => job.state.kind === "done");
  return el(
    "section",
    { className: "invite" },
    el(
      "div",
      { className: "workspace-start" },
      el("h2", { textContent: jobs.length ? "Chọn một bản ghi" : "Thêm bản ghi" }),
      el("p", {
        textContent: jobs.length
          ? "Mở bản ghi để xem bản chép, nghe lại hoặc tạo biên bản."
          : "Thả file MP3, M4A hoặc WAV vào cửa sổ. A-Sir chép lời ngay trên máy.",
      }),
      el(
        "div",
        { className: "actions wrap" },
        el("button", {
          className: "btn-primary",
          textContent: "Thêm file",
          onclick: () => addFiles(),
        }),
        hasVoiceMemos
          ? el("button", {
              className: "btn-ghost",
              textContent: "Từ app Ghi âm",
              onclick: openMemos,
            })
          : null,
      ),
      finished
        ? el(
            "div",
            { className: "workspace-start-record" },
            el("span", { className: "field-label", textContent: "Bản chép có sẵn" }),
            el("button", {
              className: "link",
              textContent: jobName(finished),
              onclick: () => select(finished.id),
            }),
          )
        : null,
    ),
  );
}

let activeOnboarding: HTMLElement | null = null;

function firstRun(): HTMLElement {
  if (!activeOnboarding) {
    activeOnboarding = onboardingPane(() => {
      activeOnboarding = null;
      modelsReady = true;
      render();
    });
  }
  return activeOnboarding;
}

function appNav(): HTMLElement {
  const recordsActive = ["reader", "note", "aiClean", "diagram"].includes(view);
  const settingsActive = view === "settings";
  const item = (label: string, glyph: Parameters<typeof icon>[0], active: boolean, action: () => void) =>
    el("button", {
      className: `app-nav-item${active ? " active" : ""}`,
      ariaCurrent: active ? "page" : null,
      ariaLabel: label,
      title: label,
      onclick: action,
    }, icon(glyph, 17), el("span", { textContent: label }));
  const utility = (id: string, label: string, glyph: Parameters<typeof icon>[0], active: boolean, action: () => void, title = label) =>
    el("button", {
      id,
      className: `app-nav-item app-nav-utility${active ? " active" : ""}`,
      ariaCurrent: active ? "page" : null,
      ariaExpanded: id === "nav-search-toggle" ? String(searchingQueue) : null,
      ariaLabel: label,
      title,
      onclick: action,
    }, icon(glyph, 17), el("span", { textContent: label }));
  return el("nav", { className: "app-nav", ariaLabel: "Điều hướng chính" },
    el("div", { className: "app-nav-utilities" },
      utility("nav-add-files", "Thêm file", "plus", false, () => addFiles(selectedGroup ?? undefined), selectedGroup ? `Thêm file vào nhóm “${selectedGroup}”` : "Thêm file âm thanh, video hoặc văn bản"),
      utility("nav-add-text", "Nhập text", "fileText", false, () => addTextFiles(selectedGroup ?? undefined), selectedGroup ? `Nhập file .txt/.md vào nhóm “${selectedGroup}” (không cần Whisper)` : "Nhập file .txt/.md (không cần Whisper)"),
      utility("nav-search-toggle", "Tìm bản ghi", "search", searchingQueue, () => {
        searchingQueue = !searchingQueue;
        if (!searchingQueue) queueSearchQuery = "";
        render();
        if (searchingQueue) document.getElementById("queue-search")?.focus();
      }),
    ),
    el("div", { className: "app-nav-items" },
      item("Bản ghi", "fileText", recordsActive, () => { view = "reader"; readerTab = "transcript"; render(); }),
      item("Ghi âm trực tiếp", "mic", view === "liveRecording", () => { view = "liveRecording"; livePreview = ""; render(); }),
      hasVoiceMemos ? item("Ghi âm", "folder", view === "memos", () => void openMemos()) : null,
    ),
    el("div", { className: "app-nav-bottom" },
      item("Cấu hình", "sliders", settingsActive, () => { view = "settings"; selected = null; render(); }),
      el("button", { className: "app-nav-item", title: "Hướng dẫn nhanh", ariaLabel: "Xem hướng dẫn nhanh", onclick: (event) => startOnboardingTour(event.currentTarget as HTMLButtonElement) }, icon("help", 17), el("span", { textContent: "Hướng dẫn" })),
    ),
  );
}

function rightPane(): HTMLElement {
  if (view === "liveRecording") {
    const profiles = [
      ["meeting", "Họp", "Tổng quan, quyết định và việc cần làm", "summary"],
      ["interview", "Phỏng vấn", "Thông tin chính, trích dẫn và câu hỏi tiếp", "mic"],
      ["selfNote", "Ghi chú cá nhân", "Ý chính và việc cần nhớ", "fileText"],
      ["lecture", "Bài giảng", "Chủ đề, khái niệm và điểm cần ôn", "diagram"],
    ] as const;
    const runningJob = busy || jobs.some((job) => job.state.kind === "running");
    const queuedJob = jobs.some((job) => job.state.kind === "queued");
    const blockedReason = runningJob
      ? "Hàng đợi đang chép lời. Hãy đợi xong hoặc tạm dừng trước khi ghi âm."
      : queuedJob && !paused
        ? "Hàng đợi đang bật. Hãy tạm dừng hàng đợi trước khi ghi âm."
        : "";
    const cannotStart = !liveRecording && Boolean(blockedReason);
    return el("section", { className: "live-recording" },
      el("header", { className: "live-header" },
        el("button", { className: "live-back icon-btn", ariaLabel: "Quay lại", title: "Quay lại", textContent: "←", disabled: liveRecording || liveStarting, onclick: () => { view = "reader"; render(); } }),
        el("h1", { textContent: "Ghi âm trực tiếp" }),
        liveRecording ? el("div", { className: "live-header-status" },
          el("span", { className: "live-state", role: "status" }, el("span", { className: "live-recording-dot" }), "Đang ghi âm"),
          el("time", { className: "live-timer", id: "live-elapsed", textContent: formatLiveTime() }),
        ) : null,
      ),
      !liveRecording ? el("section", { className: "live-profiles", ariaLabel: "Chọn profile tóm tắt" },
        el("div", { className: "live-section-heading" }, el("h2", { id: "live-profile-heading", textContent: "Bạn đang ghi âm gì?" })),
        el("div", { className: "live-profile-grid" }, ...profiles.map(([id, label, description, glyph]) => el("button", {
          type: "button",
          className: `live-profile${liveRecordingType === id ? " selected" : ""}`,
          ariaPressed: String(liveRecordingType === id),
          onclick: () => { liveRecordingType = id; render(); },
        }, el("span", { className: "live-profile-title" }, icon(glyph, 19), el("strong", { textContent: label })), el("span", { textContent: description }), liveRecordingType === id ? el("span", { className: "live-profile-selected", textContent: "Đang chọn" }) : null))),
      ) : null,
      el("section", { className: `live-transcript${liveRecording ? " is-recording" : ""}`, ariaLabel: "Bản chép tạm thời" },
        el("div", { className: "live-transcript-heading" },
          el("h2", { id: "live-transcript-heading", textContent: "Bản chép tạm thời" }),
          !liveRecording ? el("time", { className: "live-timer", textContent: "00:00" }) : null,
        ),
        el("div", { className: `live-preview${livePreview ? " has-text" : ""}`, role: "log", ariaLive: "polite", textContent: livePreview || (liveRecording ? "Đang chờ đoạn chép lời đầu tiên…" : "Nhấn ghi âm để bắt đầu chép lời theo thời gian thực.") }),
        liveRecording ? el("div", { className: "live-audio-status" },
          el("div", { className: "live-audio-indicator" }, icon("mic", 15), el("span", { className: "live-wave", ariaHidden: "true" }, ...Array.from({ length: 5 }, (_, i) => el("i", { className: `wave-bar wave-bar-${i + 1}` }))), el("span", { textContent: "Đang nhận âm thanh" })),
        ) : null,
      ),
      el("div", { className: "live-action-row" },
        el("button", { className: liveRecording ? "btn-danger" : "btn-primary", disabled: liveStarting || cannotStart, onclick: () => void toggleLiveRecording() }, icon(liveRecording ? "stop" : "mic", 16), liveRecording ? "Dừng ghi âm và chép lời" : liveStarting ? "Đang chuẩn bị ghi âm…" : "Bắt đầu ghi âm"),
        liveStarting ? el("p", { className: "live-operation", role: "status", textContent: liveOperationText || "Đang chuẩn bị ghi âm…" }) : cannotStart ? el("p", { className: "live-operation", role: "status", textContent: blockedReason }) : null,
      ),
    );
  }
  if (view === "memos") return memosPane();
  if (view === "settings") {
    const tab = pendingSettingsTab;
    pendingSettingsTab = undefined;
    return settingsPane(tab);
  }
  const job = jobs.find((j) => j.id === selected);
  if (view === "note" && job) {
    return notePane(job.id, jobName(job), {
      openSettings: () => {
        view = "settings";
        selected = null;
        pendingSettingsTab = "ai";
        render();
      },
      openGlossary: () => {
        view = "settings";
        selected = null;
        pendingSettingsTab = "glossary";
        render();
      },
      openContext: () => {
        view = "reader";
        readerTab = "context";
        render();
      },
      back: () => select(job.id),
      flow: flowNavFor(job),
      defaultProfileId: job.recordingType ? ({ meeting: "recording-meeting", interview: "recording-interview", selfNote: "recording-self-note", lecture: "recording-lecture" } as const)[job.recordingType] : undefined,
    });
  }
  if (view === "diagram" && job) {
    const hasText =
      transcript?.id === job.id ? transcript.text.trim().length > 0 : job.state.kind === "done";
    return diagramPane(job.id, jobName(job), hasText, {
      openSettings: () => {
        view = "settings";
        selected = null;
        pendingSettingsTab = "ai";
        render();
      },
      openSummary: () => {
        view = "note";
        render();
      },
      back: () => select(job.id),
      flow: flowNavFor(job),
    });
  }
  if (view === "aiClean" && job) {
    return aiCleanPane(job.id, jobName(job), {
      currentTitle: () => jobName(jobs.find((item) => item.id === job.id) ?? job),
      onCleaned: () => markCleanTitleLocally(job.id),
      openSettings: () => {
        view = "settings";
        selected = null;
        pendingSettingsTab = "ai";
        render();
      },
      openContext: () => {
        view = "reader";
        readerTab = "context";
        render();
      },
      openSummary: () => {
        view = "note";
        render();
      },
      back: () => {
        view = "reader";
        readerTab = "transcript";
        render();
      },
      onSaved: (path) => {
        markCleanTitleLocally(job.id);
        view = "reader";
        readerTab = "transcript";
        readerNote = `Đã lưu bản làm sạch: ${baseName(path)} (cùng thư mục với bản gốc).`;
        render();
      },
      onPlayAt: (time) => void playReaderAt(job.id, parseTimestampSeconds(time)),
      player: readerPlayerDock,
      flow: flowNavFor(job),
    });
  }
  return readerPane();
}

async function toggleLiveRecording() {
  try {
    if (!liveRecording) {
      liveStarting = true;
      liveOperationText = "Đang nạp Whisper và model tách người nói…";
      render();
      await invoke("start_live_recording", { recordingType: liveRecordingType, language: LIVE_LANGUAGE, speakerCount: LIVE_SPEAKER_COUNT });
      liveRecording = true;
      liveStartedAt = Date.now();
      liveClock = setInterval(() => {
        const timer = document.getElementById("live-elapsed");
        if (timer) timer.textContent = formatLiveTime();
      }, 1000);
      liveStarting = false;
    } else {
      liveRecording = false;
      clearInterval(liveClock);
      liveClock = undefined;
      liveStarting = true;
      liveOperationText = "Đang hoàn tất ghi âm và tách người nói…";
      render();
      const result = await invoke<{ jobId: number; speakerWarning: string | null }>("stop_live_recording");
      selected = result.jobId;
      view = "reader";
      if (result.speakerWarning) await message(result.speakerWarning, { title: "Tách người nói", kind: "warning" });
    }
  } catch (error) {
    liveRecording = false;
    clearInterval(liveClock);
    liveClock = undefined;
    await message(String(error), { title: "Ghi âm trực tiếp", kind: "error" });
  } finally {
    liveStarting = false;
    liveOperationText = "";
  }
  render();
}

function formatLiveTime(): string {
  const totalSeconds = Math.max(0, Math.floor((Date.now() - liveStartedAt) / 1000));
  return `${String(Math.floor(totalSeconds / 60)).padStart(2, "0")}:${String(totalSeconds % 60).padStart(2, "0")}`;
}

function render() {
  const scroller = root.querySelector(".transcript");
  const scrollTop = scroller?.scrollTop ?? 0;
  const list = root.querySelector(".jobs");
  const listTop = list?.scrollTop ?? 0;
  const focusId = document.activeElement?.id;

  root.replaceChildren(
    modelsReady
      ? el("div", { className: `layout${["settings", "memos", "liveRecording"].includes(view) ? " layout-focused" : ""}` }, appNav(), queuePane(), el("main", {}, rightPane()))
      : firstRun(),
  );
  refreshMemoControls();

  const nextScroller = root.querySelector(".transcript");
  if (nextScroller) nextScroller.scrollTop = scrollTop;
  const nextList = root.querySelector(".jobs");
  if (nextList) nextList.scrollTop = listTop;
  if (focusId) document.getElementById(focusId)?.focus({ preventScroll: true });
}

async function main() {
  document.addEventListener("click", saveRenameWhenClickingOutside, true);
  await listen<string>("live-transcript", ({ payload }) => {
    livePreview = [livePreview, payload].filter(Boolean).join("\n");
    if (view === "liveRecording") render();
  });
  const initial = await invoke<Snapshot>("snapshot");
  jobs = initial.jobs;
  groups = initial.groups ?? [];
  paused = initial.paused;
  busy = initial.busy;
  modelsReady = initial.modelsReady;
  audioExtensions = initial.audioExtensions;
  modelLabels = initial.modelLabels ?? {};
  render();
  if (modelsReady && !hasSeenTour()) {
    queueMicrotask(() => startOnboardingTour());
  }

  await listen<Queue>("queue", ({ payload }) => {
    const wasDone = jobs.find((j) => j.id === selected)?.state.kind === "done";
    jobs = payload.jobs;
    const mergedJobIds = new Set(jobs.filter((job) => job.mergedSources?.length).map((job) => job.id));
    for (const id of collapsedMergedSources) {
      if (!mergedJobIds.has(id)) collapsedMergedSources.delete(id);
    }
    const currentJobIds = new Set(jobs.map((job) => job.id));
    mergeSelection = mergeSelection.filter((id) => currentJobIds.has(id));
    groups = payload.groups ?? [];
    paused = payload.paused;
    busy = payload.busy;
    if (selected !== null && !jobs.some((job) => job.id === selected)) {
      selected = null;
      transcript = null;
      view = "reader";
      readerTab = "transcript";
      render();
      return;
    }
    if (pointerDrag?.active) {
      pendingQueueRender = true;
      return;
    }
    if (view === "reader" && readerTab === "transcript" && selected !== null
      && !wasDone && jobs.find((j) => j.id === selected)?.state.kind === "done") {
      select(selected);
    } else if (document.activeElement?.id === "queue-search") {
      refreshQueueListOnly();
    } else if (view === "reader" && readerTab === "transcript") {
      refreshQueueOnly();
    } else if (modelsReady && (view !== "reader" || readerTab === "context" || wasDone)) {
      refreshQueueOnly();
      refreshMemoControls();
    } else {
      render();
    }
  });
  await listen<LocalModelProgress>("local-model-progress", ({ payload }) => {
    if (download && "percent" in download && download.percent !== payload.percent) {
      download = { percent: payload.percent };
      render();
    }
  });
  const groupBlockAtPoint = (pos?: { x: number; y: number }): HTMLElement | null => {
    if (!pos) return null;
    const dpr = window.devicePixelRatio || 1;
    return (
      document.elementFromPoint(pos.x / dpr, pos.y / dpr)?.closest<HTMLElement>("[data-drop-group]") ??
      document.elementFromPoint(pos.x, pos.y)?.closest<HTMLElement>("[data-drop-group]") ??
      null
    );
  };
  await getCurrentWebview().onDragDropEvent(({ payload }) => {
    const hovering = payload.type === "enter" || payload.type === "over";
    document.body.classList.toggle("dropping", hovering);
    if (hovering && modelsReady) {
      setDragHighlight(groupBlockAtPoint(payload.position));
    } else if (payload.type === "leave") {
      clearDragHighlight();
    } else if (payload.type === "drop" && modelsReady) {
      const hit = groupBlockAtPoint(payload.position);
      const targetGroup = hit?.dataset.dropGroup || undefined;
      clearDragHighlight();
      // Folders and stray files dropped along with recordings are left out quietly.
      const paths = payload.paths.filter((p) =>
        audioExtensions.includes(p.split(".").pop()?.toLowerCase() ?? ""),
      );
      if (paths.length) enqueue(paths, targetGroup);
    }
  });
}

  window.addEventListener("pointermove", (e: PointerEvent) => {
    if (!pointerDrag) return;
    if (!pointerDrag.active) {
      if (Math.hypot(e.clientX - pointerDrag.startX, e.clientY - pointerDrag.startY) < 6) return;
      pointerDrag.active = true;
      pointerDrag.sourceEl.classList.add("is-dragging");
      document.body.classList.add("dragging-job");
      const ghost = el("div", { className: "drag-ghost", textContent: pointerDrag.label });
      document.body.append(ghost);
      pointerDrag.ghost = ghost;
    }
    if (pointerDrag.ghost) {
      pointerDrag.ghost.style.transform = `translate(${e.clientX + 12}px, ${e.clientY + 12}px)`;
    }
    const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-drop-group]") ?? null;
    setDragHighlight(hit);
    pointerDrag.targetGroup = hit ? (hit.dataset.dropGroup || null) : undefined;
  });

  const finishPointerDrag = (applyDrop: boolean) => {
    if (!pointerDrag) return;
    const drag = pointerDrag;
    pointerDrag = null;
    if (!drag.active) return;
    suppressClickOnce = true;
    setTimeout(() => {
      suppressClickOnce = false;
    }, 0);
    drag.sourceEl.classList.remove("is-dragging");
    drag.ghost?.remove();
    document.body.classList.remove("dragging-job");
    clearDragHighlight();
    if (applyDrop && drag.targetGroup !== undefined) {
      const current = jobs.find((j) => j.id === drag.jobId);
      if ((current?.group ?? null) !== drag.targetGroup) {
        moveJobToGroup(drag.jobId, drag.targetGroup);
      }
    }
    if (pendingQueueRender) {
      pendingQueueRender = false;
      if (view !== "reader" && modelsReady) {
        refreshQueueOnly();
        refreshMemoControls();
      } else {
        render();
      }
    }
  };
  window.addEventListener("pointerup", () => finishPointerDrag(true));
  window.addEventListener("pointercancel", () => finishPointerDrag(false));

  document.addEventListener("click", () => {
    if (openColorGroup !== null) {
      openColorGroup = null;
      const q = root.querySelector(".queue");
      if (q) q.replaceWith(queuePane());
    }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && openColorGroup !== null) {
      const toggleId = `group-color-${encodeURIComponent(openColorGroup)}`;
      openColorGroup = null;
      refreshQueueOnly();
      document.getElementById(toggleId)?.focus();
    }
  });
  window.addEventListener("asr-model-label", (e) => {
    const detail = (e as CustomEvent<{ id: string; label: string }>).detail;
    if (detail?.id && detail?.label) {
      modelLabels[detail.id] = detail.label;
      const q = root.querySelector(".queue");
      if (q) q.replaceWith(queuePane());
    }
  });

  void main().then(() => {
    // Check after the workspace is ready so update discovery never delays startup.
    void checkAndPromptAppUpdate(true);
  }).catch((error) => {
    root.replaceChildren(el("main", { className: "invite" }, el(
      "div",
      {},
      el("h1", { textContent: "Không mở được A-Sir" }),
      el("p", { className: "problem problem-text", role: "alert", textContent: String(error) }),
      el("button", { className: "btn-primary", textContent: "Thử lại", onclick: () => location.reload() }),
    )));
  });

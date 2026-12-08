import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

import { describeContext, type MeetingContextView } from "./context";
import { el, whenViewRemoved } from "./dom";
import { icon } from "./icons";
import {
  type AiView,
  ensureMenuDismissListeners,
  formatProgressMeta,
  type MeetingTemplates,
  pickAndImportTemplate,
  PROVIDER_NAME,
  PROVIDERS,
  type Provider,
  type RecordFlowNav,
  recordFlowTabs,
  resetTemplate,
} from "./ipc";

type Evidence = { time: string; quote: string; seconds: number };
type Row = {
  title: string;
  agreed: string;
  note: string;
  evidence: Evidence[];
  uncertain: string[];
  fields?: Record<string, string>;
};
type ActionItem = {
  task: string;
  owner?: string | null;
  deadline?: string | null;
  missing?: string[];
  evidence?: Evidence[];
};
type Pending = { row: Row; reason: string };
type Draft = {
  discussion?: string[];
  rows: Row[];
  actions?: ActionItem[];
  pending: Pending[];
  usedModel?: string | null;
  fallbackFrom?: string | null;
};
/** The working copy. Row text is HTML by now, because it is edited in place. */
type Note = Draft & { greeting: string; intro: string; profileId?: string };

type ProfileLabels = { title: string; detail: string; note: string; discussion: string; actions: string; pending: string };
const PROFILE_LABELS: Record<string, ProfileLabels> = {
  "recording-meeting": { title: "Hạng mục", detail: "Nội dung thống nhất", note: "Ghi chú", discussion: "Nội dung trao đổi chính", actions: "Việc cần làm", pending: "Cần xác nhận" },
  "recording-interview": { title: "Chủ đề", detail: "Thông tin và quan điểm", note: "Trích dẫn / ghi chú", discussion: "Điểm nổi bật trong buổi phỏng vấn", actions: "Câu hỏi tiếp theo", pending: "Cần xác minh" },
  "recording-self-note": { title: "Ý chính", detail: "Nội dung", note: "Điều cần nhớ", discussion: "Ý tưởng và ghi nhớ", actions: "Việc bản thân cần làm", pending: "Cần tìm hiểu" },
  "recording-lecture": { title: "Khái niệm", detail: "Diễn giải", note: "Ví dụ / ghi chú", discussion: "Ghi chú bài giảng", actions: "Việc ôn tập", pending: "Cần làm rõ" },
};
function labelsForProfile(profileId?: string): ProfileLabels {
  return PROFILE_LABELS[profileId ?? ""] ?? PROFILE_LABELS["recording-meeting"]!;
}

const SAVE_DELAY_MS = 700;

function escapeHtml(text: string): string {
  const holder = document.createElement("div");
  holder.textContent = text;
  return holder.innerHTML;
}

/** The model writes **bold** and line breaks; everything else from it is plain text. */
function fromModelText(text: string): string {
  return escapeHtml(text)
    .replace(/\*\*(.+?)\*\*/g, "<b>$1</b>")
    .replace(/\n/g, "<br>");
}

function toHtmlRow(row: Row): Row {
  return {
    ...row,
    title: fromModelText(row.title),
    agreed: fromModelText(row.agreed),
    note: fromModelText(row.note),
  };
}

/** Keeps only what an email should carry: bold, italics, line breaks and http(s) links. */
export function cleanHtml(html: string): string {
  const source = document.createElement("template");
  source.innerHTML = html;
  const walk = (node: Node): string => {
    if (node.nodeType === Node.TEXT_NODE) return escapeHtml(node.textContent ?? "");
    if (node.nodeType !== Node.ELEMENT_NODE) return "";
    const element = node as Element;
    const inner = [...element.childNodes].map(walk).join("");
    switch (element.tagName) {
      case "B":
      case "STRONG":
        return `<b>${inner}</b>`;
      case "I":
      case "EM":
        return `<i>${inner}</i>`;
      case "BR":
        return "<br>";
      case "A": {
        const href = element.getAttribute("href") ?? "";
        return /^https?:\/\//i.test(href)
          ? `<a href="${escapeHtml(href).replace(/"/g, "&quot;")}" style="color:#0563C1">${inner}</a>`
          : inner;
      }
      case "DIV":
      case "P":
        return `<br>${inner}`;
      default:
        return inner;
    }
  };
  return [...source.content.childNodes].map(walk).join("").replace(/^(<br>)+/, "");
}

/** What the recipients see: no times, quotes or pending items. Styles are inline for email clients. */
export function emailHtml(note: Note): string {
  const labels = labelsForProfile(note.profileId);
  const font = "font-family:'Times New Roman',Times,serif;font-size:11pt;";
  const cell = `border:1px solid #d9d9d9;padding:6px 10px;vertical-align:middle;${font}`;
  const head = `background:#2F5D46;color:#ffffff;border:1px solid #2F5D46;padding:6px 10px;text-align:left;${font}`;
  const rows = note.rows
    .map(
      (r, i) =>
        `<tr style="background:${i % 2 ? "#F3F5F7" : "#FFFFFF"}">` +
        `<td style="${cell}">${i + 1}</td><td style="${cell}">${cleanHtml(r.title)}</td>` +
        `<td style="${cell}">${cleanHtml(r.agreed)}</td><td style="${cell}">${cleanHtml(r.note)}</td></tr>`,
    )
    .join("");
  return (
    `<p style="${font}">${cleanHtml(note.greeting)}</p>` +
    `<p style="${font}">${cleanHtml(note.intro)}</p>` +
    `<table style="border-collapse:collapse;width:100%"><thead><tr>` +
    `<th style="${head}">#</th><th style="${head}">${labels.title}</th>` +
    `<th style="${head}">${labels.detail}</th><th style="${head}">${labels.note}</th>` +
    `</tr></thead><tbody>${rows}</tbody></table>`
  );
}

/** Converts edited HTML to plain text (preserving `<br>` as newlines by default). */
function htmlToText(html: string, preserveBreaks = true): string {
  const holder = document.createElement("div");
  const cleaned = cleanHtml(html);
  holder.innerHTML = preserveBreaks ? cleaned.replace(/<br\s*\/?>/gi, "\n") : cleaned;
  return holder.textContent ?? "";
}

function isUrl(text: string): boolean {
  return /^https?:\/\/\S+$/i.test(text.trim());
}

/** A URL pasted over selected text becomes a link; other pastes arrive as plain text. */
function handlePaste(event: ClipboardEvent) {
  event.preventDefault();
  const text = event.clipboardData?.getData("text/plain") ?? "";
  const selection = window.getSelection();
  if (isUrl(text) && selection && !selection.isCollapsed) {
    document.execCommand("createLink", false, text.trim());
  } else if (isUrl(text)) {
    const url = escapeHtml(text.trim());
    document.execCommand("insertHTML", false, `<a href="${url}">${url}</a>`);
  } else {
    document.execCommand("insertText", false, text);
  }
}

function editable(
  html: string,
  className: string,
  label: string,
  onChange: (html: string) => void,
): HTMLElement {
  const node = el("div", {
    className,
    contentEditable: "true",
    role: "textbox",
    ariaMultiLine: "true",
    ariaLabel: label,
    spellcheck: false,
    onpaste: handlePaste,
    oninput: () => onChange(cleanHtml(node.innerHTML)),
  });
  node.innerHTML = cleanHtml(html);
  return node;
}

function editablePlain(
  text: string,
  className: string,
  label: string,
  onChange: (text: string) => void,
): HTMLElement {
  const node = el("div", {
    className,
    contentEditable: "true",
    role: "textbox",
    ariaLabel: label,
    spellcheck: false,
    onpaste: (event: ClipboardEvent) => {
      event.preventDefault();
      const plain = (event.clipboardData?.getData("text/plain") ?? "").replace(/\r?\n+/g, " ");
      document.execCommand("insertText", false, plain);
    },
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === "Enter") {
        event.preventDefault();
        node.blur();
      }
    },
    oninput: () => onChange((node.textContent ?? "").replace(/\r?\n+/g, " ")),
  });
  node.textContent = text;
  return node;
}

type GlossarySyncResult = {
  draft: Note;
  replacements: number;
  discussionReplacements: number;
};

type SummaryProfile = {
  id: string;
  name: string;
  description: string;
  builtin?: boolean;
};
type ProfilesConfig = {
  enabled: boolean;
  activeId: string;
  custom: SummaryProfile[];
};

type Links = {
  openSettings: () => void;
  openGlossary: () => void;
  openContext: () => void;
  back: () => void;
  flow: RecordFlowNav;
  defaultProfileId?: string;
};

type NoteRunState = {
  running: boolean;
  startedAt: number | null;
  provider: Provider;
  profileId: string;
  useContext: boolean;
  previousNote?: Note;
  error: string | null;
  suggestedModel?: { provider: Provider; model: string };
  completedNote?: Note;
};

const EST_NOTE_SECS = 30;
const noteRuns = new Map<number, NoteRunState>();
const noteJobListeners = new Map<number, Set<() => void>>();
const noteGlobalListeners = new Set<(jobId: number) => void>();

export function isNoteGenerating(id: number): boolean {
  return Boolean(noteRuns.get(id)?.running);
}

export function subscribeNoteRuns(fn: (jobId: number) => void): () => void {
  noteGlobalListeners.add(fn);
  return () => noteGlobalListeners.delete(fn);
}

function notifyNoteRun(id: number) {
  const listeners = noteJobListeners.get(id);
  if (listeners) {
    for (const fn of listeners) fn();
  }
  for (const fn of noteGlobalListeners) fn(id);
}

function subscribeNoteJob(id: number, fn: () => void): () => void {
  let set = noteJobListeners.get(id);
  if (!set) {
    set = new Set();
    noteJobListeners.set(id, set);
  }
  set.add(fn);
  return () => {
    set?.delete(fn);
    if (set?.size === 0) noteJobListeners.delete(id);
  };
}

async function startSummaryRun(
  id: number,
  provider: Provider,
  profileId: string,
  useContext: boolean,
  ai: AiView,
  previousNote?: Note,
): Promise<void> {
  if (noteRuns.get(id)?.running) return;
  const run: NoteRunState = {
    running: true,
    startedAt: Date.now(),
    provider,
    profileId,
    useContext,
    previousNote,
    error: null,
    suggestedModel: undefined,
    completedNote: undefined,
  };
  noteRuns.set(id, run);
  notifyNoteRun(id);

  try {
    const draft = await invoke<Draft>("summarize_job", { id, provider, profileId, useContext });
    const note: Note = {
      greeting: previousNote?.greeting ?? "",
      intro: previousNote?.intro ?? "",
      profileId,
      discussion: draft.discussion ?? [],
      rows: draft.rows.map(toHtmlRow),
      actions: draft.actions ?? [],
      pending: draft.pending.map((p) => ({ ...p, row: toHtmlRow(p.row) })),
      usedModel: draft.usedModel ?? null,
      fallbackFrom: draft.fallbackFrom ?? null,
    };
    await invoke<string>("save_note", {
      id,
      draft: note,
      html: `<!doctype html><html lang="vi"><meta charset="utf-8"><body>${emailHtml(note)}</body></html>`,
    }).catch(() => {});
    run.completedNote = note;
    run.error = null;
  } catch (e) {
    const errText = String(e);
    let suggestedModel: { provider: Provider; model: string } | undefined;
    let finalError = errText;
    if (errText.includes("404") || errText.includes("không tồn tại") || errText.includes("ngừng hoạt động")) {
      try {
        const check = await invoke<{ ok: boolean; suggestion: string | null }>("validate_saved_model", {
          provider,
          model: ai.models[provider] ?? null,
        });
        if (!check.ok && check.suggestion) {
          suggestedModel = { provider, model: check.suggestion };
          finalError = `${errText} Gợi ý chuyển sang ${check.suggestion}.`;
        }
      } catch {
        // Fall through to normal error display.
      }
    }
    run.error = finalError;
    run.suggestedModel = suggestedModel;
  } finally {
    run.running = false;
    run.startedAt = null;
    notifyNoteRun(id);
  }
}

/** Fills itself in and keeps its own state, so queue updates can't disturb typing here. */
export function notePane(id: number, name: string, links: Links): HTMLElement {
  const head = el("header", { className: "reader-head record-head" });
  const tabs = recordFlowTabs("note", links.flow);
  const scroll = el("div", { className: "note-scroll" });
  const player = el("div", { className: "player" });
  player.hidden = true;
  const audio = el("audio", { controls: true, preload: "metadata" });
  const problem = el("span", { className: "problem" });
  player.append(audio, problem);
  const pane = el("section", { className: "reader" }, head, tabs, scroll, player);

  let runningTimer: number | null = null;
  const stopRunningTimer = () => {
    if (runningTimer !== null) {
      window.clearInterval(runningTimer);
      runningTimer = null;
    }
  };

  let pendingSeek: number | null = null;

  const seekAndPlay = (seconds: number) => {
    const target = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
    if (audio.readyState >= 1) {
      const clamped = Number.isFinite(audio.duration) ? Math.min(target, audio.duration) : target;
      audio.currentTime = clamped;
      audio.play().catch(() => {});
    } else {
      pendingSeek = target;
      audio.load();
    }
  };

  audio.onloadedmetadata = () => {
    audio.hidden = false;
    problem.textContent = "";
    if (pendingSeek !== null) {
      const target = pendingSeek;
      pendingSeek = null;
      const clamped = Number.isFinite(audio.duration) ? Math.min(target, audio.duration) : target;
      audio.currentTime = clamped;
      audio.play().catch(() => {});
    }
  };

  audio.onerror = () => {
    pendingSeek = null;
    audio.hidden = true;
    const code = audio.error?.code;
    problem.textContent =
      code === 2
        ? "Lỗi kết nối nội bộ khi đọc file ghi âm."
        : code === 3
          ? "Không giải mã được file ghi âm này."
          : "Không phát được file ghi âm này. File có thể đã bị chuyển đi hoặc ở định dạng trình phát không hỗ trợ.";
  };

  const play = async (seconds: number) => {
    player.hidden = false;
    problem.textContent = "";
    audio.hidden = false;
    if (!audio.getAttribute("src")) {
      try {
        const src = await invoke<string>("allow_job_audio", { id });
        pendingSeek = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
        audio.src = src.startsWith("http://") || src.startsWith("https://") ? src : convertFileSrc(src);
        return;
      } catch (e) {
        audio.hidden = true;
        problem.textContent = String(e);
        return;
      }
    }
    seekAndPlay(seconds);
  };

  function showRunning(run: NoteRunState) {
    stopRunningTimer();
    scroll.classList.add("process-loading-scroll");
    head.replaceChildren(el("div", { className: "reader-head-top" }, el("h2", { textContent: name })));
    const fill = el("i");
    const bar = el("div", { className: "bar" }, fill);
    const meta = el("p", { className: "diagram-loading-meta" });
    const tick = () => {
      const started = run.startedAt ?? Date.now();
      const elapsedS = Math.max(0, Math.floor((Date.now() - started) / 1000));
      const pct = Math.min(94, Math.max(8, Math.round((elapsedS / EST_NOTE_SECS) * 90) + 6));
      fill.style.width = `${pct}%`;
      const remain = EST_NOTE_SECS - elapsedS;
      meta.textContent = formatProgressMeta(elapsedS, remain);
    };
    tick();
    runningTimer = window.setInterval(() => {
      if (!pane.isConnected || !noteRuns.get(id)?.running) {
        stopRunningTimer();
        return;
      }
      tick();
    }, 1000);

    const body = el(
      "div",
      { className: "note-form process-loading-form" },
      el(
        "div",
        { className: "ai-loading-stage", role: "status", ariaLive: "polite" },
        el("div", { className: "diagram-spinner", ariaHidden: "true" }),
        el("p", { className: "diagram-loading-title", textContent: "Đang tạo biên bản cuộc họp…" }),
        el("p", {
          className: "diagram-loading-sub",
          textContent: `Đang chờ ${PROVIDER_NAME[run.provider]}. Bạn có thể chuyển sang tab khác. Biên bản sẽ tự lưu khi xong.`,
        }),
        el("div", { className: "diagram-loading-bar" }, bar),
        meta,
        run.previousNote
          ? el("button", {
              className: "link",
              textContent: "Xem lại bản nháp cũ trong lúc chờ",
              onclick: () => showNote(run.previousNote!),
            })
          : null,
      ),
    );
    scroll.replaceChildren(body);
  }

  function showForm(
    failure = "",
    previousNote?: Note,
    selectedProfileId?: string,
    selectedUseContext?: boolean,
    suggestedModel?: { provider: Provider; model: string },
  ) {
    stopRunningTimer();
    scroll.classList.remove("process-loading-scroll");
    head.replaceChildren(el("div", { className: "reader-head-top" }, el("h2", { textContent: name })));
    const body = el("div", { className: "note-form task-setup" }, el("p", {
      className: "hint",
      role: "status",
      textContent: "Đang tải cấu hình biên bản…",
    }));
    scroll.replaceChildren(body);
    Promise.all([
      invoke<AiView>("ai_settings"),
      invoke<ProfilesConfig>("summary_profiles").catch(
        (): ProfilesConfig => ({ enabled: true, activeId: "ba-open-kit", custom: [] }),
      ),
      invoke<MeetingContextView>("get_meeting_context", { id }).catch(
        (): MeetingContextView => ({
          notes: "",
          attachments: [],
          maxFileBytes: 15 * 1024 * 1024,
          maxTotalBytes: 40 * 1024 * 1024,
          acceptedExtensions: ["png", "jpg", "jpeg", "pdf", "txt", "md"],
        }),
      ),
    ])
      .then(([ai, profiles, ctx]) =>
        drawForm(body, ai, profiles, ctx, failure, previousNote, selectedProfileId, selectedUseContext, suggestedModel),
      )
      .catch((e) => body.replaceChildren(
        el("p", { className: "problem problem-text", role: "alert", textContent: `Không tải được cấu hình biên bản: ${e}` }),
        el("button", {
          className: "btn-ghost",
          textContent: "Thử lại",
          onclick: () => showForm(failure, previousNote, selectedProfileId, selectedUseContext, suggestedModel),
        }),
      ));
  }

  function drawForm(
    body: HTMLElement,
    ai: AiView,
    profiles: ProfilesConfig,
    ctx: MeetingContextView,
    failure: string,
    previousNote?: Note,
    selectedProfileId?: string,
    selectedUseContext?: boolean,
    suggestedModel?: { provider: Provider; model: string },
  ) {
    const usable = PROVIDERS.filter((p) => ai.keys[p]);
    if (usable.length === 0) {
      body.replaceChildren(
        el("h3", { textContent: "Thêm API key để tạo biên bản" }),
        el("p", {
          className: "hint",
          textContent: "Vào Cấu hình → Tài khoản AI để thêm key Claude, ChatGPT hoặc Gemini.",
        }),
        el("button", { className: "add", textContent: "Mở Cấu hình", onclick: links.openSettings }),
      );
      return;
    }
    const initial = usable.includes(ai.defaultProvider) ? ai.defaultProvider : usable[0];
    const select = el(
      "select",
      { className: "field" },
      ...usable.map((p) =>
        el("option", { value: p, selected: p === initial, textContent: `${PROVIDER_NAME[p]} (${ai.models[p]})` }),
      ),
    );
    const defaultProfile = selectedProfileId ?? previousNote?.profileId ?? (profiles.enabled ? profiles.activeId : "__disabled__");
    const profileOptions: { value: string; label: string }[] = [
      { value: "ba-open-kit", label: "BA (Mặc định)" },
      ...profiles.custom.map((p) => ({ value: p.id, label: p.name })),
      { value: "__disabled__", label: "Không dùng bố cục có sẵn" },
    ];
    const validProfile = profileOptions.some((o) => o.value === defaultProfile)
      ? defaultProfile
      : "ba-open-kit";
    const profileSelect = el(
      "select",
      { className: "field" },
      ...profileOptions.map((o) =>
        el("option", { value: o.value, selected: o.value === validProfile, textContent: o.label }),
      ),
    );
    const ctxInfo = describeContext(ctx);
    const useCtxBox = el("input", {
      type: "checkbox",
      checked: selectedUseContext ?? ctxInfo.hasAny,
      disabled: !ctxInfo.hasAny,
    }) as HTMLInputElement;
    const start = el("button", { className: "btn-primary", textContent: "Tạo biên bản" });
    start.onclick = () => {
      const provider = select.value as Provider;
      const profileId = profileSelect.value;
      const useContext = useCtxBox.checked && ctxInfo.hasAny;
      void startSummaryRun(id, provider, profileId, useContext, ai, previousNote);
    };
    const switchStatus = el("p", { className: "problem problem-text", role: "alert", hidden: true });
    const switchBtn =
      suggestedModel
        ? el("button", {
            className: "btn-ghost",
            textContent: `Chọn ${suggestedModel.model}`,
            onclick: async () => {
              switchBtn!.disabled = true;
              const nextModels = { ...ai.models, [suggestedModel.provider]: suggestedModel.model };
              switchStatus.hidden = true;
              try {
                await invoke("save_ai_settings", {
                  settings: {
                    defaultProvider: ai.defaultProvider,
                    models: nextModels,
                    summaryStyle: ai.summaryStyle ?? "workEmail",
                    autoFallback: ai.autoFallback ?? true,
                  },
                });
                showForm("", previousNote, profileSelect.value, useCtxBox.checked);
              } catch (e) {
                switchStatus.textContent = `Chưa lưu được model: ${e}`;
                switchStatus.hidden = false;
                switchBtn!.disabled = false;
              }
            },
          })
        : null;

    const hasCustomProfiles = profiles.custom.length > 0;
    const formChildren: (HTMLElement | null)[] = [
      el("h3", { textContent: "Tạo biên bản" }),
      failure ? el("p", { className: "problem problem-text", textContent: failure }) : null,
      switchBtn ? el("div", { className: "actions wrap" }, switchBtn) : null,
      switchBtn ? switchStatus : null,
      el("label", {}, "Nhà cung cấp AI", select),
      hasCustomProfiles ? el("label", {}, "Bố cục biên bản", profileSelect) : null,
      ctxInfo.hasAny
        ? el(
            "div",
            { className: "context-summary-box" },
            el(
              "label",
              { className: "hw-filter-toggle" },
              useCtxBox,
              el("span", { textContent: "Dùng tài liệu kèm" }),
            ),
            el("span", { className: "style-desc", textContent: ctxInfo.label }),
            el("button", {
              className: "link",
              textContent: "Xem tài liệu kèm",
              onclick: links.openContext,
            }),
          )
        : null,
      el(
        "div",
        { className: "actions wrap task-actions" },
        start,
        previousNote
          ? el("button", {
              className: "link",
              textContent: "Quay lại bản nháp đã lưu",
              onclick: () => showNote(previousNote),
            })
          : null,
      ),
    ];
    body.replaceChildren(...formChildren.filter((n): n is HTMLElement => n !== null));
  }

  let savedPage = "";
  let timer: number | undefined;
  let templates: MeetingTemplates = { excel: null, docx: null };
  const status = el("span", { className: "note-status" });
  const setStatus = (msg: string, bad = false) => {
    status.textContent = msg;
    status.className = bad ? "note-status status-bad" : "note-status";
  };

  async function save(note: Note) {
    clearTimeout(timer);
    try {
      savedPage = await invoke<string>("save_note", { id, draft: note, html: `<!doctype html><html lang="vi"><meta charset="utf-8"><body>${emailHtml(note)}</body></html>` });
      setStatus("Đã lưu nháp");
    } catch (e) {
      setStatus(String(e), true);
    }
  }

  function showNote(note: Note, autoSyncGlossary = false) {
    scroll.classList.remove("process-loading-scroll");
    let showEmailIntro =
      htmlToText(note.greeting, false).trim().length > 0 ||
      htmlToText(note.intro, false).trim().length > 0;
    let focusDiscussionIndex: number | null = null;
    const saveSoon = () => {
      setStatus("");
      clearTimeout(timer);
      timer = window.setTimeout(() => save(note), SAVE_DELAY_MS);
    };
    const changed = () => {
      save(note);
      draw();
    };
    const syncGlossary = async () => {
      try {
        const res = await invoke<GlossarySyncResult>("sync_note_glossary", { draft: note });
        if (!pane.isConnected) return;
        if (res.replacements > 0) {
          note.greeting = res.draft.greeting ?? note.greeting;
          note.intro = res.draft.intro ?? note.intro;
          note.discussion = res.draft.discussion ?? note.discussion;
          note.rows = res.draft.rows ?? note.rows;
          note.actions = res.draft.actions ?? note.actions;
          note.pending = res.draft.pending ?? note.pending;
          await save(note);
          draw();
          const detail =
            res.discussionReplacements > 0
              ? `Đã đồng bộ ${res.replacements} từ vựng (${res.discussionReplacements} trong ${labelsForProfile(note.profileId).discussion}).`
              : `Đã đồng bộ ${res.replacements} từ vựng trong biên bản.`;
          setStatus(detail);
        }
      } catch (e) {
        console.warn("Không đồng bộ được Từ vựng riêng:", e);
      }
    };
    invoke<MeetingTemplates>("meeting_templates")
      .then((t) => {
        templates = t;
        draw();
      })
      .catch(() => {});

    const exportRows = () =>
      note.rows.map((r) => ({
        title: htmlToText(r.title),
        agreed: htmlToText(r.agreed),
        note: htmlToText(r.note),
        fields: r.fields ?? {},
      }));

    const exportExcel = async () => {
      try {
        await save(note);
        const safeName = name.replace(/[/:\\]/g, "-").trim() || "bien-ban-hop";
        const path = await saveDialog({
          defaultPath: `${safeName}.xlsx`,
          filters: [{ name: "Excel", extensions: ["xlsx"] }],
        });
        if (!path) return;
        const rows = exportRows();
        const saved = await invoke<string>("export_note_excel", { rows, path });
        const left = note.pending.length;
        setStatus(
          left
            ? `Đã xuất Excel (${rows.length} mục đã chốt; ${left} mục cần xác nhận không xuất).`
            : `Đã xuất Excel (${rows.length} mục).`,
        );
        revealItemInDir(saved).catch(() => {});
      } catch (e) {
        setStatus(`Xuất Excel thất bại: ${e}`, true);
      }
    };

    const exportWord = async () => {
      try {
        await save(note);
        const safeName = name.replace(/[/:\\]/g, "-").trim() || "bien-ban-hop";
        const path = await saveDialog({
          defaultPath: `${safeName}.docx`,
          filters: [{ name: "Word", extensions: ["docx"] }],
        });
        if (!path) return;
        const rows = exportRows();
        const saved = await invoke<string>("export_note_docx", {
          title: name,
          greeting: htmlToText(note.greeting),
          intro: htmlToText(note.intro),
          rows,
          path,
        });
        const left = note.pending.length;
        setStatus(
          left
            ? `Đã xuất Word (${rows.length} mục đã chốt; ${left} mục cần xác nhận không xuất).`
            : `Đã xuất Word (${rows.length} mục).`,
        );
        revealItemInDir(saved).catch(() => {});
      } catch (e) {
        setStatus(`Xuất Word thất bại: ${e}`, true);
      }
    };

    const exportGoodnotesPdf = () => {
      const overlay = el("div", {
        className: "gn-modal-backdrop",
        onclick: (ev: MouseEvent) => {
          if (ev.target === overlay) overlay.remove();
        },
      });

      const TEMPLATES: {
        id: string;
        name: string;
        sub: string;
        desc: string;
        svg: string;
      }[] = [
        {
          id: "cornell",
          name: "Cornell Notes",
          sub: "Học / Workshop",
          desc: "Cột trái ghi từ khoá & câu hỏi (Cues), cột phải nội dung chi tiết có dòng kẻ, đáy trang là tóm tắt & Action Items.",
          svg: `<svg viewBox="0 0 80 104" xmlns="http://www.w3.org/2000/svg"><rect width="80" height="104" rx="4" fill="#fff" stroke="#cbd5e1"/><rect x="8" y="8" width="64" height="7" rx="1.5" fill="#e2e8f0"/><line x1="8" y1="20" x2="72" y2="20" stroke="#64748b" stroke-width="1"/><line x1="28" y1="20" x2="28" y2="76" stroke="#94a3b8" stroke-width="1"/><line x1="8" y1="76" x2="72" y2="76" stroke="#94a3b8" stroke-width="1"/><rect x="11" y="25" width="13" height="3" rx="1" fill="#1e3a5f"/><rect x="11" y="34" width="11" height="3" rx="1" fill="#1e3a5f"/><rect x="11" y="45" width="12" height="3" rx="1" fill="#c2410c"/><line x1="32" y1="27" x2="69" y2="27" stroke="#cbd5e1" stroke-width="2"/><line x1="32" y1="34" x2="65" y2="34" stroke="#cbd5e1" stroke-width="2"/><line x1="32" y1="41" x2="68" y2="41" stroke="#cbd5e1" stroke-width="2"/><line x1="32" y1="48" x2="60" y2="48" stroke="#cbd5e1" stroke-width="2"/><line x1="32" y1="55" x2="66" y2="55" stroke="#e2e8f0" stroke-width="1.5"/><line x1="32" y1="62" x2="66" y2="62" stroke="#e2e8f0" stroke-width="1.5"/><rect x="11" y="81" width="46" height="3" rx="1" fill="#2f5d46"/><line x1="11" y1="89" x2="68" y2="89" stroke="#cbd5e1" stroke-width="1.8"/><line x1="11" y1="95" x2="55" y2="95" stroke="#cbd5e1" stroke-width="1.8"/></svg>`,
        },
        {
          id: "meeting_notes",
          name: "Meeting Notes",
          sub: "Cuộc họp",
          desc: "Khung trên chia 2 cột Agenda & Action Items có ô tick, phần dưới là vùng Notes rộng có dòng kẻ cho các quyết định.",
          svg: `<svg viewBox="0 0 80 104" xmlns="http://www.w3.org/2000/svg"><rect width="80" height="104" rx="4" fill="#fff" stroke="#cbd5e1"/><rect x="7" y="7" width="66" height="10" rx="2" fill="#e2e8f0"/><rect x="7" y="21" width="31" height="26" rx="2" fill="#f8fafc" stroke="#cbd5e1"/><rect x="42" y="21" width="31" height="26" rx="2" fill="#f8fafc" stroke="#cbd5e1"/><line x1="11" y1="28" x2="34" y2="28" stroke="#94a3b8" stroke-width="1.8"/><line x1="11" y1="34" x2="31" y2="34" stroke="#cbd5e1" stroke-width="1.5"/><line x1="11" y1="40" x2="33" y2="40" stroke="#cbd5e1" stroke-width="1.5"/><rect x="46" y="26" width="3" height="3" fill="#2f5d46"/><line x1="52" y1="28" x2="69" y2="28" stroke="#94a3b8" stroke-width="1.5"/><rect x="46" y="33" width="3" height="3" fill="#2f5d46"/><line x1="52" y1="35" x2="67" y2="35" stroke="#cbd5e1" stroke-width="1.5"/><rect x="7" y="51" width="66" height="46" rx="2" fill="#fff" stroke="#cbd5e1"/><line x1="11" y1="60" x2="69" y2="60" stroke="#cbd5e1" stroke-width="2"/><line x1="11" y1="68" x2="64" y2="68" stroke="#e2e8f0" stroke-width="1.5"/><line x1="11" y1="76" x2="68" y2="76" stroke="#e2e8f0" stroke-width="1.5"/><line x1="11" y1="84" x2="62" y2="84" stroke="#e2e8f0" stroke-width="1.5"/></svg>`,
        },
        {
          id: "product_planning",
          name: "Product Plan",
          sub: "Giấy kem ấm",
          desc: "Nền giấy kem dịu mắt: mô tả & giả định bên trái, danh sách Checklist có vòng tròn tick bên phải, ghi chú ở đáy.",
          svg: `<svg viewBox="0 0 80 104" xmlns="http://www.w3.org/2000/svg"><rect width="80" height="104" rx="4" fill="#fbf8ee" stroke="#cbd5e1"/><rect x="14" y="8" width="52" height="6" rx="1.5" fill="#1f2937"/><rect x="7" y="19" width="36" height="22" fill="#fff" fill-opacity="0.6" stroke="#6b7280"/><rect x="7" y="44" width="36" height="18" fill="#fff" fill-opacity="0.6" stroke="#6b7280"/><rect x="46" y="19" width="27" height="43" fill="#fff" fill-opacity="0.6" stroke="#6b7280"/><circle cx="51" cy="27" r="2" fill="none" stroke="#6b7280"/><line x1="56" y1="27" x2="69" y2="27" stroke="#9ca3af" stroke-width="1.5"/><circle cx="51" cy="35" r="2" fill="none" stroke="#6b7280"/><line x1="56" y1="35" x2="69" y2="35" stroke="#9ca3af" stroke-width="1.5"/><circle cx="51" cy="43" r="2" fill="none" stroke="#6b7280"/><line x1="56" y1="43" x2="69" y2="43" stroke="#9ca3af" stroke-width="1.5"/><rect x="7" y="66" width="66" height="30" fill="#fff" fill-opacity="0.55" stroke="#6b7280"/><line x1="11" y1="75" x2="68" y2="75" stroke="#d6d0be" stroke-width="1.5"/><line x1="11" y1="83" x2="65" y2="83" stroke="#d6d0be" stroke-width="1.5"/></svg>`,
        },
        {
          id: "dot_grid",
          name: "Dot Grid",
          sub: "Giấy chấm bi",
          desc: "Nền chấm bi 5mm thoáng mắt — hợp vẽ mindmap, phác thảo ý tưởng và ghi chú tự do bằng Apple Pencil.",
          svg: `<svg viewBox="0 0 80 104" xmlns="http://www.w3.org/2000/svg"><defs><pattern id="gn-p-dot" width="8" height="8" patternUnits="userSpaceOnUse"><circle cx="4" cy="4" r="0.9" fill="#94a3b8"/></pattern></defs><rect width="80" height="104" rx="4" fill="#fff" stroke="#cbd5e1"/><rect x="4" y="4" width="72" height="96" fill="url(#gn-p-dot)"/><rect x="10" y="10" width="60" height="9" rx="2" fill="#fff" stroke="#94a3b8"/><rect x="10" y="25" width="60" height="32" rx="3" fill="#fff" fill-opacity="0.9" stroke="#cbd5e1"/><line x1="15" y1="34" x2="64" y2="34" stroke="#64748b" stroke-width="1.8"/><line x1="15" y1="42" x2="58" y2="42" stroke="#cbd5e1" stroke-width="1.5"/><line x1="15" y1="49" x2="62" y2="49" stroke="#cbd5e1" stroke-width="1.5"/></svg>`,
        },
        {
          id: "graph_paper",
          name: "Graph Paper",
          sub: "Ô ly xanh",
          desc: "Giấy ô ly kỹ thuật nền xanh nhạt — chuẩn để vẽ sơ đồ kiến trúc, flowchart và ghi chú kỹ thuật.",
          svg: `<svg viewBox="0 0 80 104" xmlns="http://www.w3.org/2000/svg"><defs><pattern id="gn-p-grid" width="8" height="8" patternUnits="userSpaceOnUse"><path d="M 8 0 L 0 0 0 8" fill="none" stroke="#7ba7cc" stroke-width="0.6"/></pattern></defs><rect width="80" height="104" rx="4" fill="#f4f9fd" stroke="#4a80b4"/><rect x="4" y="4" width="72" height="96" fill="url(#gn-p-grid)"/><rect x="10" y="10" width="60" height="9" rx="2" fill="#fff" stroke="#4a80b4"/><rect x="18" y="28" width="44" height="12" rx="2" fill="#fff" stroke="#1e3a5f"/><line x1="40" y1="40" x2="40" y2="50" stroke="#334155" stroke-width="1.2"/><rect x="18" y="50" width="44" height="12" rx="2" fill="#fff" stroke="#1e3a5f"/></svg>`,
        },
      ];

      let selectedTemplate = "cornell";
      const templateDesc = el("p", {
        className: "gn-tpl-desc",
        textContent: TEMPLATES[0].desc,
      });
      const cardButtons: HTMLButtonElement[] = [];
      const templateGrid = el(
        "div",
        { className: "gn-tpl-grid", role: "radiogroup", ariaLabel: "Chọn mẫu giấy Goodnotes" },
        ...TEMPLATES.map((tpl) => {
          const thumb = el("div", { className: "gn-tpl-thumb" });
          thumb.innerHTML = tpl.svg;
          const btn = el(
            "button",
            {
              type: "button",
              className: `gn-tpl-card${tpl.id === selectedTemplate ? " active" : ""}`,
              onclick: () => {
                selectedTemplate = tpl.id;
                templateDesc.textContent = tpl.desc;
                cardButtons.forEach((b, i) => b.classList.toggle("active", TEMPLATES[i].id === selectedTemplate));
              },
            },
            thumb,
            el("span", { className: "gn-tpl-name", textContent: tpl.name }),
            el("span", { className: "gn-tpl-sub", textContent: tpl.sub }),
          ) as HTMLButtonElement;
          cardButtons.push(btn);
          return btn;
        }),
      );

      const sizeSel = el(
        "select",
        { className: "gn-select" },
        el("option", { value: "a4", textContent: "A4 (210 × 297 mm)" }),
        el("option", { value: "ipad_11", textContent: 'iPad 11" (167 × 239 mm)' }),
        el("option", { value: "ipad_13", textContent: 'iPad 13" (206 × 275 mm)' }),
        el("option", { value: "a5", textContent: "A5 (148 × 210 mm)" }),
        el("option", { value: "letter", textContent: "US Letter (216 × 279 mm)" }),
      ) as HTMLSelectElement;
      const orientSel = el(
        "select",
        { className: "gn-select" },
        el("option", { value: "portrait", textContent: "Dọc (Portrait)" }),
        el("option", { value: "landscape", textContent: "Ngang (Landscape)" }),
      ) as HTMLSelectElement;
      const diagBgSel = el(
        "select",
        { className: "gn-select" },
        el("option", { value: "dot_grid", textContent: "Nền Dot Grid (chấm bi)" }),
        el("option", { value: "graph_paper", textContent: "Nền Graph Paper (ô ly xanh)" }),
      ) as HTMLSelectElement;
      const includeDiagChk = el("input", { type: "checkbox", checked: true }) as HTMLInputElement;
      const includeImgsChk = el("input", { type: "checkbox", checked: true }) as HTMLInputElement;
      const syncIcloudChk = el("input", { type: "checkbox", checked: true }) as HTMLInputElement;
      const blankChk = el("input", { type: "checkbox", checked: false }) as HTMLInputElement;

      const field = (label: string, control: HTMLElement) =>
        el("label", { className: "gn-field" }, el("span", { textContent: label }), control);

      const modal = el(
        "div",
        { className: "gn-modal gn-modal-wide" },
        el("h3", { textContent: "Xuất PDF cho Goodnotes" }),
        el("div", { className: "gn-field" }, el("span", { textContent: "Chọn mẫu giấy" }), templateGrid),
        templateDesc,
        el("div", { className: "gn-row-2" }, field("Khổ giấy", sizeSel), field("Hướng giấy", orientSel)),
        el("label", { className: "gn-check" }, includeDiagChk, el("span", { textContent: "Thêm trang sơ đồ vector (nếu đã vẽ sơ đồ)" })),
        field("Nền trang sơ đồ", diagBgSel),
        el("label", { className: "gn-check" }, includeImgsChk, el("span", { textContent: "Đính kèm ảnh slide từ tab Ngữ cảnh (tự chèn ngay dưới mục liên quan)" })),
        el("label", { className: "gn-check" }, syncIcloudChk, el("span", { textContent: "Đồng bộ bản sao vào iCloud Drive (Goodnotes-Import) để mở trên iPad" })),
        el("label", { className: "gn-check" }, blankChk, el("span", { textContent: "Chỉ xuất template rỗng (để lưu vào Goodnotes Notebook Templates)" })),
        el(
          "div",
          { className: "gn-modal-actions" },
          el("button", { className: "btn-ghost", textContent: "Huỷ", onclick: () => overlay.remove() }),
          el("button", {
            className: "btn-primary",
            textContent: "Chọn nơi lưu PDF...",
            onclick: async () => {
              try {
                await save(note);
                const safeName = name.replace(/[/:\\]/g, "-").trim() || "goodnotes";
                const suffix = blankChk.checked ? `template_${selectedTemplate}` : `${safeName}_${selectedTemplate}`;
                const path = await saveDialog({
                  defaultPath: `${suffix}_${sizeSel.value}.pdf`,
                  filters: [{ name: "PDF", extensions: ["pdf"] }],
                });
                if (!path) return;
                overlay.remove();
                setStatus("Đang xuất PDF Goodnotes...");
                const saved = await invoke<{ pdfPath: string; icloudPath: string | null }>("export_goodnotes_pdf", {
                  id: blankChk.checked ? null : id,
                  options: {
                    title: name,
                    template: selectedTemplate,
                    pageSize: sizeSel.value,
                    orientation: orientSel.value,
                    includeDiagram: includeDiagChk.checked,
                    diagramTemplate: diagBgSel.value,
                    blankTemplate: blankChk.checked,
                    includeContextImages: includeImgsChk.checked,
                    syncToIcloud: syncIcloudChk.checked,
                  },
                  path,
                });
                setStatus(
                  saved.icloudPath
                    ? `Đã xuất PDF Goodnotes & đồng bộ sang iCloud Drive (Goodnotes-Import).`
                    : `Đã xuất PDF Goodnotes (${selectedTemplate}, ${sizeSel.value.toUpperCase()}).`,
                );
                revealItemInDir(saved.pdfPath).catch(() => {});
              } catch (e) {
                overlay.remove();
                setStatus(`Xuất PDF Goodnotes thất bại: ${e}`, true);
              }
            },
          }),
        ),
      );
      overlay.appendChild(modal);
      document.body.appendChild(overlay);
    };

    const exportMarkdown = async () => {
      try {
        await save(note);
        const safeName = name.replace(/[/:\\]/g, "-").trim() || "bien-ban-hop";
        const path = await saveDialog({
          defaultPath: `${safeName}.md`,
          filters: [{ name: "Markdown", extensions: ["md"] }],
        });
        if (!path) return;
        const lines: string[] = [`# ${name}`, ""];
        const introText = htmlToText(note.intro).trim();
        if (introText) lines.push(introText, "");
        const disc = note.discussion ?? [];
        if (disc.length) {
          lines.push("## Thảo luận chính", ...disc.map((d) => `- ${htmlToText(d)}`), "");
        }
        if (note.rows.length) {
          lines.push("## Nội dung thống nhất", "");
          note.rows.forEach((r, idx) => {
            lines.push(`### ${idx + 1}. ${htmlToText(r.title)}`, htmlToText(r.agreed));
            const sub = htmlToText(r.note).trim();
            if (sub) lines.push(`> Ghi chú: ${sub}`);
            lines.push("");
          });
        }
        const acts = note.actions ?? [];
        if (acts.length) {
          lines.push(
            "## Action Items",
            ...acts.map((a) => `- [ ] ${a.task}${a.owner ? ` (@${a.owner})` : ""}${a.deadline ? ` — ${a.deadline}` : ""}`),
            "",
          );
        }
        if (note.pending.length) {
          lines.push(
            "## Điểm chờ xác nhận",
            ...note.pending.map((p) => `- **${htmlToText(p.row.title)}:** ${p.reason}`),
            "",
          );
        }
        const saved = await invoke<string>("export_note_markdown", { content: lines.join("\n"), path });
        setStatus("Đã xuất Markdown (.md).");
        revealItemInDir(saved).catch(() => {});
      } catch (e) {
        setStatus(`Xuất Markdown thất bại: ${e}`, true);
      }
    };

    ensureMenuDismissListeners();
    const exportMenu = el(
      "details",
      { className: "more-menu note-export-menu" },
      el(
        "summary",
        { className: "btn-ghost note-export-trigger", title: "Xuất biên bản", ariaLabel: "Xuất biên bản" },
        icon("fileText", 16),
        el("span", { textContent: "Xuất" }),
        icon("chevronDown", 14),
      ),
      el(
        "div",
        { className: "more-menu-panel" },
        el("button", {
          className: "more-menu-item note-export-item",
          title: "Xuất Excel",
          onclick: (event: MouseEvent) => {
            (event.currentTarget as HTMLElement).closest("details")!.open = false;
            void exportExcel();
          },
        }, icon("table", 16), el("span", { textContent: "Excel (.xlsx)" })),
        el("button", {
          className: "more-menu-item note-export-item",
          title: "Xuất Word",
          onclick: (event: MouseEvent) => {
            (event.currentTarget as HTMLElement).closest("details")!.open = false;
            void exportWord();
          },
        }, icon("fileText", 16), el("span", { textContent: "Word (.docx)" })),
        el("button", {
          className: "more-menu-item note-export-item",
          title: "Xuất PDF mẫu giấy Goodnotes",
          onclick: (event: MouseEvent) => {
            (event.currentTarget as HTMLElement).closest("details")!.open = false;
            exportGoodnotesPdf();
          },
        }, icon("fileText", 16), el("span", { textContent: "Goodnotes PDF..." })),
        el("button", {
          className: "more-menu-item note-export-item",
          title: "Xuất Markdown (.md)",
          onclick: (event: MouseEvent) => {
            (event.currentTarget as HTMLElement).closest("details")!.open = false;
            void exportMarkdown();
          },
        }, icon("fileText", 16), el("span", { textContent: "Markdown (.md)" })),
      ),
    );

    head.replaceChildren(
      el("div", { className: "reader-head-top note-header-top" }, el("h2", { textContent: name }), status),
      el(
        "div",
        { className: "reader-actions" },
        el(
          "button",
          {
            className: "btn-primary",
            title: "Tạo lại biên bản",
            onclick: () => showForm("", note),
          },
          icon("summary", 16),
          el("span", { textContent: "Tạo lại biên bản" }),
        ),
        exportMenu,
        el(
          "button",
          {
            className: "btn-ghost",
            title: "Mở thư mục",
            onclick: async () => {
              await save(note);
              if (savedPage) revealItemInDir(savedPage);
            },
          },
          icon("folder", 16),
          el("span", { textContent: "Mở thư mục" }),
        ),
      ),
    );

    const reviewBits = (row: Row) => [
      ...row.evidence.map((e) =>
        el(
          "div",
          { className: "evidence" },
          el(
            "button",
            { className: "time", title: "Nghe lại từ đoạn này", onclick: () => play(e.seconds) },
            icon("playSm", 14),
            el("span", { textContent: e.time }),
          ),
          el("span", { textContent: `“${e.quote}”` }),
        ),
      ),
      row.uncertain.length
        ? el("div", { className: "check", textContent: `Kiểm tra lại: ${row.uncertain.join(", ")}` })
        : "",
    ];

    function draw() {
      const top = scroll.scrollTop;
      const labels = labelsForProfile(note.profileId);
      const tbody = el("tbody");
      note.rows.forEach((row, index) => {
        tbody.append(
          el(
            "tr",
            {},
            el("td", { className: "num", textContent: String(index + 1) }),
            el("td", {}, editable(row.title, "cell", labels.title, (h) => { row.title = h; saveSoon(); })),
            el("td", {}, editable(row.agreed, "cell", labels.detail, (h) => { row.agreed = h; saveSoon(); })),
            el("td", {}, editable(row.note, "cell", labels.note, (h) => { row.note = h; saveSoon(); })),
          ),
          el(
            "tr",
            { className: "review" },
            el(
              "td",
              { colSpan: 4 },
              ...reviewBits(row),
              el(
                "div",
                { className: "row-actions" },
                el("button", {
                  textContent: `Chuyển sang ${labels.pending}`,
                  onclick: () => {
                    note.rows.splice(index, 1);
                    note.pending.push({ row, reason: "Bạn đã chuyển mục này xuống" });
                    changed();
                  },
                }),
                el("button", {
                  textContent: "Xoá dòng",
                  onclick: () => {
                    note.rows.splice(index, 1);
                    changed();
                  },
                }),
              ),
            ),
          ),
        );
      });
      const pending = note.pending.map((item, index) =>
        el(
          "div",
          { className: "pending-item" },
          el("b", { innerHTML: cleanHtml(item.row.title) }),
          el("div", { className: "why", textContent: item.reason }),
          el("div", { className: "body", innerHTML: cleanHtml(item.row.agreed) }),
          ...reviewBits(item.row),
          el(
            "div",
            { className: "row-actions" },
            el("button", {
              className: "link",
              textContent: "Chuyển vào bảng",
              onclick: () => {
                note.pending.splice(index, 1);
                note.rows.push(item.row);
                changed();
              },
            }),
            el("button", {
              textContent: "Bỏ mục này",
              onclick: () => {
                note.pending.splice(index, 1);
                changed();
              },
            }),
          ),
        ),
      );
      const discussionItems = note.discussion ?? [];
      const discussionBlock = discussionItems.length
        ? el(
            "section",
            { className: "meeting-summary" },
            el(
              "div",
              { className: "meeting-summary-head" },
              el("h3", { textContent: labels.discussion }),
              el(
                "div",
                { className: "meeting-summary-actions" },
                el("button", {
                  className: "link",
                  textContent: "Từ vựng riêng",
                  title: "Mở Từ vựng riêng",
                  onclick: links.openGlossary,
                }),
                el("button", {
                  className: "link",
                  textContent: "Thêm ý",
                  onclick: () => {
                    note.discussion = [...(note.discussion ?? []), ""];
                    focusDiscussionIndex = note.discussion.length - 1;
                    changed();
                  },
                }),
              ),
            ),
            el(
              "ul",
              { className: "discussion-list" },
              ...discussionItems.map((item, idx) => {
                const field = editablePlain(
                  item,
                  "discussion-text",
                  `${labels.discussion} ${idx + 1}`,
                  (val) => {
                    if (!note.discussion) note.discussion = [];
                    note.discussion[idx] = val;
                    saveSoon();
                  },
                );
                if (focusDiscussionIndex === idx) {
                  focusDiscussionIndex = null;
                  queueMicrotask(() => field.focus());
                }
                return el(
                  "li",
                  { className: "discussion-item" },
                  field,
                  el(
                    "button",
                    {
                      className: "icon-btn danger discussion-del",
                      title: "Xoá ý này",
                      ariaLabel: `Xoá ý trao đổi ${idx + 1}`,
                      onclick: () => {
                        note.discussion?.splice(idx, 1);
                        changed();
                      },
                    },
                    icon("trash", 16),
                  ),
                );
              }),
            ),
          )
        : null;

      const actionsBlock = note.actions?.length
        ? el(
            "section",
            { className: "meeting-summary" },
            el("h3", { textContent: `${labels.actions} (${note.actions.length})` }),
            el(
              "div",
              { className: "action-list" },
              ...note.actions.map((a) =>
                el(
                  "div",
                  { className: "action-item" },
                  el("strong", { textContent: a.task }),
                  el(
                    "div",
                    { className: "action-meta" },
                    a.owner ? el("span", { textContent: `Phụ trách: ${a.owner}` }) : null,
                    a.deadline ? el("span", { textContent: `Thời hạn: ${a.deadline}` }) : null,
                    ...(a.missing ?? []).map((m) =>
                      el("span", { className: "missing-tag", textContent: m }),
                    ),
                  ),
                  ...(a.evidence ?? []).map((e) =>
                    el(
                      "div",
                      { className: "evidence" },
                      el(
                        "button",
                        {
                          className: "time",
                          title: "Nghe lại từ đoạn này",
                          onclick: () => play(e.seconds),
                        },
                        icon("playSm", 14),
                        el("span", { textContent: e.time }),
                      ),
                      el("span", { textContent: `“${e.quote}”` }),
                    ),
                  ),
                ),
              ),
            ),
          )
        : null;

      const activeTplParts: string[] = [];
      if (templates.excel) activeTplParts.push(`Excel (${templates.excel})`);
      if (templates.docx) activeTplParts.push(`Word (${templates.docx})`);
      const templateBar = el(
        "div",
        { className: "template-bar" },
        el("span", {
          textContent: templates.enabled && activeTplParts.length
            ? `Đang dùng file mẫu: ${activeTplParts.join(" · ")}`
            : "File mẫu riêng: Đang tắt (dùng bố cục chuẩn)",
        }),
        el("button", {
          className: "link",
          textContent: "Chọn file mẫu (.xlsx / .docx)",
          onclick: async () => {
            try {
              const updated = await pickAndImportTemplate();
              if (!updated) return;
              templates = updated;
              setStatus("Đã bật file mẫu biên bản.");
              draw();
            } catch (e) {
              setStatus(String(e), true);
            }
          },
        }),
        templates.excel
          ? el("button", {
              className: "link danger-link",
              textContent: "Tắt Excel",
              onclick: async () => {
                try {
                  templates = await resetTemplate("excel");
                  setStatus("Đã tắt template Excel.");
                  draw();
                } catch (e) {
                  setStatus(String(e), true);
                }
              },
            })
          : null,
        templates.docx
          ? el("button", {
              className: "link danger-link",
              textContent: "Tắt Word",
              onclick: async () => {
                try {
                  templates = await resetTemplate("docx");
                  setStatus("Đã tắt template Word.");
                  draw();
                } catch (e) {
                  setStatus(String(e), true);
                }
              },
            })
          : null,
      );

      const fallbackBanner =
        note.fallbackFrom && note.usedModel
          ? el("div", {
              className: "diagram-banner warn",
              role: "status",
              textContent: `Đã dùng ${note.usedModel} do ${note.fallbackFrom} đang quá tải.`,
            })
          : null;

      scroll.replaceChildren(
        ...[
          fallbackBanner,
          discussionBlock,
          showEmailIntro
            ? editable(note.greeting, "note-text", "Lời chào", (h) => { note.greeting = h; saveSoon(); })
            : null,
          showEmailIntro
            ? editable(note.intro, "note-text", "Câu mở đầu", (h) => { note.intro = h; saveSoon(); })
            : null,
          el(
            "table",
            { className: "note-table" },
            el(
              "thead",
              {},
              el(
                "tr",
                {},
                el("th", { className: "num", textContent: "#" }),
                el("th", { className: "col-title", textContent: labels.title }),
                el("th", { textContent: labels.detail }),
                el("th", { className: "col-note", textContent: labels.note }),
              ),
            ),
            tbody,
          ),
          el(
            "div",
            { className: "actions wrap" },
            el("button", {
              className: "link",
              textContent: "Thêm dòng",
              onclick: () => {
                note.rows.push({ title: "", agreed: "", note: "", evidence: [], uncertain: [] });
                changed();
              },
            }),
            !discussionItems.length
              ? el("button", {
                  className: "link",
                  textContent: `Thêm ${labels.discussion.toLocaleLowerCase("vi-VN")}`,
                  onclick: () => {
                    note.discussion = [""];
                    focusDiscussionIndex = 0;
                    changed();
                  },
                })
              : null,
            !showEmailIntro
              ? el("button", {
                  className: "link",
                  textContent: "Thêm lời chào email",
                  onclick: () => {
                    showEmailIntro = true;
                    draw();
                  },
                })
              : null,
          ),
          templateBar,
          actionsBlock,
          note.pending.length
            ? el(
                "section",
                { className: "pending" },
                el("h3", { textContent: `${labels.pending} (${note.pending.length})` }),
                ...pending,
              )
            : null,
        ].filter((n): n is HTMLElement => n !== null),
      );
      scroll.scrollTop = top;
    }
    draw();
    if (autoSyncGlossary) {
      void syncGlossary();
    }
  }

  const syncFromRun = () => {
    if (!pane.isConnected) return;
    const run = noteRuns.get(id);
    if (!run) return;
    if (run.running) {
      showRunning(run);
      return;
    }
    if (run.completedNote) {
      const done = run.completedNote;
      noteRuns.delete(id);
      showNote(done);
      setStatus("Đã lưu nháp");
      return;
    }
    if (run.error) {
      const { error, previousNote, profileId, useContext, suggestedModel } = run;
      noteRuns.delete(id);
      showForm(error, previousNote, profileId, useContext, suggestedModel);
    }
  };

  const unsubscribeRun = subscribeNoteJob(id, syncFromRun);
  whenViewRemoved(pane, () => {
    stopRunningTimer();
    unsubscribeRun();
  });

  const existingRun = noteRuns.get(id);
  if (existingRun?.running) {
    showRunning(existingRun);
  } else if (existingRun?.completedNote) {
    const done = existingRun.completedNote;
    noteRuns.delete(id);
    showNote(done);
    setStatus("Đã lưu nháp");
  } else if (existingRun?.error) {
    const { error, previousNote, profileId, useContext, suggestedModel } = existingRun;
    noteRuns.delete(id);
    showForm(error, previousNote, profileId, useContext, suggestedModel);
  } else {
    invoke<Note | null>("load_note", { id })
      .then((saved) => {
        if (noteRuns.get(id)?.running) return;
        if (saved) showNote(saved, true);
        else showForm("", undefined, links.defaultProfileId);
      })
      .catch(() => {
        if (!noteRuns.get(id)?.running) showForm("", undefined, links.defaultProfileId);
      });
  }
  return pane;
}

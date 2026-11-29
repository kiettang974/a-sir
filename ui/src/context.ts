//! Per-recording Meeting Context tab (notes + file attachments) and AI-assisted cleaning preview.

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

import { el, whenViewRemoved } from "./dom";
import { type AiView, progressBar, PROVIDER_NAME, PROVIDERS, type RecordFlowNav, recordFlowTabs } from "./ipc";

export type ContextAttachment = {
  id: string;
  name: string;
  mimeType: string;
  bytes: number;
  storedFile: string;
};

export type MeetingContextView = {
  notes: string;
  attachments: ContextAttachment[];
  maxFileBytes: number;
  maxTotalBytes: number;
  acceptedExtensions: string[];
};

type AddContextFilesView = {
  context: MeetingContextView;
  errors: string[];
};

type AiCleanEdit = {
  line: number;
  time: string;
  original: string;
  suggested: string;
  reason: string;
};

type AiCleanProposal = {
  edits: AiCleanEdit[];
  cleanedText: string;
};

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

export function describeContext(ctx: MeetingContextView): { hasAny: boolean; label: string } {
  const hasNotes = Boolean(ctx.notes.trim());
  const fileCount = ctx.attachments.length;
  const parts: string[] = [];
  if (hasNotes) parts.push("có ghi chú");
  if (fileCount > 0) parts.push(`${fileCount} tệp đính kèm`);
  if (parts.length === 0) return { hasAny: false, label: "Chưa có ghi chú hoặc tệp đính kèm." };
  return { hasAny: true, label: parts.join(" · ") };
}

export function contextTabBody(jobId: number): HTMLElement {
  const host = el("div", { className: "context-pane" });
  let draftNotes: string | undefined;

  const draw = (ctx: MeetingContextView, fileErrors: string[] = [], savedMsg = "") => {
    const notesInput = el("textarea", {
      id: "context-notes",
      className: "field context-notes",
      rows: 7,
      value: draftNotes ?? ctx.notes,
      oninput: () => { draftNotes = notesInput.value; },
      placeholder:
        "Ví dụ: mục tiêu cuộc họp, tên người tham gia hoặc cách viết đúng của thuật ngữ.",
    }) as HTMLTextAreaElement;

    const noteStatus = el("span", {
      className: "provider-status status-inline",
      role: "status",
      textContent: savedMsg,
    });
    const saveNotesBtn = el("button", {
      className: "add",
      textContent: "Lưu ghi chú",
      onclick: async () => {
        saveNotesBtn.disabled = true;
        noteStatus.className = "provider-status status-inline";
        noteStatus.textContent = "Đang lưu…";
        const notes = notesInput.value;
        try {
          const updated = await invoke<MeetingContextView>("save_meeting_context_notes", {
            id: jobId,
            notes,
          });
          if (draftNotes === notes) draftNotes = undefined;
          const focus = host.contains(document.activeElement) || document.activeElement === document.body;
          draw(updated, [], draftNotes === undefined ? "Đã lưu ghi chú." : "Còn thay đổi chưa lưu.");
          if (focus) host.querySelector("textarea")?.focus();
        } catch (e) {
          noteStatus.className = "provider-status status-inline bad";
          noteStatus.textContent = `Chưa lưu được: ${e}`;
          saveNotesBtn.disabled = false;
        }
      },
    });

    const maxTotalMb = Math.round(ctx.maxTotalBytes / (1024 * 1024));
    const usedBytes = ctx.attachments.reduce((sum, a) => sum + a.bytes, 0);

    const addFileBtn = el("button", {
      className: "btn-ghost",
      textContent: "Thêm tệp đính kèm",
      onclick: async () => {
        const picked = await open({
          multiple: true,
          filters: [
            {
              name: "Ảnh & tài liệu (PNG, JPG, PDF, TXT, MD)",
              extensions: ctx.acceptedExtensions,
            },
          ],
        });
        if (!picked) return;
        const paths = Array.isArray(picked) ? picked : [picked];
        if (paths.length === 0) return;
        addFileBtn.disabled = true;
        try {
          const res = await invoke<AddContextFilesView>("add_meeting_context_files", {
            id: jobId,
            paths,
          });
          draw(res.context, res.errors);
        } catch (e) {
          draw(ctx, [String(e)]);
        }
      },
    });

    const fileList =
      ctx.attachments.length === 0
        ? el("p", {
            className: "hint",
            textContent: "Chưa có tệp đính kèm.",
          })
        : el(
            "ul",
            { className: "context-file-list" },
            ...ctx.attachments.map((att) =>
              el(
                "li",
                { className: "context-file-row" },
                el(
                  "div",
                  { className: "context-file-info" },
                  el("strong", { textContent: att.name }),
                  el("span", {
                    className: "context-file-meta",
                    textContent: `${formatBytes(att.bytes)} · ${att.mimeType}`,
                  }),
                ),
                el("button", {
                  className: "link danger-link",
                  textContent: "Gỡ",
                  title: `Gỡ "${att.name}" khỏi bản ghi này (không xoá tệp gốc trên máy)`,
                  onclick: async () => {
                    try {
                      const updated = await invoke<MeetingContextView>(
                        "remove_meeting_context_file",
                        { id: jobId, attachmentId: att.id },
                      );
                      draw(updated);
                    } catch (e) {
                      draw(ctx, [String(e)]);
                    }
                  },
                }),
              ),
            ),
          );

    const errorBox =
      fileErrors.length > 0
        ? el(
            "div",
            { className: "context-errors", role: "alert" },
            ...fileErrors.map((err) => el("p", { className: "problem problem-text", textContent: err })),
          )
        : null;

    host.replaceChildren(
      el(
        "div",
        { className: "context-card" },
        el("h3", {}, el("label", { htmlFor: notesInput.id, textContent: "Ghi chú cuộc họp" })),
        notesInput,
        el("div", { className: "actions wrap" }, saveNotesBtn, noteStatus),
      ),
      el(
        "div",
        { className: "context-card" },
        el(
          "div",
          { className: "hf-head" },
          el("h3", { textContent: "Tệp đính kèm" }),
          addFileBtn,
        ),
        el("p", {
          className: "hint",
          textContent: `PNG, JPG, PDF, TXT, MD. Đã dùng ${formatBytes(usedBytes)} trên ${maxTotalMb} MB.`,
        }),
        errorBox,
        fileList,
      ),
    );
  };

  const load = async () => {
    host.replaceChildren(el("p", { className: "hint", role: "status", textContent: "Đang tải tài liệu kèm…" }));
    try {
      draw(await invoke<MeetingContextView>("get_meeting_context", { id: jobId }));
    } catch (e) {
      host.replaceChildren(
        el("p", { className: "problem problem-text", role: "alert", textContent: `Không tải được tài liệu kèm: ${e}` }),
        el("button", { className: "btn-ghost", textContent: "Thử lại", onclick: load }),
      );
    }
  };
  void load();

  return host;
}

type AiCleanCallbacks = {
  back: () => void;
  openSettings: () => void;
  openContext: () => void;
  openSummary: () => void;
  onSaved: (path: string) => void;
  onPlayAt: (time: string) => void;
  player: HTMLElement;
  flow: RecordFlowNav;
};

type SavedAiClean = {
  edits: AiCleanEdit[];
  savedFileName: string;
  providerName: string;
  usedContext: boolean;
  cleanedText?: string;
};

function replaceCleanedLine(text: string, edit: AiCleanEdit, next: string): string {
  const lines = text.split(/\r?\n/);
  let index = edit.time
    ? lines.findIndex((line) => line.startsWith(`[${edit.time} -->`))
    : -1;
  if (index < 0) index = edit.line - 1;
  if (index < 0 || index >= lines.length) return text;
  const prefix = lines[index].match(/^(\[[^\]]+\]\s*)/)?.[1] ?? "";
  lines[index] = `${prefix}${next}`;
  return lines.join("\n");
}

const savedCleanCache = new Map<number, SavedAiClean>();
const runningCleanJobs = new Set<number>();
const cleanStartedAt = new Map<number, number>();
const cleanEstimatedSecs = new Map<number, number>();
const cleanErrorCache = new Map<number, string>();
const cleanListeners = new Map<number, Set<() => void>>();

function formatCleanEta(elapsedS: number, estS: number): string {
  const remain = Math.max(0, estS - elapsedS);
  if (remain > 0) {
    return `${elapsedS}s · Ước tính còn ~${remain}s`;
  }
  return `${elapsedS}s · Sắp xong…`;
}

function estimateCleanSeconds(charCount: number): number {
  return Math.max(10, Math.min(90, Math.round(charCount / 400) + 8));
}

function subscribeClean(jobId: number, fn: () => void): () => void {
  let set = cleanListeners.get(jobId);
  if (!set) {
    set = new Set();
    cleanListeners.set(jobId, set);
  }
  set.add(fn);
  return () => {
    set?.delete(fn);
    if (set?.size === 0) cleanListeners.delete(jobId);
  };
}

function notifyClean(jobId: number) {
  const set = cleanListeners.get(jobId);
  if (!set) return;
  for (const fn of set) fn();
}

export function getAiCleanButtonState(jobId: number): "idle" | "running" | "ready" | "error" {
  if (runningCleanJobs.has(jobId)) return "running";
  if (savedCleanCache.has(jobId)) return "ready";
  if (cleanErrorCache.has(jobId)) return "error";
  return "idle";
}

export function aiCleanPane(jobId: number, title: string, cb: AiCleanCallbacks): HTMLElement {
  const head = el("header", { className: "reader-head record-head" });
  const scroll = el("div", { className: "note-scroll" });
  const body = el("div", { className: "note-form" });
  scroll.append(body);

  const renderHead = (canRerun = false) => {
    head.replaceChildren(
      el("div", { className: "reader-head-top" }, el("h2", { textContent: title })),
    );
    if (canRerun) head.append(el(
        "div",
        { className: "reader-actions" },
        el("button", {
          className: "btn-ghost",
          textContent: "Làm sạch lại",
          onclick: () => void runAuto(),
        }),
    ));
  };

  const runLocalOnly = async () => {
    cb.onSaved(await invoke<string>("clean_transcript", { id: jobId }));
  };

  const renderSaved = (saved: SavedAiClean) => {
    renderHead(true);
    const diffNodes =
      saved.edits.length === 0
        ? el("p", {
            className: "hint",
            textContent:
              "Không phát hiện thêm lỗi tên riêng hay thuật ngữ nào. Đã lưu bản làm sạch tại máy.",
          })
        : el(
            "div",
            { className: "clean-diff-list" },
            ...saved.edits.map((edit) =>
              el(
                "div",
                { className: "clean-diff-item" },
                el(
                  "div",
                  { className: "clean-diff-head" },
                  el("button", {
                    type: "button",
                    className: "model-badge clean-diff-time",
                    textContent: edit.time ? `${edit.time} · Dòng ${edit.line}` : `Dòng ${edit.line}`,
                    title: edit.time ? `Nghe lại từ ${edit.time}` : "Không có mốc thời gian để phát lại",
                    disabled: !edit.time,
                    onclick: () => { if (edit.time) cb.onPlayAt(edit.time); },
                  }),
                  edit.reason
                    ? el("span", { className: "clean-diff-reason", textContent: edit.reason })
                    : null,
                ),
                el("p", {
                  className: "clean-diff-old clean-diff-replayable",
                  textContent: edit.original,
                  title: edit.time ? `Bấm để nghe lại từ ${edit.time}` : "Không có mốc thời gian để phát lại",
                  role: edit.time ? "button" : undefined,
                  tabIndex: edit.time ? 0 : undefined,
                  onclick: () => { if (edit.time) cb.onPlayAt(edit.time); },
                  onkeydown: (event: KeyboardEvent) => {
                    if (edit.time && (event.key === "Enter" || event.key === " ")) {
                      event.preventDefault();
                      cb.onPlayAt(edit.time);
                    }
                  },
                }),
                (() => {
                  const suggested = el("p", {
                    className: "clean-diff-new clean-diff-editable",
                    textContent: edit.suggested || "(đã loại bỏ)",
                    title: "Bấm để chỉnh sửa câu đã làm sạch",
                    role: "button",
                    tabIndex: 0,
                  });
                  const beginEdit = () => {
                    if (!edit.suggested) return;
                    const input = el("textarea", {
                      className: "field clean-diff-editor",
                      rows: Math.max(2, Math.min(5, Math.ceil(edit.suggested.length / 100))),
                      value: edit.suggested,
                      ariaLabel: `Chỉnh sửa câu tại dòng ${edit.line}`,
                    }) as HTMLTextAreaElement;
                    suggested.replaceWith(input);
                    input.focus();
                    input.setSelectionRange(input.value.length, input.value.length);
                    let saving = false;
                    const save = async () => {
                      if (saving) return;
                      saving = true;
                      const next = input.value.replace(/\s+/g, " ").trim();
                      if (!next || next === edit.suggested || !saved.cleanedText) {
                        renderSaved(saved);
                        return;
                      }
                      const cleanedText = replaceCleanedLine(saved.cleanedText, edit, next);
                      const updated = { ...saved, cleanedText };
                      const { cleanedText: _text, ...meta } = updated;
                      try {
                        const path = await invoke<string>("save_ai_clean", { id: jobId, cleanedText, meta });
                        edit.suggested = next;
                        saved.cleanedText = cleanedText;
                        saved.savedFileName = path.split(/[/\\\\]/).pop() ?? path;
                        savedCleanCache.set(jobId, saved);
                        renderSaved(saved);
                      } catch (e) {
                        input.setCustomValidity(`Không lưu được: ${e}`);
                        input.reportValidity();
                        saving = false;
                      }
                    };
                    input.addEventListener("blur", () => { void save(); }, { once: true });
                    input.addEventListener("keydown", (event) => {
                      if (event.key === "Escape") {
                        event.preventDefault();
                        renderSaved(saved);
                      } else if (event.key === "Enter" && !event.shiftKey) {
                        event.preventDefault();
                        input.blur();
                      }
                    });
                  };
                  suggested.addEventListener("click", beginEdit);
                  suggested.addEventListener("keydown", (event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      beginEdit();
                    }
                  });
                  return suggested;
                })(),
              ),
            ),
          );

    body.replaceChildren(
      el("h3", {
        textContent: `Bản làm sạch đã lưu (${saved.edits.length} đoạn sửa)`,
      }),
      el("p", {
        className: "hint",
        textContent: `${saved.savedFileName} · ${saved.providerName}${saved.usedContext ? " · có dùng tài liệu kèm" : ""}`,
      }),
      diffNodes,
      cb.player,
    );
  };

  let elapsedTimer: number | undefined;
  const stopTimer = () => {
    if (elapsedTimer !== undefined) {
      window.clearInterval(elapsedTimer);
      elapsedTimer = undefined;
    }
  };

  const showError = (heading: string, errText: string) => {
    stopTimer();
    renderHead(false);
    body.replaceChildren(
      el("h3", { textContent: heading }),
      el("p", { className: "problem problem-text", textContent: errText }),
      el(
        "div",
        { className: "actions wrap" },
        el("button", { className: "add", textContent: "Thử lại", onclick: () => void runAuto() }),
        el("button", { className: "link", textContent: "Mở Cấu hình AI", onclick: cb.openSettings }),
      ),
    );
  };

  const renderEmpty = () => {
    stopTimer();
    renderHead(false);
    body.replaceChildren(
      el(
        "div",
        { className: "task-setup" },
        el("h3", { textContent: "Làm sạch bản chép" }),
        el("p", {
          className: "task-intro",
          textContent: "Sửa lỗi nhận dạng, tên riêng và thuật ngữ. A-Sir lưu kết quả thành một bản riêng.",
        }),
        el("p", {
          className: "sending",
          textContent: "Khi có API key, A-Sir gửi bản chép, từ vựng riêng và tài liệu kèm đến nhà cung cấp AI. Khi chưa có key, A-Sir làm sạch tại máy.",
        }),
        el(
          "div",
          { className: "actions wrap task-actions" },
          el("button", {
            className: "btn-primary",
            textContent: "Làm sạch bản chép",
            onclick: () => void runAuto(),
          }),
        ),
      ),
    );
  };

  const renderRunning = () => {
    stopTimer();
    renderHead();
    const startedAt = cleanStartedAt.get(jobId) ?? Date.now();
    if (!cleanStartedAt.has(jobId)) cleanStartedAt.set(jobId, startedAt);
    const estS = cleanEstimatedSecs.get(jobId) ?? 20;

    const barHost = el("div", { className: "diagram-loading-bar" });
    const elapsedLine = el("p", { className: "diagram-loading-meta" });

    const updateProgress = () => {
      const elapsedS = Math.max(0, Math.floor((Date.now() - startedAt) / 1000));
      const pct = Math.min(95, Math.max(4, Math.round((elapsedS / Math.max(1, estS)) * 92)));
      barHost.replaceChildren(progressBar(pct));
      elapsedLine.textContent = formatCleanEta(elapsedS, estS);
    };

    updateProgress();
    body.replaceChildren(
      el(
        "div",
        { className: "ai-loading-stage", role: "status", ariaLive: "polite" },
        el("div", { className: "diagram-spinner", ariaHidden: "true" }),
        el("p", { className: "diagram-loading-title", textContent: "Đang làm sạch văn bản…" }),
        el("p", {
          className: "diagram-loading-sub",
          textContent: "AI đang soát lỗi chính tả và thuật ngữ. Bạn có thể chuyển sang tab khác trong lúc chờ.",
        }),
        barHost,
        elapsedLine,
      ),
    );
    elapsedTimer = window.setInterval(() => {
      if (!runningCleanJobs.has(jobId) || !body.isConnected) {
        stopTimer();
        return;
      }
      updateProgress();
    }, 500);
  };

  const runAuto = async () => {
    if (runningCleanJobs.has(jobId)) {
      renderRunning();
      return;
    }
    runningCleanJobs.add(jobId);
    cleanStartedAt.set(jobId, Date.now());
    cleanErrorCache.delete(jobId);
    if (!cleanEstimatedSecs.has(jobId)) {
      cleanEstimatedSecs.set(jobId, 20);
    }
    notifyClean(jobId);
    renderRunning();

    try {
      const [ai, tr] = await Promise.all([
        invoke<AiView>("ai_settings"),
        invoke<{ text: string }>("read_transcript", { id: jobId }).catch(() => ({ text: "" })),
      ]);
      cleanEstimatedSecs.set(jobId, estimateCleanSeconds(tr.text.length));
      notifyClean(jobId);
      const usable = PROVIDERS.filter((p) => ai.keys[p]);
      if (usable.length === 0) {
        await runLocalOnly();
        return;
      }
      const provider = usable.includes(ai.defaultProvider) ? ai.defaultProvider : usable[0];
      const ctx = await invoke<MeetingContextView>("get_meeting_context", { id: jobId });
      const useContext = describeContext(ctx).hasAny;
      const pName = PROVIDER_NAME[provider];
      const proposal = await invoke<AiCleanProposal>("preview_ai_clean", {
        id: jobId,
        provider,
        useContext,
      });
      const saved: SavedAiClean = {
        edits: proposal.edits,
        savedFileName: "",
        providerName: pName,
        usedContext: useContext,
        cleanedText: proposal.cleanedText,
      };
      const { cleanedText: _text, ...meta } = saved;
      const savedPath = await invoke<string>("save_ai_clean", {
        id: jobId,
        cleanedText: proposal.cleanedText,
        meta,
      });
      saved.savedFileName = savedPath.split(/[/\\]/).pop() ?? savedPath;
      savedCleanCache.set(jobId, saved);
    } catch (e) {
      cleanErrorCache.set(jobId, String(e));
    } finally {
      runningCleanJobs.delete(jobId);
      cleanStartedAt.delete(jobId);
      notifyClean(jobId);
    }
  };

  const syncView = () => {
    if (runningCleanJobs.has(jobId)) {
      renderRunning();
      return;
    }
    const latest = savedCleanCache.get(jobId);
    const latestErr = cleanErrorCache.get(jobId);
    if (latestErr) {
      showError("Chưa làm sạch được", latestErr);
    } else if (latest) {
      renderSaved(latest);
    } else {
      renderEmpty();
    }
  };

  const pane = el("section", { className: "reader" }, head, recordFlowTabs("aiClean", cb.flow), scroll);
  const unsub = subscribeClean(jobId, () => {
    if (pane.isConnected) syncView();
  });
  whenViewRemoved(pane, () => {
    stopTimer();
    unsub();
  });

  if (runningCleanJobs.has(jobId)) {
    renderRunning();
  } else if (savedCleanCache.has(jobId) || cleanErrorCache.has(jobId)) {
    syncView();
  } else {
    renderHead(false);
    Promise.all([
      invoke<SavedAiClean | null>("load_ai_clean", { id: jobId }),
      invoke<string | null>("read_ai_cleaned", { id: jobId }),
    ])
      .then(([diskSaved, cleanedText]) => {
        if (!pane.isConnected) return;
        if (diskSaved && Array.isArray(diskSaved.edits)) {
          diskSaved.cleanedText = cleanedText ?? undefined;
          savedCleanCache.set(jobId, diskSaved);
          renderSaved(diskSaved);
        } else {
          renderEmpty();
        }
      })
      .catch(() => {
        if (pane.isConnected) renderEmpty();
      });
  }
  return pane;
}

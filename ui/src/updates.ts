import { getVersion } from "@tauri-apps/api/app";
import { check, type Update, type DownloadEvent } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

import { el } from "./dom";
import { icon } from "./icons";

let availableUpdate: Update | null = null;
let checking: Promise<Update | null> | null = null;
let updateDialog: HTMLDialogElement | null = null;

export async function checkForAppUpdate(): Promise<Update | null> {
  if (availableUpdate) return availableUpdate;
  if (checking) return checking;
  checking = check()
    .then((update) => {
      availableUpdate = update;
      return update;
    })
    .finally(() => {
      checking = null;
    });
  return checking;
}

export async function appVersion(): Promise<string> {
  return getVersion();
}

export function showUpdatePrompt(update: Update): void {
  if (updateDialog?.open) return;

  const details = el("p", {
    className: "app-update-copy",
    textContent: update.body?.trim() || "Tải bản cập nhật để tiếp tục dùng A-Sir với phiên bản mới nhất.",
  });
  const status = el("p", { className: "app-update-status", textContent: "Sẵn sàng cập nhật" });
  const progress = el("progress", { className: "app-update-progress", max: 100, value: 0 });
  const progressText = el("span", { className: "app-update-progress-text", textContent: "" });
  const install = el("button", { className: "btn-primary", textContent: "Cập nhật ngay" });
  const later = el("button", { className: "btn-secondary", textContent: "Để sau" });

  const close = async () => {
    if (updateDialog?.open) updateDialog.close();
    updateDialog?.remove();
    updateDialog = null;
    if (availableUpdate === update) availableUpdate = null;
    try {
      await update.close();
    } catch {
      // The resource may already be released after installation.
    }
  };

  later.onclick = () => void close();
  install.onclick = async () => {
    install.disabled = true;
    later.disabled = true;
    details.hidden = true;
    status.textContent = "Đang tải bản cập nhật…";
    progress.hidden = false;
    progressText.hidden = false;

    let received = 0;
    let total = 0;
    try {
      await update.downloadAndInstall((event: DownloadEvent) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          if (!total) progress.removeAttribute("value");
        } else if (event.event === "Progress") {
          received += event.data.chunkLength;
          if (total > 0) {
            const percent = Math.min(100, Math.floor((received / total) * 100));
            progress.value = percent;
            progressText.textContent = `${percent}%`;
          } else {
            progressText.textContent = "Đang tải…";
          }
        } else {
          status.textContent = "Đang cài đặt…";
          progress.value = 100;
          progressText.textContent = "100%";
        }
      });

      status.textContent = "Đã cài xong. Đang mở lại A-Sir…";
      if (!/Windows/i.test(navigator.userAgent)) await relaunch();
    } catch (error) {
      status.textContent = `Cập nhật thất bại: ${String(error)}`;
      install.disabled = false;
      install.textContent = "Thử lại";
      later.disabled = false;
    }
  };

  updateDialog = el(
    "dialog",
    { className: "app-update-dialog" },
    el("div", { className: "app-update-icon", ariaHidden: "true" }, icon("sync", 25)),
    el("h2", { id: "app-update-title", textContent: `Có bản cập nhật A-Sir v${update.version}` }),
    details,
    status,
    progress,
    progressText,
    el("div", { className: "app-update-actions" }, later, install),
  );
  updateDialog.setAttribute("aria-labelledby", "app-update-title");
  updateDialog.addEventListener("cancel", (event) => {
    if (install.disabled) event.preventDefault();
    else void close();
  });
  document.body.append(updateDialog);
  updateDialog.showModal();
}

export async function checkAndPromptAppUpdate(silent: boolean): Promise<Update | null> {
  try {
    const update = await checkForAppUpdate();
    if (update) showUpdatePrompt(update);
    return update;
  } catch (error) {
    if (!silent) throw error;
    return null;
  }
}

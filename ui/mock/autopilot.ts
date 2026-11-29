const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function find(selector: string): Promise<HTMLElement | null> {
  const end = Date.now() + 4000;
  while (Date.now() < end) {
    const found = document.querySelector<HTMLElement>(selector);
    if (found) return found;
    await sleep(50);
  }
  console.warn("[mock autopilot] control not found", selector);
  return null;
}

export async function autopilot(target: string) {
  const click = async (selector: string) => {
    (await find(selector))?.click();
  };
  if (!await find(".layout")) return;
  document.querySelector<HTMLButtonElement>(".tour-card .link")?.click();
  if (target === "reader" || target === "note") {
    await click(".job-open");
    if (target === "note") await click("#record-flow-note");
  } else if (target === "settings") {
    await click("#queue-settings");
  } else if (target === "memos") {
    await click("#queue-memos");
  }
}

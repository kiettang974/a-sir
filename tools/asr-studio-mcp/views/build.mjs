import { build } from "esbuild";
import { readFileSync, writeFileSync } from "node:fs";

const bundle = await build({
  entryPoints: ["app.js"], bundle: true, minify: true,
  write: false, target: "es2022", legalComments: "inline",
});
const css = readFileSync("style.css", "utf8");
writeFileSync("meeting.html", `<!doctype html>
<html lang="vi"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ASR Studio</title><style>${css}</style>
<body><main>Đang tải dữ liệu…</main><script>${bundle.outputFiles[0].text}</script></body></html>`);

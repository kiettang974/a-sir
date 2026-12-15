from __future__ import annotations

import base64
import html
import mimetypes
import os
import re
import shutil
import subprocess
import tempfile
from datetime import datetime
from pathlib import Path
from typing import Any

PAGE_SIZES_MM: dict[str, tuple[float, float]] = {
    "a4": (210.0, 297.0),
    "a5": (148.0, 210.0),
    "letter": (215.9, 279.4),
    "ipad_11": (166.8, 238.8),
    "ipad_13": (206.4, 275.2),
}

TEMPLATE_STYLES = ("cornell", "meeting_notes", "dot_grid", "graph_paper", "product_planning")

HTML_TAG_RE = re.compile(r"<[^>]+>")


def _esc(text: Any) -> str:
    return html.escape(str(text or ""))


def _strip_html(text: str) -> str:
    text = text.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n")
    return HTML_TAG_RE.sub("", text).strip()


def _find_browser_executable() -> str:
    candidates = [
        os.environ.get("CHROME_BIN", ""),
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        # Windows common paths
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ]
    for path in candidates:
        if path and Path(path).exists():
            return path
    for name in ("google-chrome", "chromium", "chromium-browser", "chrome", "msedge"):
        found = shutil.which(name)
        if found:
            return found
    raise RuntimeError(
        "No headless Chromium/Chrome/Edge browser found to render PDF. "
        "Install Google Chrome or set CHROME_BIN environment variable."
    )


def _wrap_svg_lines(text: str, max_chars: int = 24) -> list[str]:
    lines: list[str] = []
    for raw_line in str(text).splitlines():
        words = raw_line.split()
        if not words:
            continue
        cur = words[0]
        for w in words[1:]:
            if len(cur) + 1 + len(w) <= max_chars:
                cur += " " + w
            else:
                lines.append(cur)
                cur = w
        lines.append(cur)
    return lines or [""]


def render_diagram_svg(diagram_data: dict[str, Any]) -> str:
    """Render ASR Studio _diagram.json veElements as a crisp, self-contained vector SVG."""
    variants = diagram_data.get("variants") or {}
    active_key = diagram_data.get("activeKey")
    source = variants.get(active_key) if isinstance(variants, dict) and active_key in variants else diagram_data
    ve_elements = source.get("veElements") or diagram_data.get("veElements") or []

    shapes: dict[str, dict[str, Any]] = {}
    arrows: list[dict[str, Any]] = []
    for el in ve_elements:
        if not isinstance(el, dict):
            continue
        t = el.get("t")
        if t in ("box", "diamond") and el.get("id"):
            shapes[str(el["id"])] = el
        elif t == "arrow":
            arrows.append(el)

    if not shapes:
        return '<div class="empty-diagram">Chưa có node sơ đồ để hiển thị.</div>'

    pad = 36
    min_x = min(float(s.get("x", 0)) for s in shapes.values()) - pad
    min_y = min(float(s.get("y", 0)) for s in shapes.values()) - pad
    max_x = max(float(s.get("x", 0)) + float(s.get("w", 180)) for s in shapes.values()) + pad
    max_y = max(float(s.get("y", 0)) + float(s.get("h", 60)) for s in shapes.values()) + pad
    vb_w = max(300.0, max_x - min_x)
    vb_h = max(200.0, max_y - min_y)

    svg_parts: list[str] = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{min_x:.1f} {min_y:.1f} {vb_w:.1f} {vb_h:.1f}" '
        f'class="diagram-svg" preserveAspectRatio="xMidYMid meet">',
        "<defs>"
        '<marker id="gn-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">'
        '<path d="M 0 1 L 10 5 L 0 9 z" fill="#334155"/>'
        "</marker>"
        "</defs>",
    ]

    # Draw arrows first (underneath shapes)
    for arr in arrows:
        src = shapes.get(str(arr.get("from", "")))
        dst = shapes.get(str(arr.get("to", "")))
        if not src or not dst:
            continue
        sx = float(src.get("x", 0)) + float(src.get("w", 180)) / 2.0
        sy = float(src.get("y", 0)) + float(src.get("h", 60)) / 2.0
        dx = float(dst.get("x", 0)) + float(dst.get("w", 180)) / 2.0
        dy = float(dst.get("y", 0)) + float(dst.get("h", 60)) / 2.0

        # Snap start/end to closest edge
        if abs(dy - sy) >= abs(dx - sx):
            if dy > sy:
                y1 = float(src.get("y", 0)) + float(src.get("h", 60))
                y2 = float(dst.get("y", 0))
            else:
                y1 = float(src.get("y", 0))
                y2 = float(dst.get("y", 0)) + float(dst.get("h", 60))
            x1, x2 = sx, dx
        else:
            if dx > sx:
                x1 = float(src.get("x", 0)) + float(src.get("w", 180))
                x2 = float(dst.get("x", 0))
            else:
                x1 = float(src.get("x", 0))
                x2 = float(dst.get("x", 0)) + float(dst.get("w", 180))
            y1, y2 = sy, dy

        svg_parts.append(
            f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
            f'stroke="#334155" stroke-width="1.8" marker-end="url(#gn-arrow)"/>'
        )
        label = arr.get("label")
        if label:
            mx, my = (x1 + x2) / 2.0, (y1 + y2) / 2.0 - 6.0
            svg_parts.append(
                f'<text x="{mx:.1f}" y="{my:.1f}" text-anchor="middle" '
                f'font-size="11" font-family="-apple-system, Helvetica Neue, Arial, sans-serif" '
                f'fill="#475569">{_esc(label)}</text>'
            )

    # Draw shapes
    for s in shapes.values():
        x = float(s.get("x", 0))
        y = float(s.get("y", 0))
        w = float(s.get("w", 180))
        h = float(s.get("h", 60))
        t = s.get("t", "box")
        is_warn = s.get("color") == "warn" or bool(s.get("dashed"))
        stroke = "#C2410C" if is_warn else "#1E3A5F"
        fill = "#FFF7ED" if is_warn else "#FFFFFF"
        dash = ' stroke-dasharray="6 4"' if is_warn else ""

        if t == "diamond":
            cx, cy = x + w / 2.0, y + h / 2.0
            pts = f"{cx:.1f},{y:.1f} {x + w:.1f},{cy:.1f} {cx:.1f},{y + h:.1f} {x:.1f},{cy:.1f}"
            svg_parts.append(
                f'<polygon points="{pts}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"{dash}/>'
            )
            max_chars = max(12, int(w / 10))
        else:
            svg_parts.append(
                f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="8" ry="8" '
                f'fill="{fill}" stroke="{stroke}" stroke-width="1.8"{dash}/>'
            )
            max_chars = max(16, int(w / 8.5))

        lines = _wrap_svg_lines(s.get("text", ""), max_chars=max_chars)
        cx = x + w / 2.0
        line_h = 15
        start_y = y + h / 2.0 - ((len(lines) - 1) * line_h) / 2.0 + 4
        for idx, ln in enumerate(lines):
            ly = start_y + idx * line_h
            svg_parts.append(
                f'<text x="{cx:.1f}" y="{ly:.1f}" text-anchor="middle" '
                f'font-size="12" font-weight="500" '
                f'font-family="-apple-system, Helvetica Neue, Arial, sans-serif" '
                f'fill="#0F172A">{_esc(ln)}</text>'
            )

    svg_parts.append("</svg>")
    return "\n".join(svg_parts)


def diagram_to_mermaid(diagram_data: dict[str, Any]) -> str:
    """Convert ASR Studio _diagram.json into Mermaid flowchart syntax (useful for Goodnotes Official MCP)."""
    variants = diagram_data.get("variants") or {}
    active_key = diagram_data.get("activeKey")
    source = variants.get(active_key) if isinstance(variants, dict) and active_key in variants else diagram_data
    ve_elements = source.get("veElements") or diagram_data.get("veElements") or []

    lines = ["flowchart TD"]
    warn_ids: list[str] = []
    for el in ve_elements:
        if not isinstance(el, dict):
            continue
        t = el.get("t")
        if t in ("box", "diamond") and el.get("id"):
            nid = re.sub(r"[^A-Za-z0-9_]", "_", str(el["id"]))
            label = str(el.get("text", nid)).replace('"', "'").replace("\n", " ")
            if t == "diamond":
                lines.append(f'    {nid}{{"{label}"}}')
            else:
                lines.append(f'    {nid}["{label}"]')
            if el.get("color") == "warn" or el.get("dashed"):
                warn_ids.append(nid)
        elif t == "arrow" and el.get("from") and el.get("to"):
            src = re.sub(r"[^A-Za-z0-9_]", "_", str(el["from"]))
            dst = re.sub(r"[^A-Za-z0-9_]", "_", str(el["to"]))
            lbl = el.get("label")
            if lbl:
                clean_lbl = str(lbl).replace('"', "'")
                lines.append(f'    {src} -->|"{clean_lbl}"| {dst}')
            else:
                lines.append(f"    {src} --> {dst}")

    if warn_ids:
        lines.append("    classDef warn fill:#FFF7ED,stroke:#C2410C,stroke-dasharray: 5 5")
        lines.append(f"    class {','.join(warn_ids)} warn")
    return "\n".join(lines)


def _build_image_lookup(image_paths: list[str] | None) -> dict[str, tuple[str, str]]:
    """Map lowercase stem -> (data_uri, display_name) for inline embedding."""
    lookup: dict[str, tuple[str, str]] = {}
    for raw_p in image_paths or []:
        p = Path(raw_p).expanduser().resolve()
        uri = _image_to_data_uri(p)
        if uri:
            lookup[p.stem.casefold()] = (uri, p.stem)
    return lookup


def _inline_images_for_text(
    text: str,
    image_lookup: dict[str, tuple[str, str]],
    used_stems: set[str],
) -> str:
    """Find any image stems referenced in text (e.g. IMG_1528) and render them inline below the block."""
    if not image_lookup or not text:
        return ""
    lowered = text.casefold()
    figs: list[str] = []
    for stem, (uri, display_name) in image_lookup.items():
        if stem in lowered:
            used_stems.add(stem)
            figs.append(
                f'<figure class="inline-slide">'
                f'<img src="{uri}" alt="{_esc(display_name)}" />'
                f"<figcaption>{_esc(display_name)}</figcaption>"
                f"</figure>"
            )
    if not figs:
        return ""
    return f'<div class="inline-slide-row">{"".join(figs)}</div>'


def _build_note_page_html(
    template: str,
    title: str,
    date_str: str,
    note_data: dict[str, Any] | None,
    diagram_data: dict[str, Any] | None,
    blank: bool,
    image_lookup: dict[str, tuple[str, str]] | None = None,
    used_stems: set[str] | None = None,
) -> str:
    img_map = image_lookup or {}
    used = used_stems if used_stems is not None else set()
    discussion = [] if blank or not note_data else (note_data.get("discussion") or [])
    rows = [] if blank or not note_data else (note_data.get("rows") or [])
    actions = [] if blank or not note_data else (note_data.get("actions") or [])
    pending = [] if blank or not note_data else (note_data.get("pending") or [])

    if template == "cornell":
        table_rows_html = ""
        if not blank:
            for r in rows:
                title_esc = _esc(r.get("title", ""))
                agreed = _strip_html(str(r.get("agreed", "")))
                note_sub = str(r.get("note", "")).strip()
                ref_text = f"{r.get('title', '')} {agreed} {note_sub}"
                inline_img = _inline_images_for_text(ref_text, img_map, used)
                table_rows_html += (
                    f'<tr class="cornell-row">'
                    f'<td class="cornell-cue-cell"><div class="cue-item">• {title_esc}</div></td>'
                    f'<td class="cornell-note-cell">'
                    f'<div class="note-block">'
                    f'<div class="note-block-title">{title_esc}</div>'
                    f'<div class="note-block-body">{_esc(agreed).replace(chr(10), "<br>")}</div>'
                    + (f'<div class="note-block-sub">Ghi chú: {_esc(note_sub)}</div>' if note_sub else "")
                    + inline_img
                    + "</div></td></tr>"
                )
            for p in pending:
                prow = p.get("row") or {}
                pt_esc = _esc(prow.get("title", ""))
                table_rows_html += (
                    f'<tr class="cornell-row">'
                    f'<td class="cornell-cue-cell"><div class="cue-item cue-warn">? {pt_esc}</div></td>'
                    f'<td class="cornell-note-cell">'
                    f'<div class="note-block note-pending">'
                    f'<div class="note-block-title">[Chờ xác nhận] {pt_esc}</div>'
                    f'<div class="note-block-body">{_esc(p.get("reason", ""))}</div>'
                    f"</div></td></tr>"
                )
        else:
            table_rows_html = (
                '<tr class="cornell-row cornell-blank-row">'
                '<td class="cornell-cue-cell">&nbsp;</td>'
                '<td class="cornell-note-cell">&nbsp;</td>'
                "</tr>"
            )

        summary_items = []
        if not blank:
            for d in discussion[:3]:
                d_str = str(d)
                inline_img = _inline_images_for_text(d_str, img_map, used) if not any(s in used for s in img_map if s in d_str.casefold()) else ""
                summary_items.append(f"<li>{_esc(d_str)}{inline_img}</li>")
            for a in actions[:4]:
                summary_items.append(f'<li><span class="chk">☐</span> <b>Action:</b> {_esc(a.get("task", ""))}</li>')

        return f"""
        <section class="page page-cornell">
          <div class="cornell-header">
            <div class="cornell-title">CORNELL NOTES</div>
            <div class="cornell-meta">
              <span><b>TOPIC:</b> {_esc(title) if not blank else ""}</span>
              <span><b>DATE:</b> {_esc(date_str) if not blank else ""}</span>
            </div>
          </div>
          <table class="cornell-table">
            <thead>
              <tr>
                <th class="col-header" style="width:28%">CUES / QUESTIONS</th>
                <th class="col-header" style="width:72%">NOTES</th>
              </tr>
            </thead>
            <tbody>{table_rows_html}</tbody>
          </table>
          <div class="cornell-summary">
            <div class="col-header">SUMMARY &amp; ACTION ITEMS</div>
            <div class="summary-body">
              {"<ul class='compact-list'>" + "".join(summary_items) + "</ul>" if summary_items else ""}
            </div>
          </div>
        </section>
        """

    if template == "meeting_notes":
        agenda_html = "".join(f"<li>{_esc(d)}</li>" for d in discussion)
        actions_html = "".join(
            f'<li><span class="chk">☐</span> {_esc(a.get("task", ""))}'
            + (f' <span class="tag">{_esc(a.get("owner"))}</span>' if a.get("owner") else "")
            + "</li>"
            for a in actions
        )
        notes_html = ""
        for idx, r in enumerate(rows, start=1):
            agreed = _strip_html(str(r.get("agreed", "")))
            ref_text = f"{r.get('title', '')} {agreed} {r.get('note', '')}"
            inline_img = _inline_images_for_text(ref_text, img_map, used)
            notes_html += (
                f'<div class="mn-row">'
                f'<div class="mn-row-title">{idx}. {_esc(r.get("title", ""))}</div>'
                f'<div class="mn-row-body">{_esc(agreed).replace(chr(10), "<br>")}</div>'
                + inline_img
                + "</div>"
            )
        if pending:
            notes_html += '<div class="mn-section-label">Điểm chờ xác nhận</div>'
            for p in pending:
                prow = p.get("row") or {}
                notes_html += (
                    f'<div class="mn-row mn-pending">'
                    f'<b>• {_esc(prow.get("title", ""))}:</b> {_esc(p.get("reason", ""))}'
                    f"</div>"
                )

        return f"""
        <section class="page page-meeting">
          <div class="mn-topbar">
            <div class="mn-title">Meeting Notes</div>
            <div class="mn-meta">{_esc(title) if not blank else ""} &nbsp;|&nbsp; {_esc(date_str) if not blank else ""}</div>
          </div>
          <div class="mn-upper">
            <div class="mn-box">
              <div class="mn-box-head">Agenda / Key Discussion</div>
              <div class="mn-box-body">{"<ul class='compact-list'>" + agenda_html + "</ul>" if agenda_html else ""}</div>
            </div>
            <div class="mn-box">
              <div class="mn-box-head">Action Items</div>
              <div class="mn-box-body">{"<ul class='compact-list no-bullet'>" + actions_html + "</ul>" if actions_html else ""}</div>
            </div>
          </div>
          <div class="mn-notes-box">
            <div class="mn-box-head">Notes &amp; Decisions</div>
            <div class="mn-notes-body ruled-area">{notes_html}</div>
          </div>
        </section>
        """

    if template == "product_planning":
        desc_html = "".join(f"<li>{_esc(d)}</li>" for d in discussion)
        checklist_items = [a.get("task", "") for a in actions]
        if not checklist_items:
            checklist_items = [r.get("title", "") for r in rows]
        checklist_html = "".join(
            f'<div class="pp-check-row"><span class="pp-circle">○</span><span>{_esc(item)}</span></div>'
            for item in checklist_items[:10]
        )
        # Pad with blank check rows for handwriting
        for _ in range(max(0, 8 - len(checklist_items[:10]))):
            checklist_html += '<div class="pp-check-row"><span class="pp-circle">○</span><span>&nbsp;</span></div>'

        assumptions = [] if blank or not diagram_data else (diagram_data.get("assumptions") or [])
        notes_blocks = []
        for r in rows[:4]:
            notes_blocks.append(f"<b>{_esc(r.get('title', ''))}:</b> {_esc(_strip_html(str(r.get('agreed', ''))))}")
        for p in pending[:3]:
            prow = p.get("row") or {}
            notes_blocks.append(f"<b>[Pending] {_esc(prow.get('title', ''))}:</b> {_esc(p.get('reason', ''))}")

        return f"""
        <section class="page page-product">
          <div class="pp-title">PRODUCT PLANNER</div>
          <div class="pp-meta">
            <span><b>PROJECT / TOPIC:</b> {_esc(title) if not blank else ""}</span>
            <span><b>DATE:</b> {_esc(date_str) if not blank else ""}</span>
          </div>
          <div class="pp-mid">
            <div class="pp-left">
              <div class="pp-card">
                <div class="pp-card-head">DESCRIPTION &amp; CONTEXT</div>
                <div class="pp-card-body">{"<ul class='compact-list'>" + desc_html + "</ul>" if desc_html else ""}</div>
              </div>
              <div class="pp-card">
                <div class="pp-card-head">KEY ASSUMPTIONS</div>
                <div class="pp-card-body">{"<ul class='compact-list'>" + "".join(f"<li>{_esc(a)}</li>" for a in assumptions[:4]) + "</ul>" if assumptions else ""}</div>
              </div>
            </div>
            <div class="pp-right">
              <div class="pp-card pp-checklist-card">
                <div class="pp-card-head">CHECKLIST / ACTIONS</div>
                <div class="pp-card-body">{checklist_html}</div>
              </div>
            </div>
          </div>
          <div class="pp-card pp-notes-card">
            <div class="pp-card-head">NOTES &amp; DECISIONS</div>
            <div class="pp-card-body ruled-area-cream">{"<br>".join(notes_blocks)}</div>
          </div>
        </section>
        """

    # dot_grid or graph_paper as main page (note summary on grid)
    grid_class = "page-graph" if template == "graph_paper" else "page-dot"
    body_html = ""
    if not blank and (discussion or rows or actions):
        parts = []
        if discussion:
            parts.append("<h3>Thảo luận chính</h3><ul>" + "".join(f"<li>{_esc(d)}</li>" for d in discussion) + "</ul>")
        if rows:
            parts.append("<h3>Nội dung thống nhất</h3>")
            for r in rows:
                parts.append(
                    f"<p><b>{_esc(r.get('title', ''))}:</b> {_esc(_strip_html(str(r.get('agreed', ''))))}</p>"
                )
        if actions:
            parts.append(
                "<h3>Action Items</h3><ul class='no-bullet'>"
                + "".join(f"<li>☐ {_esc(a.get('task', ''))}</li>" for a in actions)
                + "</ul>"
            )
        body_html = f'<div class="grid-card">{"".join(parts)}</div>'

    return f"""
    <section class="page {grid_class}">
      <div class="grid-header">
        <div class="grid-title">{_esc(title) if not blank else "TITLE:"}</div>
        <div class="grid-date">{_esc(date_str) if not blank else "DATE:"}</div>
      </div>
      {body_html}
    </section>
    """


def _build_diagram_page_html(
    diagram_template: str,
    title: str,
    date_str: str,
    diagram_data: dict[str, Any],
) -> str:
    grid_class = "page-graph" if diagram_template == "graph_paper" else "page-dot"
    diag_title = diagram_data.get("title") or title
    summary = diagram_data.get("summary") or ""
    uncertainties = diagram_data.get("uncertainties") or []
    svg_markup = render_diagram_svg(diagram_data)

    unc_html = ""
    if uncertainties:
        items = "".join(
            f"<li><b>{_esc(u.get('item', ''))}:</b> {_esc(u.get('reason', ''))}</li>"
            for u in uncertainties
            if isinstance(u, dict)
        )
        unc_html = f'<div class="diag-unc"><b>Điểm cần xác nhận (nét đứt cam):</b><ul>{items}</ul></div>'

    return f"""
    <section class="page {grid_class} page-break">
      <div class="grid-header">
        <div class="grid-title">Sơ đồ: {_esc(diag_title)}</div>
        <div class="grid-date">{_esc(date_str)}</div>
      </div>
      {f'<div class="diag-summary">{_esc(summary)}</div>' if summary else ""}
      <div class="diag-canvas">{svg_markup}</div>
      {unc_html}
      <div class="handwrite-hint">Khu vực ghi chú / vẽ bổ sung (Apple Pencil)</div>
    </section>
    """


def _image_to_data_uri(img_path: Path) -> str | None:
    if not img_path.exists() or not img_path.is_file():
        return None
    ext = img_path.suffix.lower()
    if ext in (".heic", ".heif"):
        if not shutil.which("sips"):
            return None
        with tempfile.NamedTemporaryFile(suffix=".jpg", delete=False) as tf:
            tmp_jpg = Path(tf.name)
        try:
            res = subprocess.run(
                ["sips", "-s", "format", "jpeg", "-Z", "1400", str(img_path), "--out", str(tmp_jpg)],
                capture_output=True,
                timeout=20,
            )
            if res.returncode != 0 or not tmp_jpg.exists():
                return None
            raw = tmp_jpg.read_bytes()
            return "data:image/jpeg;base64," + base64.b64encode(raw).decode("ascii")
        finally:
            tmp_jpg.unlink(missing_ok=True)
    mime = mimetypes.guess_type(str(img_path))[0] or "image/jpeg"
    if not mime.startswith("image/"):
        return None
    raw = img_path.read_bytes()
    return f"data:{mime};base64," + base64.b64encode(raw).decode("ascii")


def _build_images_pages_html(
    diagram_template: str,
    title: str,
    date_str: str,
    image_paths: list[str],
) -> list[str]:
    grid_class = "page-graph" if diagram_template == "graph_paper" else "page-dot"
    cards: list[str] = []
    for raw_p in image_paths:
        p = Path(raw_p).expanduser().resolve()
        uri = _image_to_data_uri(p)
        if not uri:
            continue
        cards.append(
            f'<figure class="slide-card">'
            f'<img src="{uri}" alt="{_esc(p.name)}" />'
            f'<figcaption>{_esc(p.stem)}</figcaption>'
            f"</figure>"
        )
    if not cards:
        return []
    # Put up to 4 slides per page so each slide stays crisp and readable on iPad
    pages: list[str] = []
    for i in range(0, len(cards), 4):
        chunk = cards[i : i + 4]
        page_num = i // 4 + 1
        suffix = f" ({page_num})" if len(cards) > 4 else ""
        pages.append(
            f"""
            <section class="page {grid_class} page-break">
              <div class="grid-header">
                <div class="grid-title">Slide &amp; Hình ảnh đính kèm{suffix}: {_esc(title)}</div>
                <div class="grid-date">{_esc(date_str)}</div>
              </div>
              <div class="slide-grid">{"".join(chunk)}</div>
              <div class="handwrite-hint">Khu vực chú thích lên slide (Apple Pencil)</div>
            </section>
            """
        )
    return pages


def build_goodnotes_html(
    title: str,
    template: str = "cornell",
    page_size: str = "a4",
    orientation: str = "portrait",
    note_data: dict[str, Any] | None = None,
    diagram_data: dict[str, Any] | None = None,
    include_diagram: bool = True,
    diagram_template: str = "dot_grid",
    blank_template: bool = False,
    images: list[str] | None = None,
) -> str:
    if template not in TEMPLATE_STYLES:
        raise ValueError(f"Unsupported template {template!r}. Choose from: {', '.join(TEMPLATE_STYLES)}")
    if diagram_template not in ("dot_grid", "graph_paper"):
        raise ValueError("diagram_template must be 'dot_grid' or 'graph_paper'")
    if page_size not in PAGE_SIZES_MM:
        raise ValueError(f"Unsupported page_size {page_size!r}. Choose from: {', '.join(PAGE_SIZES_MM)}")
    if orientation not in ("portrait", "landscape"):
        raise ValueError("orientation must be 'portrait' or 'landscape'")

    w_mm, h_mm = PAGE_SIZES_MM[page_size]
    if orientation == "landscape":
        w_mm, h_mm = h_mm, w_mm

    date_str = datetime.now().strftime("%d/%m/%Y")
    image_lookup = {} if blank_template else _build_image_lookup(images)
    used_stems: set[str] = set()
    pages = [
        _build_note_page_html(
            template=template,
            title=title,
            date_str=date_str,
            note_data=note_data,
            diagram_data=diagram_data,
            blank=blank_template,
            image_lookup=image_lookup,
            used_stems=used_stems,
        )
    ]

    if include_diagram and diagram_data and not blank_template:
        pages.append(
            _build_diagram_page_html(
                diagram_template=diagram_template,
                title=title,
                date_str=date_str,
                diagram_data=diagram_data,
            )
        )

    if images and not blank_template:
        remaining = [
            raw_p
            for raw_p in images
            if Path(raw_p).stem.casefold() not in used_stems
        ]
        if remaining:
            pages.extend(
                _build_images_pages_html(
                    diagram_template=diagram_template,
                    title=title,
                    date_str=date_str,
                    image_paths=remaining,
                )
            )

    return f"""<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8">
<title>{_esc(title)}</title>
<style>
  @page {{
    size: {w_mm}mm {h_mm}mm;
    margin: 10mm 11mm;
  }}
  * {{ box-sizing: border-box; }}
  html, body {{
    margin: 0;
    padding: 0;
    font-family: -apple-system, BlinkMacSystemFont, "Helvetica Neue", Arial, sans-serif;
    color: #1E293B;
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }}
  .page {{
    width: 100%;
    position: relative;
    display: block;
    background: #FFFFFF;
  }}
  .page-break {{
    page-break-before: always;
    break-before: page;
  }}
  .compact-list {{
    margin: 0;
    padding-left: 16px;
    font-size: 9.5pt;
    line-height: 1.45;
  }}
  .compact-list li {{ margin-bottom: 4px; }}
  .no-bullet {{ list-style: none; padding-left: 0; }}
  .chk {{ color: #2F5D46; font-weight: 700; margin-right: 4px; }}
  .tag {{
    display: inline-block;
    background: #E2E8F0;
    color: #334155;
    font-size: 8pt;
    padding: 1px 6px;
    border-radius: 4px;
    margin-left: 4px;
  }}

  /* Ruled lines background */
  .ruled-area {{
    background-image: repeating-linear-gradient(
      to bottom,
      transparent 0,
      transparent 7.2mm,
      #E2E8F0 7.2mm,
      #E2E8F0 7.5mm
    );
  }}
  .ruled-area-cream {{
    background-image: repeating-linear-gradient(
      to bottom,
      transparent 0,
      transparent 7.2mm,
      #E5DEC9 7.2mm,
      #E5DEC9 7.5mm
    );
  }}

  /* 1. CORNELL NOTES */
  .cornell-header {{
    border-bottom: 1.5px solid #475569;
    padding-bottom: 4mm;
    margin-bottom: 3mm;
  }}
  .cornell-title {{
    text-align: center;
    font-size: 16pt;
    font-weight: 600;
    letter-spacing: 2px;
    color: #1E293B;
    margin-bottom: 3mm;
  }}
  .cornell-meta {{
    display: flex;
    justify-content: space-between;
    font-size: 9pt;
    color: #475569;
  }}
  .cornell-table {{
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    border: 1px solid #94A3B8;
  }}
  .cornell-table thead {{ display: table-header-group; }}
  .cornell-row {{
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .cornell-cue-cell {{
    vertical-align: top;
    border-right: 1px solid #94A3B8;
    border-bottom: 1px solid #E2E8F0;
    padding: 3mm;
    background-image: repeating-linear-gradient(
      to bottom,
      transparent 0,
      transparent 7.2mm,
      #E2E8F0 7.2mm,
      #E2E8F0 7.5mm
    );
  }}
  .cornell-note-cell {{
    vertical-align: top;
    border-bottom: 1px solid #E2E8F0;
    padding: 3mm;
    background-image: repeating-linear-gradient(
      to bottom,
      transparent 0,
      transparent 7.2mm,
      #E2E8F0 7.2mm,
      #E2E8F0 7.5mm
    );
  }}
  .cornell-blank-row td {{ height: 155mm; }}
  .col-header {{
    text-align: center;
    font-size: 8.5pt;
    font-weight: 700;
    letter-spacing: 1px;
    color: #334155;
    padding: 2mm;
    border-bottom: 1px solid #94A3B8;
    background: #F8FAFC;
  }}
  .cue-item {{
    font-size: 8.8pt;
    font-weight: 600;
    color: #1E3A5F;
    line-height: 1.35;
  }}
  .cue-warn {{ color: #C2410C; }}
  .note-block {{
    background: rgba(255, 255, 255, 0.94);
    padding: 2mm 2.5mm;
    border-left: 2.5px solid #2F5D46;
    border-radius: 2px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .note-pending {{ border-left-color: #EA580C; background: rgba(255, 247, 237, 0.95); }}
  .note-block-title {{ font-size: 9.5pt; font-weight: 700; margin-bottom: 1mm; }}
  .note-block-body {{ font-size: 9pt; line-height: 1.45; }}
  .note-block-sub {{ font-size: 8pt; color: #64748B; margin-top: 1mm; }}
  .cornell-summary {{
    margin-top: 4mm;
    border: 1px solid #94A3B8;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .summary-body {{
    padding: 3mm;
    min-height: 36mm;
    background-image: repeating-linear-gradient(
      to bottom,
      transparent 0,
      transparent 7.2mm,
      #E2E8F0 7.2mm,
      #E2E8F0 7.5mm
    );
  }}

  /* 2. MEETING NOTES */
  .mn-topbar {{
    background: #E2E8F0;
    padding: 3.5mm 4mm;
    border-radius: 3px;
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin-bottom: 4mm;
  }}
  .mn-title {{ font-size: 14pt; font-weight: 700; color: #0F172A; }}
  .mn-meta {{ font-size: 9pt; color: #475569; }}
  .mn-upper {{
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4mm;
    margin-bottom: 4mm;
  }}
  .mn-box, .mn-notes-box {{
    border: 1px solid #CBD5E1;
    border-radius: 3px;
    display: flex;
    flex-direction: column;
  }}
  .mn-box-head {{
    font-size: 9pt;
    font-weight: 700;
    color: #1E293B;
    padding: 2mm 3mm;
    border-bottom: 1.5px solid #64748B;
    background: #F8FAFC;
  }}
  .mn-box-body {{ padding: 3mm; min-height: 42mm; }}
  .mn-notes-box {{ flex: 1; }}
  .mn-notes-body {{ flex: 1; padding: 3.5mm; }}
  .mn-row {{
    margin-bottom: 3.5mm;
    background: rgba(255, 255, 255, 0.9);
    padding: 2mm 2.5mm;
    border-radius: 3px;
  }}
  .mn-row-title {{ font-size: 9.5pt; font-weight: 700; color: #0F172A; margin-bottom: 1mm; }}
  .mn-row-body {{ font-size: 9pt; line-height: 1.45; }}
  .mn-section-label {{
    font-size: 9pt;
    font-weight: 700;
    color: #C2410C;
    margin: 3mm 0 2mm;
    text-transform: uppercase;
  }}
  .mn-pending {{ border-left: 2.5px solid #EA580C; background: #FFF7ED; font-size: 9pt; }}

  /* 3. PRODUCT PLANNING (Warm Cream Paper) */
  .page-product {{
    background: #FBF8EE;
    color: #1F2937;
  }}
  .pp-title {{
    text-align: center;
    font-size: 18pt;
    font-weight: 800;
    letter-spacing: 2px;
    margin-bottom: 4mm;
    color: #111827;
  }}
  .pp-meta {{
    display: flex;
    justify-content: space-between;
    font-size: 9pt;
    border-bottom: 1.5px solid #6B7280;
    padding-bottom: 2.5mm;
    margin-bottom: 5mm;
  }}
  .pp-mid {{
    display: grid;
    grid-template-columns: 1.15fr 0.85fr;
    gap: 5mm;
    margin-bottom: 5mm;
  }}
  .pp-left {{ display: flex; flex-direction: column; gap: 4mm; }}
  .pp-card {{
    border: 1.2px solid #6B7280;
    background: rgba(255, 255, 255, 0.45);
    display: flex;
    flex-direction: column;
  }}
  .pp-card-head {{
    text-align: center;
    font-size: 8.5pt;
    font-weight: 700;
    letter-spacing: 1px;
    padding: 2mm;
    border-bottom: 1px solid #6B7280;
    background: #EFEAD8;
  }}
  .pp-card-body {{ padding: 3mm; font-size: 9pt; line-height: 1.45; min-height: 36mm; }}
  .pp-checklist-card {{ height: 100%; }}
  .pp-check-row {{
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 1.8mm 0;
    border-bottom: 1px solid #D6D0BE;
    font-size: 8.8pt;
  }}
  .pp-circle {{ color: #6B7280; font-size: 10pt; line-height: 1.2; }}
  .pp-notes-card {{ flex: 1; }}
  .pp-notes-card .pp-card-body {{ flex: 1; }}

  /* 4. DOT GRID & 5. GRAPH PAPER */
  .page-dot {{
    background-color: #FFFFFF;
    background-image: radial-gradient(#94A3B8 0.85px, transparent 0.85px);
    background-size: 5mm 5mm;
  }}
  .page-graph {{
    background-color: #F4F9FD;
    background-image:
      linear-gradient(to right, rgba(96, 150, 200, 0.28) 0.7px, transparent 0.7px),
      linear-gradient(to bottom, rgba(96, 150, 200, 0.28) 0.7px, transparent 0.7px);
    background-size: 5mm 5mm;
  }}
  .grid-header {{
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: rgba(255, 255, 255, 0.92);
    border: 1px solid #94A3B8;
    border-radius: 4px;
    padding: 2.5mm 4mm;
    margin-bottom: 4mm;
  }}
  .page-graph .grid-header {{ border-color: #4A80B4; }}
  .grid-title {{ font-size: 11.5pt; font-weight: 700; color: #0F172A; }}
  .grid-date {{ font-size: 9pt; color: #475569; }}
  .grid-card {{
    background: rgba(255, 255, 255, 0.92);
    border: 1px solid #CBD5E1;
    border-radius: 6px;
    padding: 4mm 5mm;
    font-size: 9.5pt;
    line-height: 1.5;
  }}
  .grid-card h3 {{ margin: 2mm 0 1.5mm; font-size: 10.5pt; color: #1E3A5F; }}
  .diag-summary {{
    background: rgba(255, 255, 255, 0.92);
    border-left: 3px solid #1E3A5F;
    padding: 2.5mm 3.5mm;
    font-size: 9pt;
    margin-bottom: 4mm;
    border-radius: 2px;
  }}
  .diag-canvas {{
    background: rgba(255, 255, 255, 0.82);
    border: 1px solid #CBD5E1;
    border-radius: 6px;
    padding: 4mm;
    display: flex;
    justify-content: center;
    align-items: center;
    max-height: 145mm;
    overflow: hidden;
  }}
  .diagram-svg {{
    width: 100%;
    height: auto;
    max-height: 136mm;
  }}
  .diag-unc {{
    margin-top: 4mm;
    background: rgba(255, 247, 237, 0.95);
    border: 1px dashed #EA580C;
    border-radius: 4px;
    padding: 2.5mm 3.5mm;
    font-size: 8.5pt;
  }}
  .diag-unc ul {{ margin: 1.5mm 0 0; padding-left: 16px; }}
  .handwrite-hint {{
    margin-top: auto;
    text-align: right;
    font-size: 8pt;
    color: #94A3B8;
    font-style: italic;
  }}
  .slide-grid {{
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4mm;
    flex: 1;
    align-content: start;
  }}
  .slide-card {{
    margin: 0;
    background: rgba(255, 255, 255, 0.94);
    border: 1px solid #CBD5E1;
    border-radius: 6px;
    padding: 2.5mm;
    display: flex;
    flex-direction: column;
    gap: 1.5mm;
  }}
  .slide-card img {{
    width: 100%;
    height: auto;
    max-height: 78mm;
    object-fit: contain;
    border-radius: 3px;
    background: #0F172A;
  }}
  .slide-card figcaption {{
    font-size: 8pt;
    font-weight: 600;
    color: #475569;
    text-align: center;
  }}
  .inline-slide-row {{
    display: flex;
    flex-wrap: wrap;
    gap: 2.5mm;
    margin-top: 2mm;
  }}
  .inline-slide {{
    margin: 0;
    flex: 1 1 42%;
    max-width: 100%;
    background: #FFFFFF;
    border: 1px solid #CBD5E1;
    border-radius: 5px;
    padding: 1.5mm;
    break-inside: avoid;
  }}
  .inline-slide img {{
    width: 100%;
    height: auto;
    max-height: 52mm;
    object-fit: contain;
    border-radius: 3px;
    display: block;
    background: #0F172A;
  }}
  .inline-slide figcaption {{
    font-size: 7.5pt;
    color: #64748B;
    text-align: center;
    margin-top: 1mm;
  }}
</style>
</head>
<body>
{"".join(pages)}
</body>
</html>
"""


def render_html_to_pdf(html_content: str, output_pdf_path: Path) -> Path:
    browser = _find_browser_executable()
    output_pdf_path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", suffix=".html", encoding="utf-8", delete=False) as tf:
        tf.write(html_content)
        html_path = Path(tf.name)

    try:
        cmd = [
            browser,
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--no-pdf-header-footer",
            f"--print-to-pdf={output_pdf_path.resolve()}",
            html_path.resolve().as_uri(),
        ]
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=45)
        if res.returncode != 0 or not output_pdf_path.exists():
            # Fallback to older --headless flag if needed
            cmd[1] = "--headless"
            res = subprocess.run(cmd, capture_output=True, text=True, timeout=45)
            if res.returncode != 0 or not output_pdf_path.exists():
                raise RuntimeError(f"Failed to render PDF via {browser}: {res.stderr.strip()}")
        return output_pdf_path
    finally:
        try:
            html_path.unlink(missing_ok=True)
        except Exception:
            pass

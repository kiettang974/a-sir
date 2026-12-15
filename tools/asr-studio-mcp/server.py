from __future__ import annotations

import hashlib
import html
import json
import os
import re
import unicodedata
from collections import defaultdict, deque
from datetime import datetime, timezone
from pathlib import Path
from typing import Annotated, Any

from mcp.server.apps import Apps
from mcp.server.mcpserver import MCPServer
from mcp.types import CallToolResult, TextContent

import revisions
from goodnotes_pdf import (
    PAGE_SIZES_MM,
    TEMPLATE_STYLES,
    build_goodnotes_html,
    diagram_to_mermaid,
    render_diagram_svg,
    render_html_to_pdf,
)

VIEW_URI = "ui://asr-studio/meeting-v2.html"
view_file = Path(__file__).with_name("views") / "meeting.html"
apps = Apps()
view_meta = None
if view_file.is_file():
    apps.add_html_resource(VIEW_URI, view_file.read_text(encoding="utf-8"), title="ASR Studio")
    view_meta = {"ui": {"resourceUri": VIEW_URI}}

mcp = MCPServer(
    "asr-studio",
    extensions=[apps] if view_meta else [],
    instructions=(
        "Local MCP server for ASR Studio recordings (read, search, and text-import pipeline). "
        "Read tools: list_recordings, get_transcript, get_meeting_note, get_diagram, get_ai_edits, "
        "search_recordings, list_action_items, document_history. "
        "Read the current revision before replacing documents. Use update_action for individual tasks. "
        "On conflict, show the difference before retrying. Use restore_document to roll back. "
        "Text-to-ASR-Studio pipeline (without Whisper): import_text_recording -> save_ai_fixed -> "
        "save_diagram -> save_meeting_note. All saved files follow ASR Studio's exact schemas."
    ),
)

SKIP_DIRS = {"mcp-server", "goodnotes-exports", "__pycache__", "node_modules", ".venv", "venv"}

# Order matters: longest suffixes first so `_ai_fixed.txt` is matched before `.txt`.
ARTIFACT_SUFFIXES: list[tuple[str, str]] = [
    ("_ai_fixed.json", "ai_edits"),
    ("_ai_fixed.txt", "ai_fixed"),
    ("_fixed.txt", "fixed"),
    ("_diagram.json", "diagram"),
    ("_note.json", "note"),
    ("_note.html", "note_html"),
    (".srt", "srt"),
    (".txt", "raw_txt"),
]

SRT_TIME_RE = re.compile(
    r"(\d{1,2}):(\d{2}):(\d{2})(?:[,.](\d{1,3}))?\s*-->\s*(\d{1,2}):(\d{2}):(\d{2})(?:[,.](\d{1,3}))?"
)
HTML_TAG_RE = re.compile(r"<[^>]+>")


def _norm(text: str) -> str:
    return unicodedata.normalize("NFC", text)


def _strip_html(text: str) -> str:
    text = text.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n")
    return HTML_TAG_RE.sub("", text).strip()


def _get_data_dir() -> Path:
    env_dir = os.environ.get("ASR_STUDIO_DIR")
    if env_dir:
        return Path(env_dir).expanduser().resolve()
    return (Path.home() / "Documents" / "ASR Studio").resolve()


def _parse_timestamp_to_seconds(value: str) -> float:
    s = value.strip().replace(",", ".")
    if s.isdigit():
        return float(s)
    parts = s.split(":")
    if len(parts) == 3:
        return int(parts[0]) * 3600 + int(parts[1]) * 60 + float(parts[2])
    if len(parts) == 2:
        return int(parts[0]) * 60 + float(parts[1])
    raise ValueError(f"Invalid timestamp format: {value!r}. Expected HH:MM:SS, MM:SS, or seconds.")


def _parse_srt(content: str) -> list[dict[str, Any]]:
    blocks = re.split(r"\r?\n\s*\r?\n", content.strip())
    entries: list[dict[str, Any]] = []
    for block in blocks:
        lines = [line.strip() for line in block.splitlines() if line.strip()]
        if len(lines) < 2:
            continue
        time_idx = 1 if SRT_TIME_RE.search(lines[1]) else (0 if SRT_TIME_RE.search(lines[0]) else -1)
        if time_idx == -1:
            continue
        match = SRT_TIME_RE.search(lines[time_idx])
        if not match:
            continue
        sh, sm, ss, sms, eh, em, es, ems = match.groups()
        start_sec = int(sh) * 3600 + int(sm) * 60 + int(ss) + (int(sms or 0) / 1000.0)
        end_sec = int(eh) * 3600 + int(em) * 60 + int(es) + (int(ems or 0) / 1000.0)
        text = " ".join(lines[time_idx + 1 :]).strip()
        index_val = lines[0] if time_idx == 1 and lines[0].isdigit() else str(len(entries) + 1)
        entries.append(
            {
                "index": int(index_val),
                "start": f"{int(sh):02d}:{int(sm):02d}:{int(ss):02d}",
                "end": f"{int(eh):02d}:{int(em):02d}:{int(es):02d}",
                "start_seconds": round(start_sec, 3),
                "end_seconds": round(end_sec, 3),
                "text": text,
            }
        )
    return entries


def _safe_load_json(path: Path) -> Any | None:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return None


def _scan_recordings(data_dir: Path, folder: str | None = None) -> dict[str, dict[str, Any]]:
    recordings: dict[str, dict[str, Any]] = {}
    if not data_dir.exists():
        return recordings

    folder_filter = _norm(folder.strip("/")) if folder else None

    for root, dirs, files in os.walk(data_dir):
        dirs[:] = sorted(
            d for d in dirs if not d.startswith(".") and d not in SKIP_DIRS
        )
        root_path = Path(root)
        rel_dir = root_path.relative_to(data_dir)
        rel_dir_str = "" if str(rel_dir) == "." else _norm(rel_dir.as_posix())

        if folder_filter is not None:
            if rel_dir_str != folder_filter and not rel_dir_str.startswith(folder_filter + "/"):
                continue

        for filename in sorted(files):
            if filename.startswith("."):
                continue
            norm_name = _norm(filename)
            matched_kind: str | None = None
            base_name: str | None = None
            for suffix, kind in ARTIFACT_SUFFIXES:
                if norm_name.endswith(suffix):
                    matched_kind = kind
                    base_name = norm_name[: -len(suffix)]
                    break
            if not matched_kind or not base_name:
                continue

            rec_id = f"{rel_dir_str}/{base_name}" if rel_dir_str else base_name
            file_path = root_path / filename
            stat = file_path.stat()

            rec = recordings.setdefault(
                rec_id,
                {
                    "id": rec_id,
                    "name": base_name,
                    "folder": rel_dir_str or ".",
                    "files": {},
                    "latest_mtime": 0.0,
                    "total_bytes": 0,
                },
            )
            rec["files"][matched_kind] = file_path
            rec["latest_mtime"] = max(rec["latest_mtime"], stat.st_mtime)
            rec["total_bytes"] += stat.st_size

    return recordings


def _resolve_recording(data_dir: Path, recording_id: str) -> dict[str, Any]:
    recordings = _scan_recordings(data_dir)
    target = _norm(recording_id.strip())

    if target in recordings:
        return recordings[target]

    lowered = target.casefold()
    exact_ci = [rec for rid, rec in recordings.items() if rid.casefold() == lowered]
    if len(exact_ci) == 1:
        return exact_ci[0]

    by_name = [rec for rec in recordings.values() if rec["name"].casefold() == lowered]
    if len(by_name) == 1:
        return by_name[0]
    if len(by_name) > 1:
        candidates = ", ".join(r["id"] for r in by_name)
        raise ValueError(f"Ambiguous recording_id {recording_id!r}. Matches: {candidates}")

    available = ", ".join(sorted(recordings.keys())[:15])
    raise ValueError(f"Recording not found: {recording_id!r}. Available recordings: {available}")


def _extract_snippet(text: str, match_start: int, match_end: int, radius: int = 120) -> str:
    start = max(0, match_start - radius)
    end = min(len(text), match_end + radius)
    snippet = text[start:end].replace("\n", " ").strip()
    if start > 0:
        snippet = "..." + snippet
    if end < len(text):
        snippet = snippet + "..."
    return snippet


def _best_transcript_file(files: dict[str, Path], version: str) -> tuple[str, Path] | None:
    if version == "ai_fixed":
        if "ai_fixed" in files:
            return ("ai_fixed", files["ai_fixed"])
        if "fixed" in files:
            return ("fixed", files["fixed"])
        return None
    if version == "raw":
        return ("raw", files["raw_txt"]) if "raw_txt" in files else None
    # version == "best"
    for key, label in (("ai_fixed", "ai_fixed"), ("fixed", "fixed"), ("raw_txt", "raw")):
        if key in files:
            return (label, files[key])
    return None


@mcp.tool()
def list_recordings(folder: str | None = None) -> dict[str, Any]:
    """List all ASR Studio recordings grouped by session, including available artifacts and titles.

    Args:
        folder: Optional subfolder name to filter by (e.g. "Test"). Omit to list all folders.
    """
    data_dir = _get_data_dir()
    recordings = _scan_recordings(data_dir, folder=folder)

    items: list[dict[str, Any]] = []
    for rec in sorted(recordings.values(), key=lambda r: r["latest_mtime"], reverse=True):
        files = rec["files"]
        diagram_title: str | None = None
        if "diagram" in files:
            diag = _safe_load_json(files["diagram"])
            if isinstance(diag, dict):
                diagram_title = diag.get("title")

        note_summary: dict[str, int] | None = None
        if "note" in files:
            note = _safe_load_json(files["note"])
            if isinstance(note, dict):
                note_summary = {
                    "agreed_count": len(note.get("rows") or []),
                    "action_count": len(note.get("actions") or []),
                    "pending_count": len(note.get("pending") or []),
                }

        items.append(
            {
                "id": rec["id"],
                "folder": rec["folder"],
                "modified_at": datetime.fromtimestamp(rec["latest_mtime"], tz=timezone.utc).isoformat(),
                "total_bytes": rec["total_bytes"],
                "artifacts": {
                    "raw_txt": "raw_txt" in files,
                    "srt": "srt" in files,
                    "ai_fixed": "ai_fixed" in files or "fixed" in files,
                    "ai_edits": "ai_edits" in files,
                    "note": "note" in files,
                    "diagram": "diagram" in files,
                },
                "diagram_title": diagram_title,
                "note_summary": note_summary,
            }
        )

    return {
        "data_dir": str(data_dir),
        "count": len(items),
        "recordings": items,
    }


@mcp.tool()
def get_transcript(
    recording_id: str,
    version: str = "best",
    format: str = "txt",
    start_time: str | None = None,
    end_time: str | None = None,
    offset: int = 0,
    max_chars: int = 30000,
) -> dict[str, Any]:
    """Read the transcript of a recording in plain text or timestamped SRT format.

    Args:
        recording_id: Recording ID from list_recordings (e.g. "brainstorm_datthuoc (2)" or "Test/Bản ghi mới 15").
        version: "best" (prefers AI-fixed, falls back to raw), "ai_fixed", or "raw". Used when format="txt".
        format: "txt" or "srt". Use "srt" to get timestamps or filter by start_time/end_time.
        start_time: Optional start timestamp filter for SRT (e.g. "00:05:00", "05:00", or "300").
        end_time: Optional end timestamp filter for SRT (e.g. "00:10:00", "10:00", or "600").
        offset: Character offset for pagination on long transcripts.
        max_chars: Maximum characters to return (default 30000).
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    files = rec["files"]

    if format not in ("txt", "srt"):
        raise ValueError("format must be 'txt' or 'srt'")
    if version not in ("best", "ai_fixed", "raw"):
        raise ValueError("version must be 'best', 'ai_fixed', or 'raw'")

    if format == "srt":
        if "srt" not in files:
            raise ValueError(f"Recording {rec['id']!r} does not have an .srt file.")
        raw_srt = files["srt"].read_text(encoding="utf-8", errors="replace")
        entries = _parse_srt(raw_srt)

        start_sec = _parse_timestamp_to_seconds(start_time) if start_time else None
        end_sec = _parse_timestamp_to_seconds(end_time) if end_time else None

        if start_sec is not None:
            entries = [e for e in entries if e["end_seconds"] >= start_sec]
        if end_sec is not None:
            entries = [e for e in entries if e["start_seconds"] <= end_sec]

        formatted = "\n".join(f"[{e['start']} - {e['end']}] {e['text']}" for e in entries)
        total_chars = len(formatted)
        chunk = formatted[offset : offset + max_chars]
        return {
            "recording_id": rec["id"],
            "format": "srt",
            "file": str(files["srt"]),
            "segment_count": len(entries),
            "total_chars": total_chars,
            "offset": offset,
            "truncated": (offset + max_chars) < total_chars,
            "content": chunk,
        }

    picked = _best_transcript_file(files, version)
    if not picked:
        raise ValueError(f"Recording {rec['id']!r} has no transcript matching version={version!r}.")
    resolved_version, path = picked
    text = path.read_text(encoding="utf-8", errors="replace")
    total_chars = len(text)
    chunk = text[offset : offset + max_chars]

    return {
        "recording_id": rec["id"],
        "format": "txt",
        "version": resolved_version,
        "file": str(path),
        "total_chars": total_chars,
        "offset": offset,
        "truncated": (offset + max_chars) < total_chars,
        "content": chunk,
    }


@mcp.tool(meta=view_meta)
def get_meeting_note(recording_id: str) -> dict[str, Any]:
    """Read the structured meeting note (_note.json) for a recording: discussion, agreed points, actions, and pending items.

    Args:
        recording_id: Recording ID from list_recordings.
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    files = rec["files"]

    if "note" not in files:
        raise ValueError(f"Recording {rec['id']!r} does not have a _note.json file.")

    data, revision = revisions.read(files["note"])
    if not isinstance(data, dict):
        raise ValueError(f"Failed to parse JSON in {files['note']}")

    agreed_items = []
    for row in data.get("rows") or []:
        agreed_items.append(
            {
                "title": row.get("title", ""),
                "agreed": _strip_html(row.get("agreed", "")),
                "fields": row.get("fields", {}),
                "note": row.get("note", ""),
                "uncertain": row.get("uncertain") or [],
                "evidence": row.get("evidence") or [],
            }
        )

    pending_items = []
    for item in data.get("pending") or []:
        row = item.get("row") or {}
        pending_items.append(
            {
                "title": row.get("title", ""),
                "reason": item.get("reason", ""),
                "note": row.get("note", ""),
                "uncertain": row.get("uncertain") or [],
                "evidence": row.get("evidence") or [],
            }
        )

    return {
        "recording_id": rec["id"],
        "revision": revision,
        "file": str(files["note"]),
        "used_model": data.get("usedModel"),
        "intro": data.get("intro", ""),
        "summary": data.get("summary", ""),
        "greeting": data.get("greeting", ""),
        "discussion": data.get("discussion") or [],
        "agreed_items": agreed_items,
        "actions": data.get("actions") or [],
        "pending_items": pending_items,
    }


def _expand_swimlanes(elements: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Adapt nested role lanes to the flat shapes consumed by the SVG renderer."""
    flat = []
    for group in elements:
        if not isinstance(group, dict):
            continue
        if group.get("t") != "swimlane":
            flat.append(group)
            continue
        lanes = {lane["id"]: (i, lane["label"]) for i, lane in enumerate(group["lanes"])}
        for node in group["nodes"]:
            column, role = lanes[node["lane"]]
            decision = node.get("kind") == "decision"
            flat.append({
                **node, "t": "diamond" if decision else "box",
                "x": column * 300, "y": int(node["row"]) * 160,
                "w": 240, "h": 120 if decision else 106,
                "text": f"{role}\n{node.get('text', '')}",
            })
        for edge in group["edges"]:
            flat.append({**edge, "t": "arrow", "label": edge.get("text") or edge.get("label")})
    return flat


@mcp.tool(meta=view_meta)
def get_diagram(
    recording_id: str,
    variant: str | None = None,
    include_raw_elements: bool = False,
) -> Annotated[CallToolResult, dict[str, Any]]:
    """Read the diagram metadata and flow structure (_diagram.json) for a recording.

    Args:
        recording_id: Recording ID from list_recordings.
        variant: Optional variant key (defaults to activeKey in the diagram file).
        include_raw_elements: Set true to include raw veElements/nodes/edges with coordinates.
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    files = rec["files"]

    if "diagram" not in files:
        raise ValueError(f"Recording {rec['id']!r} does not have a _diagram.json file.")

    data, revision = revisions.read(files["diagram"])
    if not isinstance(data, dict):
        raise ValueError(f"Failed to parse JSON in {files['diagram']}")

    variants = data.get("variants") or {}
    active_key = variant or data.get("activeKey")
    source = variants.get(active_key) if isinstance(variants, dict) and active_key in variants else data

    ve_elements = source.get("veElements") or data.get("veElements") or []
    nodes = source.get("nodes") or data.get("nodes") or []
    edges = source.get("edges") or data.get("edges") or []

    readable_elements = []
    for el in ve_elements:
        if not isinstance(el, dict):
            continue
        entry: dict[str, Any] = {"id": el.get("id"), "type": el.get("t")}
        if el.get("text"):
            entry["text"] = el["text"]
        if el.get("label"):
            entry["label"] = el["label"]
        if el.get("from") or el.get("to"):
            entry["from"] = el.get("from")
            entry["to"] = el.get("to")
        if any(k in entry for k in ("text", "label", "from", "to")):
            readable_elements.append(entry)

    result: dict[str, Any] = {
        "recording_id": rec["id"],
        "revision": revision,
        "file": str(files["diagram"]),
        "active_variant": active_key,
        "requested_variant": variant,
        "available_variants": list(variants.keys()) if isinstance(variants, dict) else [],
        "title": source.get("title") or data.get("title"),
        "summary": source.get("summary") or data.get("summary"),
        "caption": source.get("caption") or data.get("caption"),
        "reader": source.get("reader") or data.get("reader"),
        "assumptions": source.get("assumptions") or data.get("assumptions") or [],
        "surely_knows": source.get("surelyKnows") or data.get("surelyKnows") or [],
        "uncertainties": source.get("uncertainties") or data.get("uncertainties") or [],
        "review_notes": source.get("reviewNotes") or data.get("reviewNotes") or [],
        "elements_summary": readable_elements,
        "nodes_count": len(nodes),
        "edges_count": len(edges),
    }
    if include_raw_elements:
        result["ve_elements"] = ve_elements
        result["nodes"] = nodes
        result["edges"] = edges

    # Keep image data out of the text and structured content sent to the model.
    meta = {}
    if view_meta:
        try:
            elements = _expand_swimlanes(ve_elements)
            if not any(e.get("t") in ("box", "diamond") for e in elements if isinstance(e, dict)):
                elements = _layout_ve_elements(nodes, edges)
            svg = render_diagram_svg({"veElements": elements})
            if svg.startswith("<svg"):
                meta["diagramSvg"] = svg
        except (TypeError, ValueError, KeyError, AttributeError, OverflowError):
            # A malformed layout must not prevent reading the diagram summary.
            pass
    return CallToolResult(
        content=[TextContent(type="text", text=json.dumps(result, ensure_ascii=False, indent=2))],
        structuredContent=result,
        _meta=meta or None,
    )


@mcp.tool()
def get_ai_edits(recording_id: str) -> dict[str, Any]:
    """Read the AI transcript corrections log (_ai_fixed.json) showing original vs suggested text and reasons.

    Args:
        recording_id: Recording ID from list_recordings.
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    files = rec["files"]

    if "ai_edits" not in files:
        raise ValueError(f"Recording {rec['id']!r} does not have an _ai_fixed.json file.")

    data = _safe_load_json(files["ai_edits"])
    if not isinstance(data, dict):
        raise ValueError(f"Failed to parse JSON in {files['ai_edits']}")

    edits = data.get("edits") or []
    return {
        "recording_id": rec["id"],
        "file": str(files["ai_edits"]),
        "provider": data.get("providerName"),
        "used_context": data.get("usedContext"),
        "edit_count": len(edits),
        "edits": edits,
    }


@mcp.tool()
def search_recordings(
    query: str,
    scope: str = "all",
    folder: str | None = None,
    max_results: int = 20,
) -> dict[str, Any]:
    """Search across all recordings (transcripts, meeting notes, and diagrams) for a keyword or phrase.

    Args:
        query: Search keyword or phrase (case-insensitive, Unicode NFC-normalized).
        scope: Where to search: "all", "transcript", "note", or "diagram".
        folder: Optional subfolder filter (e.g. "Test").
        max_results: Maximum number of matches to return (default 20).
    """
    if not query or not query.strip():
        raise ValueError("query must not be empty")
    if scope not in ("all", "transcript", "note", "diagram"):
        raise ValueError("scope must be 'all', 'transcript', 'note', or 'diagram'")

    data_dir = _get_data_dir()
    recordings = _scan_recordings(data_dir, folder=folder)
    needle = _norm(query.strip()).casefold()
    matches: list[dict[str, Any]] = []

    for rec in sorted(recordings.values(), key=lambda r: r["latest_mtime"], reverse=True):
        if len(matches) >= max_results:
            break
        files = rec["files"]

        if scope in ("all", "transcript"):
            if "srt" in files:
                srt_entries = _parse_srt(files["srt"].read_text(encoding="utf-8", errors="replace"))
                for entry in srt_entries:
                    haystack = _norm(entry["text"]).casefold()
                    idx = haystack.find(needle)
                    if idx != -1:
                        matches.append(
                            {
                                "recording_id": rec["id"],
                                "source": "srt",
                                "time": entry["start"],
                                "snippet": _extract_snippet(entry["text"], idx, idx + len(needle)),
                            }
                        )
                        if len(matches) >= max_results:
                            break
            else:
                picked = _best_transcript_file(files, "best")
                if picked:
                    label, path = picked
                    text = _norm(path.read_text(encoding="utf-8", errors="replace"))
                    idx = text.casefold().find(needle)
                    if idx != -1:
                        matches.append(
                            {
                                "recording_id": rec["id"],
                                "source": f"transcript:{label}",
                                "time": None,
                                "snippet": _extract_snippet(text, idx, idx + len(needle)),
                            }
                        )

        if len(matches) >= max_results:
            break

        if scope in ("all", "note") and "note" in files:
            note = _safe_load_json(files["note"])
            if isinstance(note, dict):
                searchable_chunks: list[tuple[str, str, str | None]] = []
                for d in note.get("discussion") or []:
                    searchable_chunks.append(("note:discussion", str(d), None))
                for row in note.get("rows") or []:
                    ev = (row.get("evidence") or [{}])[0]
                    text = f"{row.get('title', '')} — {_strip_html(row.get('agreed', ''))} {row.get('note', '')}"
                    searchable_chunks.append(("note:agreed", text, ev.get("time")))
                for act in note.get("actions") or []:
                    ev = (act.get("evidence") or [{}])[0]
                    searchable_chunks.append(("note:action", str(act.get("task", "")), ev.get("time")))
                for pend in note.get("pending") or []:
                    row = pend.get("row") or {}
                    ev = (row.get("evidence") or [{}])[0]
                    text = f"{row.get('title', '')} — {pend.get('reason', '')} {row.get('note', '')}"
                    searchable_chunks.append(("note:pending", text, ev.get("time")))

                for src, text, ts in searchable_chunks:
                    norm_text = _norm(text)
                    idx = norm_text.casefold().find(needle)
                    if idx != -1:
                        matches.append(
                            {
                                "recording_id": rec["id"],
                                "source": src,
                                "time": ts,
                                "snippet": _extract_snippet(norm_text, idx, idx + len(needle)),
                            }
                        )
                        if len(matches) >= max_results:
                            break

        if len(matches) >= max_results:
            break

        if scope in ("all", "diagram") and "diagram" in files:
            diag = _safe_load_json(files["diagram"])
            if isinstance(diag, dict):
                parts = [
                    str(diag.get("title") or ""),
                    str(diag.get("summary") or ""),
                    str(diag.get("caption") or ""),
                    " ".join(str(a) for a in (diag.get("assumptions") or [])),
                ]
                active_key = diag.get("activeKey")
                variant_obj = (diag.get("variants") or {}).get(active_key) or diag
                for el in variant_obj.get("veElements") or []:
                    if isinstance(el, dict) and el.get("text"):
                        parts.append(str(el["text"]))
                combined = _norm(" | ".join(p for p in parts if p))
                idx = combined.casefold().find(needle)
                if idx != -1:
                    matches.append(
                        {
                            "recording_id": rec["id"],
                            "source": "diagram",
                            "time": None,
                            "snippet": _extract_snippet(combined, idx, idx + len(needle)),
                        }
                    )

    return {
        "query": query,
        "scope": scope,
        "count": len(matches),
        "matches": matches,
    }


@mcp.tool(meta=view_meta)
def list_action_items(
    folder: str | None = None,
    only_unassigned: bool = False,
) -> dict[str, Any]:
    """Aggregate all action items and pending decisions across all meeting notes (_note.json).

    Args:
        folder: Optional subfolder filter (e.g. "Test").
        only_unassigned: If true, return only action items with no owner assigned.
    """
    data_dir = _get_data_dir()
    recordings = _scan_recordings(data_dir, folder=folder)

    actions: list[dict[str, Any]] = []
    pending: list[dict[str, Any]] = []

    for rec in sorted(recordings.values(), key=lambda r: r["latest_mtime"], reverse=True):
        if "note" not in rec["files"]:
            continue
        try:
            note, revision = revisions.read(rec["files"]["note"])
        except (ValueError, OSError):
            continue
        if not isinstance(note, dict):
            continue

        for index, act in enumerate(note.get("actions") or []):
            if only_unassigned and act.get("owner"):
                continue
            actions.append(
                {
                    "recording_id": rec["id"],
                    "task": act.get("task", ""),
                    "action_index": index,
                    "revision": revision,
                    "done": bool(act.get("done")),
                    "owner": act.get("owner"),
                    "deadline": act.get("deadline") or act.get("due"),
                    "missing": act.get("missing") or [],
                    "evidence": act.get("evidence") or [],
                }
            )

        if not only_unassigned:
            for item in note.get("pending") or []:
                row = item.get("row") or {}
                pending.append(
                    {
                        "recording_id": rec["id"],
                        "title": row.get("title", ""),
                        "reason": item.get("reason", ""),
                        "note": row.get("note", ""),
                        "evidence": row.get("evidence") or [],
                    }
                )

    return {
        "filters": {"folder": folder, "only_unassigned": only_unassigned},
        "action_count": len(actions),
        "pending_count": len(pending),
        "actions": actions,
        "pending": pending,
    }


def _sanitize_name(name: str) -> str:
    cleaned = _norm(name.strip())
    for ext in (".txt", ".md", ".srt"):
        if cleaned.lower().endswith(ext):
            cleaned = cleaned[: -len(ext)]
    cleaned = re.sub(r'[\\/:*?"<>|\r\n]+', "_", cleaned).strip(" .")
    if not cleaned or cleaned in (".", ".."):
        raise ValueError(f"Invalid recording name: {name!r}")
    return cleaned


def _resolve_target_dir(data_dir: Path, folder: str | None) -> tuple[Path, str]:
    if not folder or not folder.strip() or folder.strip() == ".":
        return data_dir, ""
    rel = _norm(folder.strip().strip("/\\"))
    target = (data_dir / rel).resolve()
    data_root = data_dir.resolve()
    if target != data_root and data_root not in target.parents:
        raise ValueError(f"Folder escapes ASR_STUDIO_DIR: {folder!r}")
    target.mkdir(parents=True, exist_ok=True)
    return target, target.relative_to(data_root).as_posix()


def _recording_base_path(data_dir: Path, rec: dict[str, Any]) -> tuple[Path, str]:
    folder = rec["folder"]
    parent = data_dir if folder == "." else (data_dir / folder)
    return parent, rec["name"]


def _format_srt_timestamp(seconds: float) -> str:
    total_ms = int(round(seconds * 1000))
    ms = total_ms % 1000
    total_sec = total_ms // 1000
    s = total_sec % 60
    m = (total_sec // 60) % 60
    h = total_sec // 3600
    return f"{h:02d}:{m:02d}:{s:02d},{ms:03d}"


def _build_synthetic_srt(text: str, seconds_per_segment: int = 5) -> str:
    segments = [line.strip() for line in text.splitlines() if line.strip()]
    blocks: list[str] = []
    for idx, seg in enumerate(segments, start=1):
        start = _format_srt_timestamp((idx - 1) * seconds_per_segment)
        end = _format_srt_timestamp(idx * seconds_per_segment)
        blocks.append(f"{idx}\n{start} --> {end}\n{seg}")
    return "\n\n".join(blocks) + ("\n" if blocks else "")


def _layout_ve_elements(
    nodes: list[dict[str, Any]],
    edges: list[dict[str, Any]],
    has_uncertainties: bool = False,
) -> list[dict[str, Any]]:
    """Compute a clean top-to-bottom layered layout for ASR Studio veElements."""
    node_ids = [str(n["id"]) for n in nodes if isinstance(n, dict) and n.get("id")]
    indegree: dict[str, int] = {nid: 0 for nid in node_ids}
    adj: dict[str, list[str]] = defaultdict(list)

    for e in edges:
        if not isinstance(e, dict):
            continue
        src, dst = str(e.get("from", "")), str(e.get("to", ""))
        if src in indegree and dst in indegree and src != dst:
            adj[src].append(dst)
            indegree[dst] += 1

    # Assign layers via BFS from roots
    layer_of: dict[str, int] = {}
    queue: deque[str] = deque(nid for nid in node_ids if indegree[nid] == 0)
    if not queue and node_ids:
        queue.append(node_ids[0])
    for nid in queue:
        layer_of[nid] = 0

    while queue:
        cur = queue.popleft()
        cur_layer = layer_of[cur]
        for nxt in adj[cur]:
            if nxt not in layer_of:
                layer_of[nxt] = cur_layer + 1
                queue.append(nxt)

    max_layer = max(layer_of.values(), default=0)
    for nid in node_ids:
        if nid not in layer_of:
            max_layer += 1
            layer_of[nid] = max_layer

    layers: dict[int, list[dict[str, Any]]] = defaultdict(list)
    for n in nodes:
        if isinstance(n, dict) and n.get("id"):
            layers[layer_of[str(n["id"])]].append(n)

    ve_elements: list[dict[str, Any]] = []
    y_cursor = 40
    max_x_right = 320

    for layer_idx in sorted(layers.keys()):
        row_nodes = layers[layer_idx]
        x_cursor = 40
        row_height = 60
        for n in row_nodes:
            shape_type = str(n.get("type") or n.get("t") or "box")
            if shape_type not in ("box", "diamond"):
                shape_type = "box"
            text = str(n.get("text") or n.get("label") or n["id"])
            w = 180 if shape_type == "diamond" else min(280, max(180, len(text) * 7 + 40))
            h = 84 if shape_type == "diamond" else (72 if len(text) > 36 else 60)
            el: dict[str, Any] = {
                "id": str(n["id"]),
                "t": shape_type,
                "text": text,
                "x": x_cursor,
                "y": y_cursor,
                "w": w,
                "h": h,
            }
            if n.get("uncertain"):
                el["dashed"] = True
                el["color"] = "warn"
            ve_elements.append(el)
            x_cursor += w + 50
            max_x_right = max(max_x_right, x_cursor)
            row_height = max(row_height, h)
        y_cursor += row_height + 60

    for e in edges:
        if not isinstance(e, dict) or not e.get("from") or not e.get("to"):
            continue
        arrow: dict[str, Any] = {
            "t": "arrow",
            "from": str(e["from"]),
            "to": str(e["to"]),
        }
        if e.get("label"):
            arrow["label"] = str(e["label"])
        ve_elements.append(arrow)

    if has_uncertainties:
        ve_elements.append(
            {
                "t": "legend",
                "x": max_x_right + 20,
                "y": 40,
                "items": [
                    {"color": "ink", "label": "Đã chốt"},
                    {"color": "warn", "dashed": True, "label": "Cần xác nhận"},
                ],
            }
        )

    return ve_elements


def _render_note_html(value: dict[str, Any]) -> str:
    greeting = str(value.get("greeting") or "")
    intro = str(value.get("intro") or value.get("summary") or "")
    rows = value.get("rows") or []
    discussion = "".join(f"<li>{html.escape(str(item))}</li>" for item in value.get("discussion") or [])
    tasks = []
    for action in value.get("actions") or []:
        parts = [action.get("task"), action.get("owner"), action.get("deadline") or action.get("due")]
        text = " · ".join(html.escape(str(part)) for part in parts if part)
        tasks.append(f"<li>{'✓ ' if action.get('done') else ''}{text}</li>")
    action_html = "<p><b>Việc cần làm</b></p><ul>" + "".join(tasks) + "</ul>" if tasks else ""
    font = "font-family:'Times New Roman',Times,serif;font-size:11pt;"
    th_style = (
        f"background:#2F5D46;color:#ffffff;border:1px solid #2F5D46;"
        f"padding:6px 10px;text-align:left;{font}"
    )
    td_style = f"border:1px solid #d9d9d9;padding:6px 10px;vertical-align:middle;{font}"

    body_rows: list[str] = []
    for idx, row in enumerate(rows, start=1):
        bg = "#FFFFFF" if idx % 2 == 1 else "#F3F5F7"
        title = html.escape(str(row.get("title", "")))
        agreed_raw = str(row.get("agreed", ""))
        agreed_html = html.escape(agreed_raw).replace("\n", "<br>")
        for tag in ("b", "/b", "br"):
            agreed_html = agreed_html.replace(f"&lt;{tag}&gt;", f"<{tag}>")
        note_text = html.escape(str(row.get("note", ""))).replace("\n", "<br>")
        body_rows.append(
            f'<tr style="background:{bg}">'
            f'<td style="{td_style}">{idx}</td>'
            f'<td style="{td_style}">{title}</td>'
            f'<td style="{td_style}">{agreed_html}</td>'
            f'<td style="{td_style}">{note_text}</td>'
            f"</tr>"
        )

    return (
        '<!doctype html><html lang="vi"><meta charset="utf-8"><body>'
        f'<p style="{font}">{html.escape(greeting)}</p>'
        f'<p style="{font}">{html.escape(intro)}</p><ul>{discussion}</ul>'
        '<table style="border-collapse:collapse;width:100%">'
        "<thead><tr>"
        f'<th style="{th_style}">#</th>'
        f'<th style="{th_style}">Hạng mục</th>'
        f'<th style="{th_style}">Nội dung thống nhất</th>'
        f'<th style="{th_style}">Ghi chú</th>'
        "</tr></thead>"
        f"<tbody>{''.join(body_rows)}</tbody>"
        f"</table>{action_html}</body></html>"
    )


@mcp.tool()
def import_text_recording(
    name: str,
    text: str | None = None,
    file_path: str | None = None,
    folder: str | None = None,
    create_srt: bool = True,
    overwrite: bool = False,
) -> dict[str, Any]:
    """Import a plain text / markdown file (or pasted text) into ASR Studio without using Whisper.

    Creates <name>.txt (and optionally a synthetic <name>.srt so ASR Studio treats it like a recording).
    Follow up with save_ai_fixed -> save_diagram -> save_meeting_note to complete the pipeline.

    Args:
        name: Recording name (e.g. "hop-ke-hoach-q2"). Extension is stripped automatically.
        text: Raw text content to import (provide either text or file_path).
        file_path: Absolute path to a local .txt/.md file to import (provide either file_path or text).
        folder: Optional subfolder inside ASR Studio (e.g. "Test"). Omit for root folder.
        create_srt: If true (default), also generate a synthetic .srt file with line timestamps.
        overwrite: Set true to overwrite an existing recording with the same name.
    """
    if bool(text) == bool(file_path):
        raise ValueError("Provide exactly one of 'text' or 'file_path'.")

    if file_path:
        src = Path(file_path).expanduser().resolve()
        if not src.exists() or not src.is_file():
            raise ValueError(f"Source file not found: {file_path!r}")
        raw_content = src.read_text(encoding="utf-8", errors="replace")
    else:
        raw_content = text or ""

    normalized_text = _norm(raw_content).strip()
    if not normalized_text:
        raise ValueError("Imported text is empty.")

    data_dir = _get_data_dir()
    target_dir, rel_folder = _resolve_target_dir(data_dir, folder)
    base_name = _sanitize_name(name)
    txt_path = target_dir / f"{base_name}.txt"
    srt_path = target_dir / f"{base_name}.srt"

    if txt_path.exists() and not overwrite:
        raise ValueError(
            f"Recording already exists at {txt_path}. Pass overwrite=True or choose another name."
        )

    txt_path.write_text(normalized_text + "\n", encoding="utf-8")
    srt_written: str | None = None
    if create_srt:
        srt_path.write_text(_build_synthetic_srt(normalized_text), encoding="utf-8")
        srt_written = str(srt_path)

    rec_id = f"{rel_folder}/{base_name}" if rel_folder else base_name
    lines = [ln for ln in normalized_text.splitlines() if ln.strip()]
    return {
        "recording_id": rec_id,
        "txt_file": str(txt_path),
        "srt_file": srt_written,
        "line_count": len(lines),
        "char_count": len(normalized_text),
        "preview": normalized_text[:400],
        "next_steps": [
            "1. Clean text and call save_ai_fixed(recording_id, fixed_text, edits)",
            "2. Extract flow/concepts and call save_diagram(recording_id, title, summary, nodes, edges)",
            "3. Summarize discussion/decisions/actions and call save_meeting_note(recording_id, ...)",
        ],
    }


@mcp.tool()
def save_ai_fixed(
    recording_id: str,
    fixed_text: str,
    edits: list[dict[str, Any]] | None = None,
    provider_name: str = "MCP",
) -> dict[str, Any]:
    """Save cleaned/corrected transcript as <name>_ai_fixed.txt and <name>_ai_fixed.json in ASR Studio format.

    Args:
        recording_id: Recording ID returned by import_text_recording or list_recordings.
        fixed_text: The cleaned/corrected full text.
        edits: Optional list of edit records, each with {line, original, suggested, reason, time}.
        provider_name: Name of the AI/client that performed the cleanup (e.g. "Claude", "Codex", "Antigravity").
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    parent, base_name = _recording_base_path(data_dir, rec)

    fixed_txt_path = parent / f"{base_name}_ai_fixed.txt"
    fixed_json_path = parent / f"{base_name}_ai_fixed.json"

    cleaned = _norm(fixed_text).strip()
    if not cleaned:
        raise ValueError("fixed_text must not be empty.")

    fixed_txt_path.write_text(cleaned + "\n", encoding="utf-8")

    normalized_edits = []
    for i, e in enumerate(edits or [], start=1):
        if not isinstance(e, dict):
            continue
        normalized_edits.append(
            {
                "line": int(e.get("line", i)),
                "original": str(e.get("original", "")),
                "suggested": str(e.get("suggested", "")),
                "reason": str(e.get("reason", "")),
                "time": str(e.get("time", "00:00:00")),
            }
        )

    payload = {
        "edits": normalized_edits,
        "providerName": provider_name,
        "savedFileName": fixed_txt_path.name,
        "usedContext": False,
    }
    fixed_json_path.write_text(
        json.dumps(payload, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )

    return {
        "recording_id": rec["id"],
        "ai_fixed_txt": str(fixed_txt_path),
        "ai_fixed_json": str(fixed_json_path),
        "char_count": len(cleaned),
        "edit_count": len(normalized_edits),
    }


@mcp.tool()
def save_diagram(
    recording_id: str,
    title: str,
    summary: str,
    nodes: list[dict[str, Any]],
    edges: list[dict[str, Any]],
    caption: str = "",
    reader: str = "",
    assumptions: list[str] | None = None,
    surely_knows: list[str] | None = None,
    uncertainties: list[dict[str, Any]] | None = None,
    provider: str = "MCP",
    model: str = "mcp-client",
    expected_revision: str | None = None,
) -> dict[str, Any]:
    """Generate and save an ASR Studio compatible <name>_diagram.json with automatic node layout.

    Existing documents require expected_revision from get_diagram. Omit only for creation.

    Args:
        recording_id: Recording ID from import_text_recording or list_recordings.
        title: Diagram title.
        summary: Short summary of what the diagram shows.
        nodes: List of nodes: [{"id": "n1", "text": "Step 1", "type": "box"|"diamond", "uncertain": false}].
        edges: List of directed edges: [{"from": "n1", "to": "n2", "label": "optional"}].
        caption: One-sentence visual takeaway caption.
        reader: Target audience for this diagram.
        assumptions: Key assumptions made while modeling the diagram.
        surely_knows: Background knowledge the reader already knows.
        uncertainties: Open questions: [{"item": "...", "nodeId": "n3", "reason": "..."}].
        provider: Provider label (e.g. "Claude", "Codex", "Antigravity").
        model: Model identifier.
    """
    if not nodes:
        raise ValueError("nodes must contain at least one node.")

    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    parent, base_name = _recording_base_path(data_dir, rec)
    diagram_path = parent / f"{base_name}_diagram.json"

    picked = _best_transcript_file(rec["files"], "best")
    transcript_hash = ""
    if picked:
        transcript_hash = hashlib.sha256(picked[1].read_bytes()).hexdigest()[:16]

    unc_list = uncertainties or []
    ve_elements = _layout_ve_elements(nodes, edges, has_uncertainties=bool(unc_list))

    variant_body = {
        "assumptions": assumptions or [],
        "caption": caption or summary,
        "edges": [],
        "model": model,
        "nodes": [],
        "provider": provider,
        "reader": reader,
        "readerMode": "compact",
        "reviewNotes": [],
        "strategy": None,
        "summary": summary,
        "surelyKnows": surely_knows or [],
        "title": title,
        "uncertainties": unc_list,
        "uncertaintyMode": "inline",
        "veElements": ve_elements,
    }

    previous, _ = revisions.read(diagram_path)
    payload = {
        "activeKey": "auto::inline",
        **variant_body,
        "transcriptHash": transcript_hash,
        "variants": {
            **((previous or {}).get("variants") or {}),
            "auto::inline": variant_body,
        },
    }

    revision = revisions.save(diagram_path, payload, expected_revision)

    return {
        "revision": revision,
        "recording_id": rec["id"],
        "diagram_json": str(diagram_path),
        "title": title,
        "node_count": len(nodes),
        "edge_count": len(edges),
        "ve_element_count": len(ve_elements),
    }


@mcp.tool()
def save_meeting_note(
    recording_id: str,
    discussion: list[str],
    agreed_items: list[dict[str, Any]],
    actions: list[dict[str, Any]] | None = None,
    pending_items: list[dict[str, Any]] | None = None,
    intro: str = "",
    greeting: str = "",
    used_model: str = "mcp-client",
    expected_revision: str | None = None,
) -> dict[str, Any]:
    """Save structured meeting summary as <name>_note.json and <name>_note.html in ASR Studio format.

    Existing documents require expected_revision from get_meeting_note. Omit only for creation.

    Args:
        recording_id: Recording ID from import_text_recording or list_recordings.
        discussion: Bullet list of main discussion points.
        agreed_items: List of agreed points: [{"title": "...", "agreed": "...", "note": "", "uncertain": [], "evidence": [{"quote": "...", "time": "00:00:00", "seconds": 0}]}].
        actions: Optional action items: [{"task": "...", "owner": null, "deadline": null, "missing": [], "evidence": []}].
        pending_items: Optional unresolved items: [{"title": "...", "reason": "...", "note": "", "uncertain": [], "evidence": []}].
        intro: Optional opening summary paragraph.
        greeting: Optional greeting line.
        used_model: Model label that generated the note.
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    parent, base_name = _recording_base_path(data_dir, rec)
    note_json_path = parent / f"{base_name}_note.json"
    note_html_path = parent / f"{base_name}_note.html"

    rows = []
    for item in agreed_items:
        if not isinstance(item, dict):
            continue
        rows.append(
            {
                "title": str(item.get("title", "")),
                "agreed": str(item.get("agreed", "")),
                "note": str(item.get("note", "")),
                "fields": item.get("fields") if isinstance(item.get("fields"), dict) else {},
                "uncertain": list(item.get("uncertain") or []),
                "evidence": list(item.get("evidence") or []),
            }
        )

    formatted_actions = []
    for act in actions or []:
        if not isinstance(act, dict):
            continue
        owner = act.get("owner")
        deadline = act.get("deadline")
        missing = list(act.get("missing") or [])
        if not missing:
            if not owner:
                missing.append("Chưa giao người phụ trách")
            if not deadline:
                missing.append("Chưa đặt thời hạn")
        formatted_actions.append(
            {
                "task": str(act.get("task", "")),
                "done": bool(act.get("done", False)),
                "owner": owner,
                "deadline": deadline,
                "missing": missing,
                "evidence": list(act.get("evidence") or []),
            }
        )

    formatted_pending = []
    for pend in pending_items or []:
        if not isinstance(pend, dict):
            continue
        formatted_pending.append(
            {
                "reason": str(pend.get("reason", "")),
                "row": {
                    "title": str(pend.get("title", "")),
                    "agreed": "",
                    "note": str(pend.get("note", "")),
                    "fields": {},
                    "uncertain": list(pend.get("uncertain") or []),
                    "evidence": list(pend.get("evidence") or []),
                },
            }
        )

    previous, _ = revisions.read(note_json_path)
    payload = {
        **(previous or {}),
        "actions": formatted_actions,
        "discussion": [str(d) for d in discussion],
        "fallbackFrom": None,
        "greeting": greeting,
        "intro": intro,
        "pending": formatted_pending,
        "rows": rows,
        "usedModel": used_model,
    }

    revision = revisions.save(
        note_json_path, payload, expected_revision,
        _render_note_html(payload),
    )

    return {
        "revision": revision,
        "recording_id": rec["id"],
        "note_json": str(note_json_path),
        "note_html": str(note_html_path),
        "agreed_count": len(rows),
        "action_count": len(formatted_actions),
        "pending_count": len(formatted_pending),
    }


def _document_path(recording_id: str, kind: str) -> Path:
    if kind not in ("note", "diagram"):
        raise ValueError("Choose note or diagram")
    root = _get_data_dir()
    parent, base = _recording_base_path(root, _resolve_recording(root, recording_id))
    return parent / f"{base}_{kind}.json"


@mcp.tool()
def update_action(recording_id: str, action_index: int, expected_revision: str,
                  done: bool | None = None, task: str | None = None,
                  owner: str | None = None, deadline: str | None = None) -> dict[str, Any]:
    """Edit one task by zero-based index and note revision. Empty owner/deadline clears the field."""
    path = _document_path(recording_id, "note")
    value, current = revisions.read(path)
    if not value or current != expected_revision:
        raise ValueError("Conflict: reload the meeting note before updating.")
    actions = value.get("actions") or []
    if not 0 <= action_index < len(actions):
        raise ValueError("Unknown action")
    item = actions[action_index]
    if task is not None:
        if not task.strip():
            raise ValueError("Empty task")
        item["task"] = task.strip()
    if done is not None:
        item["done"] = done
    if owner is not None:
        item["owner"] = owner.strip() or None
    if deadline is not None:
        item["deadline"] = deadline.strip() or None
        item.pop("due", None)
    if owner is not None or deadline is not None:
        item["missing"] = [msg for key, msg in (
            (item.get("owner"), "Chưa giao người phụ trách"),
            (item.get("deadline") or item.get("due"), "Chưa đặt thời hạn"),
        ) if not key]
    page = _render_note_html(value)
    return {"revision": revisions.save(path, value, current, page), "action": item}


@mcp.tool()
def document_history(recording_id: str, kind: str) -> dict[str, Any]:
    """List local versions of a note or diagram, newest first. Version IDs are Unix nanoseconds."""
    path = _document_path(recording_id, kind)
    _, revision = revisions.read(path)
    versions = sorted((p.stem for p in revisions.history(path).glob("*.snapshot")
                       if p.stem.isdecimal()), key=int, reverse=True)
    return {"revision": revision, "versions": versions}


@mcp.tool()
def restore_document(recording_id: str, kind: str, version: str, expected_revision: str) -> dict[str, Any]:
    """Restore a note or diagram version from document_history. Archives current content first."""
    path = _document_path(recording_id, kind)
    if not version.isascii() or not version.isdecimal():
        raise ValueError("Invalid version")
    snapshot = json.loads((revisions.history(path) / f"{version}.snapshot").read_bytes())
    value = snapshot["data"]
    page = None
    if kind == "note":
        page = snapshot.get("html") or _render_note_html(value)
    return {"revision": revisions.save(path, value, expected_revision, page)}


@mcp.tool()
def export_goodnotes_pdf(
    recording_id: str | None = None,
    template: str = "cornell",
    page_size: str = "a4",
    orientation: str = "portrait",
    include_diagram: bool = True,
    diagram_template: str = "dot_grid",
    blank_template: bool = False,
    output_path: str | None = None,
    sync_to_icloud: bool = False,
    images: list[str] | None = None,
) -> dict[str, Any]:
    """Export a recording's summary, vector diagram, and attached slide images (or a blank paper template) to a Goodnotes-ready PDF.

    Args:
        recording_id: Recording ID from list_recordings. Required unless blank_template=True.
        template: Paper template style: "cornell", "meeting_notes", "dot_grid", "graph_paper", or "product_planning".
        page_size: Paper size: "a4", "a5", "letter", "ipad_11", or "ipad_13".
        orientation: "portrait" (default) or "landscape".
        include_diagram: If true and _diagram.json exists, add a dedicated vector diagram page.
        diagram_template: Background for the diagram page: "dot_grid" (default) or "graph_paper".
        blank_template: If true, generate an empty reusable Goodnotes paper template PDF.
        output_path: Optional custom output .pdf path. Defaults to <ASR_STUDIO_DIR>/goodnotes-exports/<name>.pdf.
        sync_to_icloud: If true and iCloud Drive is available on this machine, also copy the PDF into iCloud Drive/Goodnotes-Import for instant iPad access.
        images: Optional list of image file paths (.jpg, .png, .webp, .heic) to embed as visual slide pages in the PDF.
    """
    data_dir = _get_data_dir()
    note_data: dict[str, Any] | None = None
    diagram_data: dict[str, Any] | None = None

    if blank_template:
        title = f"{template.replace('_', ' ').title()} ({page_size.upper()})"
        default_name = f"template_{template}_{page_size}_{orientation}.pdf"
        rec_id_out: str | None = None
    else:
        if not recording_id:
            raise ValueError("recording_id is required when blank_template=False.")
        rec = _resolve_recording(data_dir, recording_id)
        rec_id_out = rec["id"]
        files = rec["files"]
        if "note" in files:
            loaded = _safe_load_json(files["note"])
            if isinstance(loaded, dict):
                note_data = loaded
        if "diagram" in files:
            loaded = _safe_load_json(files["diagram"])
            if isinstance(loaded, dict):
                diagram_data = loaded
        if not note_data and not diagram_data:
            raise ValueError(
                f"Recording {rec['id']!r} has neither _note.json nor _diagram.json to export."
            )
        title = (diagram_data or {}).get("title") or rec["name"]
        safe_base = _sanitize_name(rec["name"])
        default_name = f"{safe_base}_{template}_{page_size}.pdf"

    if output_path:
        pdf_path = Path(output_path).expanduser().resolve()
    else:
        pdf_path = data_dir / "goodnotes-exports" / default_name

    html_doc = build_goodnotes_html(
        title=title,
        template=template,
        page_size=page_size,
        orientation=orientation,
        note_data=note_data,
        diagram_data=diagram_data,
        include_diagram=include_diagram,
        diagram_template=diagram_template,
        blank_template=blank_template,
        images=images,
    )
    render_html_to_pdf(html_doc, pdf_path)

    icloud_copy: str | None = None
    if sync_to_icloud:
        import shutil
        for root_cand in (
            Path.home() / "Library" / "Mobile Documents" / "com~apple~CloudDocs",
            Path.home() / "iCloudDrive",
        ):
            if root_cand.exists():
                dest_dir = root_cand / "Goodnotes-Import"
                dest_dir.mkdir(parents=True, exist_ok=True)
                dest = dest_dir / pdf_path.name
                shutil.copy2(pdf_path, dest)
                icloud_copy = str(dest)
                break

    return {
        "recording_id": rec_id_out,
        "pdf_path": str(pdf_path),
        "icloud_path": icloud_copy,
        "size_bytes": pdf_path.stat().st_size,
        "template": template,
        "page_size": page_size,
        "orientation": orientation,
        "blank_template": blank_template,
        "included_diagram": bool(include_diagram and diagram_data and not blank_template),
        "supported_templates": list(TEMPLATE_STYLES),
        "supported_page_sizes": list(PAGE_SIZES_MM.keys()),
    }


def _asir_app_data_dir() -> Path:
    if os.name == "nt":
        appdata = os.environ.get("APPDATA")
        if appdata:
            return Path(appdata) / "com.asir.app"
        return Path.home() / "AppData" / "Roaming" / "com.asir.app"
    return Path.home() / "Library" / "Application Support" / "com.asir.app"


def _find_asir_job_id(txt_path: Path) -> int | None:
    jobs_path = _asir_app_data_dir() / "jobs.json"
    if not jobs_path.exists():
        return None
    try:
        jobs = json.loads(jobs_path.read_text(encoding="utf-8"))
    except Exception:
        return None
    target = _norm(str(txt_path.resolve()))
    for job in jobs:
        st = job.get("state") or {}
        if st.get("kind") == "done" and st.get("txt"):
            try:
                cand = _norm(str(Path(st["txt"]).resolve()))
            except Exception:
                cand = _norm(str(st["txt"]))
            if cand == target:
                return int(job["id"])
    return None


@mcp.tool()
def attach_context_files(
    recording_id: str,
    file_paths: list[str] | None = None,
    notes: str | None = None,
) -> dict[str, Any]:
    """Attach reference files (images/PDF/TXT/MD; HEIC auto-converted to JPG on macOS) and notes to a recording's A-Sir Context tab.

    Args:
        recording_id: Recording ID from list_recordings.
        file_paths: List of local file paths to attach to the recording's Ngữ cảnh (Context) tab in A-Sir.
        notes: Optional meeting/workshop notes to save in the Ghi chú cuộc họp box.
    """
    import mimetypes
    import shutil
    import subprocess
    import time

    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    txt_file = rec["files"].get("raw_txt")
    if not txt_file:
        raise ValueError(f"Recording {rec['id']!r} has no .txt file.")

    job_id = _find_asir_job_id(txt_file)
    if job_id is None:
        raise ValueError(
            f"Recording {rec['id']!r} is not yet registered in A-Sir jobs.json. Open A-Sir once to auto-discover it."
        )

    job_dir = _asir_app_data_dir() / "contexts" / f"job-{job_id}"
    files_dir = job_dir / "files"
    files_dir.mkdir(parents=True, exist_ok=True)
    meta_path = job_dir / "context.json"

    ctx: dict[str, Any] = {"notes": "", "attachments": []}
    if meta_path.exists():
        loaded = _safe_load_json(meta_path)
        if isinstance(loaded, dict):
            ctx["notes"] = str(loaded.get("notes") or "")
            ctx["attachments"] = list(loaded.get("attachments") or [])

    if notes is not None:
        ctx["notes"] = notes

    existing_names = {str(a.get("name", "")).casefold() for a in ctx["attachments"]}
    added: list[str] = []
    skipped: list[str] = []

    for idx, raw in enumerate(file_paths or [], start=1):
        src = Path(raw).expanduser().resolve()
        if not src.exists() or not src.is_file():
            skipped.append(f"{raw}: file not found")
            continue
        ext = src.suffix.lower()
        att_id = f"{int(time.time() * 1000)}-{idx}"
        if ext in (".heic", ".heif"):
            if not shutil.which("sips"):
                skipped.append(f"{src.name}: HEIC conversion requires macOS sips")
                continue
            disp_name = f"{src.stem}.jpg"
            if disp_name.casefold() in existing_names:
                skipped.append(f"{disp_name}: already attached")
                continue
            stored_file = f"{att_id}_{disp_name}"
            dst = files_dir / stored_file
            res = subprocess.run(
                ["sips", "-s", "format", "jpeg", "-Z", "1600", str(src), "--out", str(dst)],
                capture_output=True,
                timeout=25,
            )
            if res.returncode != 0 or not dst.exists():
                skipped.append(f"{src.name}: HEIC convert failed")
                continue
            mime = "image/jpeg"
        elif ext in (".png", ".jpg", ".jpeg", ".pdf", ".txt", ".md"):
            disp_name = src.name
            if disp_name.casefold() in existing_names:
                skipped.append(f"{disp_name}: already attached")
                continue
            stored_file = f"{att_id}_{disp_name}"
            dst = files_dir / stored_file
            shutil.copy2(src, dst)
            mime = mimetypes.guess_type(str(dst))[0] or "application/octet-stream"
        else:
            skipped.append(f"{src.name}: unsupported extension {ext}")
            continue

        ctx["attachments"].append(
            {
                "id": att_id,
                "name": disp_name,
                "mimeType": mime,
                "bytes": dst.stat().st_size,
                "storedFile": stored_file,
            }
        )
        existing_names.add(disp_name.casefold())
        added.append(disp_name)

    meta_path.write_text(json.dumps(ctx, ensure_ascii=False, indent=2), encoding="utf-8")
    return {
        "recording_id": rec["id"],
        "job_id": job_id,
        "context_json": str(meta_path),
        "added": added,
        "skipped": skipped,
        "total_attachments": len(ctx["attachments"]),
    }


@mcp.tool()
def export_diagram_svg(recording_id: str) -> dict[str, Any]:
    """Export a recording's _diagram.json as raw vector SVG markup ready for Goodnotes Official MCP (draw_svg_image).

    Args:
        recording_id: Recording ID from list_recordings.
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    files = rec["files"]
    if "diagram" not in files:
        raise ValueError(f"Recording {rec['id']!r} does not have a _diagram.json file.")
    diag = _safe_load_json(files["diagram"])
    if not isinstance(diag, dict):
        raise ValueError(f"Failed to parse JSON in {files['diagram']}")
    return {
        "recording_id": rec["id"],
        "title": diag.get("title") or rec["name"],
        "svg": render_diagram_svg(diag),
        "hint": "Pass 'svg' to Goodnotes Official MCP tool draw_svg_image (on Claude Desktop / Claude Web) to open and edit on a Goodnotes Whiteboard.",
    }


@mcp.tool()
def export_diagram_mermaid(recording_id: str) -> dict[str, Any]:
    """Convert a recording's _diagram.json into Mermaid flowchart syntax ready for Goodnotes Official MCP (generate_mermaid_diagram).

    Args:
        recording_id: Recording ID from list_recordings.
    """
    data_dir = _get_data_dir()
    rec = _resolve_recording(data_dir, recording_id)
    files = rec["files"]
    if "diagram" not in files:
        raise ValueError(f"Recording {rec['id']!r} does not have a _diagram.json file.")
    diag = _safe_load_json(files["diagram"])
    if not isinstance(diag, dict):
        raise ValueError(f"Failed to parse JSON in {files['diagram']}")

    return {
        "recording_id": rec["id"],
        "title": diag.get("title") or rec["name"],
        "summary": diag.get("summary") or "",
        "mermaid": diagram_to_mermaid(diag),
        "hint": "Pass 'mermaid' to Goodnotes Official MCP tool generate_mermaid_diagram to create an editable Goodnotes Whiteboard diagram.",
    }


@mcp.prompt()
def process_text_pipeline(
    source: str,
    name: str = "",
    folder: str = "",
) -> str:
    """Run the full ASR Studio text pipeline (without Whisper): import -> clean -> diagram -> summarize.

    Args:
        source: Either a local file path (.txt/.md) or raw text content to process.
        name: Target recording name (optional; derive from filename or topic if empty).
        folder: Optional subfolder inside ASR Studio (leave empty for root).
    """
    return f"""Hãy xử lý văn bản đầu vào theo đúng quy trình 4 bước của ASR Studio (không dùng Whisper) bằng các tool MCP của server `asr-studio`:

Đầu vào:
- source: {source}
- name (nếu trống hãy tự đặt ngắn gọn, rõ nghĩa): {name or "(tự đặt)"}
- folder: {folder or "(thư mục gốc)"}

Quy trình bắt buộc:
1. **Import**: Gọi `import_text_recording` (truyền `file_path` nếu `source` là đường dẫn file tồn tại, ngược lại truyền `text`).
2. **Làm sạch (Clean)**: Đọc toàn bộ văn bản gốc, sửa lỗi chính tả/dấu câu/câu cú lủng củng nhưng giữ nguyên ý và thuật ngữ chuyên môn. Gọi `save_ai_fixed` kèm danh sách các chỗ đã sửa (`edits`).
3. **Vẽ sơ đồ (Diagram)**: Trích xuất quy trình / luồng / kiến trúc chính thành danh sách `nodes` (`box` cho bước xử lý, `diamond` cho nhánh quyết định, đánh dấu `uncertain: true` nếu điểm nào chưa chốt) và `edges`, kèm `assumptions` & `uncertainties`. Gọi `save_diagram`.
4. **Tóm tắt (Meeting Note)**: Tổng hợp `discussion`, `agreed_items` (các nội dung đã chốt), `actions` (việc cần làm, owner, deadline) và `pending_items` (điểm còn mở). Gọi `save_meeting_note`.

Sau khi xong cả 4 bước, trả về bảng tóm tắt ngắn gọn kèm đường dẫn các file đã tạo."""


def main() -> None:
    import argparse

    parser = argparse.ArgumentParser(description="ASR Studio MCP Server")
    parser.add_argument(
        "--http",
        action="store_true",
        help="Run as Streamable HTTP server (for ChatGPT Web / Claude Web / Gemini Web via HTTPS tunnel).",
    )
    parser.add_argument("--host", default="127.0.0.1", help="HTTP bind host (default: 127.0.0.1)")
    parser.add_argument("--port", type=int, default=8765, help="HTTP bind port (default: 8765)")
    args, _ = parser.parse_known_args()

    if args.http:
        mcp.run(transport="streamable-http", host=args.host, port=args.port)
    else:
        mcp.run(transport="stdio")


if __name__ == "__main__":
    main()

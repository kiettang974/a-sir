"""Exercise the server over stdio without accessing real recordings."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    (root / "demo_note.json").write_text(json.dumps({
        "discussion": ["Hẹn lịch kiểm thử"],
        "rows": [{"title":"Kế hoạch","agreed":"Thứ hai","evidence":[{"time":"00:20","quote":"Đồng ý"}]}],
        "actions": [{"owner":"Lan","task":"Gửi tài liệu","deadline":"20/12"},
                    {"task":"Duyệt <img src=x>"}],
        "pending": [{"row":{"title":"Ngày bàn giao"},"reason":"Chờ phản hồi"}]
    }))
    (root / "demo_diagram.json").write_text(json.dumps({
        "title":"Phê duyệt",
        "variants":{"roles":{"veElements":[{
            "t":"swimlane","lanes":[{"id":"a","label":"A & B"}],
            "nodes":[{"id":"x","lane":"a","row":0,"text":"Bắt đầu"},
                     {"id":"y","lane":"a","row":1,"text":"Duyệt","kind":"decision"}],
            "edges":[{"from":"x","to":"y","text":"Chuyển"}]
        }]}},
        "nodes":[{"id":"a","text":"Đề xuất"},{"id":"b","text":"Duyệt","type":"diamond"}],
        "edges":[{"from":"a","to":"b"}]
    }))
    p = subprocess.Popen([sys.executable,"-B","../server.py"], text=True,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=dict(os.environ,ASR_STUDIO_DIR=directory))

    def request(i, method, **params):
        msg = dict(jsonrpc="2.0",method=method,params=params)
        if i:
            msg["id"] = i
        print(json.dumps(msg), file=p.stdin, flush=True)
        if i:
            return json.loads(p.stdout.readline())["result"]

    try:
        request(1,"initialize",protocolVersion="2025-11-25",clientInfo={"name":"test","version":"1"},
                capabilities={"extensions":{"io.modelcontextprotocol/ui":{"mimeTypes":["text/html;profile=mcp-app"]}}})
        request(None,"notifications/initialized")
        tools = request(2,"tools/list")["tools"]
        views = {t["name"]:t["_meta"]["ui"]["resourceUri"] for t in tools if "ui" in t.get("_meta",{})}
        assert set(views)=={"get_diagram","get_meeting_note","list_action_items"}
        assert len(set(views.values()))==1
        resource = request(3,"resources/read",uri=views["get_diagram"])["contents"][0]
        assert resource["mimeType"]=="text/html;profile=mcp-app"
        results = {}
        for i, name in enumerate(views,4):
            result = request(i,"tools/call",name=name,arguments={} if name=="list_action_items" else {"recording_id":"demo"})
            assert not result.get("isError"),result
            assert json.loads(result["content"][0]["text"])==result["structuredContent"]
            results[name]=result
        assert "<svg" in results["get_diagram"]["_meta"]["diagramSvg"]
        assert "diagramSvg" not in results["get_diagram"]["structuredContent"]
        roles = request(8,"tools/call",name="get_diagram",arguments={"recording_id":"demo","variant":"roles"})
        svg = roles["_meta"]["diagramSvg"]
        assert all(part in svg for part in ("A &amp; B","Bắt đầu","Chuyển","<polygon"))
        def call(name, **args):
            return request(9, "tools/call", name=name, arguments=dict(recording_id="demo", **args))

        before = results["get_meeting_note"]["structuredContent"]
        args = dict(action_index=0, expected_revision=before["revision"], done=True)
        changed = call("update_action", **args)["structuredContent"]
        assert changed["action"]["done"] and changed["action"]["owner"] == "Lan"
        page = (root / "demo_note.html").read_text()
        assert "Lan" in page and "20/12" in page and "&lt;img" in page and "<img" not in page
        assert call("update_action", **args)["isError"]
        assert call("save_meeting_note", discussion=[], agreed_items=[])["isError"]
        versions = call("document_history", kind="note")["structuredContent"]
        assert len(versions["versions"]) == 1
        restore = dict(kind="note", version=versions["versions"][0])
        assert call("restore_document", **restore, expected_revision=before["revision"])["isError"]
        call("restore_document", **restore, expected_revision=versions["revision"])
        restored = call("get_meeting_note")["structuredContent"]
        assert restored["actions"] == before["actions"]
        assert len(call("document_history", kind="note")["structuredContent"]["versions"]) == 2
        assert call("restore_document", kind="note", version="../", expected_revision=restored["revision"])["isError"]
        original = results["get_diagram"]["structuredContent"]
        diagram = dict(title="Test",summary="Demo",nodes=[{"id":"z","text":"Start"}],edges=[])
        # save_diagram uses the raw transcript to compute its fingerprint.
        (root / "demo.txt").write_text("Demo")
        saved = call("save_diagram", expected_revision=original["revision"], **diagram)["structuredContent"]
        assert call("save_diagram", expected_revision=original["revision"], **diagram)["isError"]
        versions = call("document_history", kind="diagram")["structuredContent"]
        call("restore_document", kind="diagram", version=versions["versions"][0], expected_revision=saved["revision"])
        assert call("get_diagram")["structuredContent"]["title"] == original["title"]
        print(json.dumps({"html":resource["text"],"results":results}))
    finally:
        p.terminate()
        p.wait()

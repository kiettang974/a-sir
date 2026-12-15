"""Shared sidecar protocol with asr-core/transcript.rs. JSON is authoritative."""
import hashlib
import json
import os
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path


def history(path):
    return path.parent / ".asr-history" / path.name


def read(path):
    try:
        raw = path.read_bytes()
    except FileNotFoundError:
        return None, "missing"
    value = json.loads(raw)
    if not isinstance(value, dict):
        raise ValueError("Invalid document")
    return value, hashlib.sha256(raw).hexdigest()


@contextmanager
def exclusive(folder):
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    with (folder / "lock").open("a+b") as lock:
        lock.seek(0)
        if os.name == "nt":
            import msvcrt
            msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def atomic(path, raw):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        name = Path(tmp.name)
        try:
            tmp.write(raw)
            tmp.close()
            os.replace(name, path)
        finally:
            name.unlink(missing_ok=True)


def save(path, value, expected, html=None):
    folder = history(path)
    with exclusive(folder):
        old, current = read(path)
        if current != (expected or "missing"):
            raise ValueError("Conflict: read the latest document and reconcile changes before saving with expected_revision.")
        raw = json.dumps(value, ensure_ascii=False, indent=2).encode()
        page = path.with_suffix(".html")
        prior = page.read_bytes() if html is not None and page.exists() else None
        if old == value and (html is None or prior == html.encode()):
            return current
        if old is not None:
            snapshot = {"data":old, "html":prior.decode() if prior is not None else None}
            version = time.time_ns()
            while (folder / f"{version}.snapshot").exists():
                version += 1
            atomic(folder / f"{version}.snapshot", json.dumps(snapshot, ensure_ascii=False).encode())
        if html is not None:
            atomic(page, html.encode())
        try:
            atomic(path, raw)
        except OSError:
            if html is not None:
                if prior is None:
                    page.unlink(missing_ok=True)
                else:
                    atomic(page, prior)
            raise
        return hashlib.sha256(raw).hexdigest()

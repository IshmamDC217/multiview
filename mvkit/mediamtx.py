"""MediaMTX: the RTSP server at the heart of the hub. One static binary per OS, downloaded into .multiview/bin."""
from __future__ import annotations

import json
import platform
import re
import shutil
import tarfile
import urllib.request
import zipfile
from pathlib import Path

from .util import BIN, STATE, exe, find_tool, os_name, run

RELEASES = "https://api.github.com/repos/bluenviron/mediamtx/releases/latest"
MIN_VERSION = (1, 22, 0)  # rtspTransports and moq below are unknown to older versions


def binary() -> str | None:
    return find_tool("mediamtx")


def version(path: str) -> tuple[str, tuple[int, ...] | None]:
    r = run([path, "--version"], timeout=10)
    text = (r.stdout or r.stderr).strip()
    m = re.search(r"v?(\d+)\.(\d+)\.(\d+)", text)
    return text or "unknown", (tuple(int(x) for x in m.groups()) if m else None)


def _asset_keys() -> list[str]:
    osn = {"windows": "windows", "macos": "darwin", "linux": "linux"}[os_name()]
    m = platform.machine().lower()
    if m in ("x86_64", "amd64"):
        arches = ["amd64"]
    elif m in ("arm64", "aarch64"):
        arches = ["arm64", "arm64v8"]
    elif m.startswith("armv7"):
        arches = ["armv7"]
    elif m.startswith("armv6"):
        arches = ["armv6"]
    else:
        arches = [m]
    return [f"_{osn}_{a}." for a in arches]


def install() -> str:
    """Download the latest MediaMTX release for this OS/arch. Returns the binary path."""
    req = urllib.request.Request(RELEASES, headers={"User-Agent": "multiview-installer", "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        rel = json.load(resp)
    assets = rel.get("assets", [])
    keys = _asset_keys()
    asset = next((a for k in keys for a in assets if k in a["name"] and a["name"].endswith((".tar.gz", ".zip"))), None)
    if not asset:
        raise RuntimeError(f"no MediaMTX {rel.get('tag_name')} build matching {keys}; download one by hand into {BIN}")
    dl = STATE / "downloads" / asset["name"]
    dl.parent.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(urllib.request.Request(asset["browser_download_url"], headers={"User-Agent": "multiview-installer"}), timeout=120) as resp, open(dl, "wb") as f:
        shutil.copyfileobj(resp, f)
    BIN.mkdir(parents=True, exist_ok=True)
    target = BIN / exe("mediamtx")
    if dl.name.endswith(".zip"):
        with zipfile.ZipFile(dl) as z, z.open(exe("mediamtx")) as src, open(target, "wb") as dst:
            shutil.copyfileobj(src, dst)
    else:
        with tarfile.open(dl) as t:
            member = t.getmember("mediamtx")
            with t.extractfile(member) as src, open(target, "wb") as dst:
                shutil.copyfileobj(src, dst)
    target.chmod(0o755)
    return str(target)


def write_config(path: Path, rtsp_port: int, api_port: int) -> Path:
    """Minimal config: RTSP over TCP for everyone on the LAN, API on localhost only, everything else off.

    TCP-only RTSP and no MoQ mean no fixed UDP 8000/8001 or TCP 8892 listeners, so the doctor's self-test
    hub can run beside the real one, and MoQ's self-signed certificate is never generated.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        "logLevel: info\n"
        "rtsp: yes\n"
        f"rtspAddress: :{rtsp_port}\n"
        "rtspTransports: [tcp]\n"
        "rtmp: no\n"
        "hls: no\n"
        "webrtc: no\n"
        "srt: no\n"
        "moq: no\n"
        "api: yes\n"
        f"apiAddress: 127.0.0.1:{api_port}\n"
        "paths:\n"
        "  all_others:\n"
    )
    return path


def paths(api_port: int, host: str = "127.0.0.1") -> list[dict] | None:
    """Live paths from the MediaMTX API, or None when it is not answering."""
    try:
        with urllib.request.urlopen(f"http://{host}:{api_port}/v3/paths/list", timeout=3) as resp:
            return json.load(resp).get("items", [])
    except (OSError, ValueError):
        return None


def ready_names(api_port: int) -> list[str] | None:
    items = paths(api_port)
    if items is None:
        return None
    return [p["name"] for p in items if p.get("ready")]

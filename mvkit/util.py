"""Small cross-platform helpers. Standard library only: this has to run on any OS with Python 3.9+."""
from __future__ import annotations

import os
import re
import shutil
import socket
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STATE = ROOT / ".multiview"  # gitignored: downloaded binaries, logs, doctor scratch files
BIN = STATE / "bin"
LOGS = STATE / "logs"
SCRATCH = STATE / "scratch"


def os_name() -> str:
    if sys.platform.startswith("win"):
        return "windows"
    if sys.platform == "darwin":
        return "macos"
    return "linux"


def os_release() -> dict:
    try:
        text = Path("/etc/os-release").read_text()
    except OSError:
        return {}
    out = {}
    for line in text.splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            out[k.strip()] = v.strip().strip('"')
    return out


def is_steamos() -> bool:
    return os_release().get("ID") == "steamos"


def session_type() -> str:
    """Linux display session: wayland, x11 or '' (headless / unknown)."""
    if os_name() != "linux":
        return ""
    if os.environ.get("WAYLAND_DISPLAY"):
        return "wayland"
    if os.environ.get("DISPLAY"):
        return "x11"
    return os.environ.get("XDG_SESSION_TYPE", "")


def platform_label() -> str:
    osn = os_name()
    if osn != "linux":
        return osn
    distro = os_release().get("ID", "linux")
    desk = os.environ.get("XDG_CURRENT_DESKTOP", "")
    st = session_type() or "no-display"
    if os.environ.get("GAMESCOPE_WAYLAND_DISPLAY") or "gamescope" in desk.lower():
        st += ", gamescope"
    return f"{distro}/{st}" + (f" ({desk})" if desk else "")


def exe(name: str) -> str:
    return name + ".exe" if os_name() == "windows" else name


def find_tool(name: str) -> str | None:
    """A tool on PATH, or one we downloaded into .multiview/bin."""
    local = BIN / exe(name)
    if local.exists():
        return str(local)
    return shutil.which(name)


def run(cmd, timeout: float = 30, binary: bool = False) -> subprocess.CompletedProcess:
    """Run and capture. A timeout returns code 124 instead of raising."""
    try:
        return subprocess.run(
            cmd,
            capture_output=True,
            timeout=timeout,
            **({} if binary else {"text": True, "errors": "replace"}),
        )
    except subprocess.TimeoutExpired as e:
        return subprocess.CompletedProcess(cmd, 124, e.stdout or (b"" if binary else ""), e.stderr or (b"" if binary else ""))
    except FileNotFoundError as e:
        return subprocess.CompletedProcess(cmd, 127, b"" if binary else "", str(e))


def slug(text: str) -> str:
    s = re.sub(r"[^a-z0-9-]+", "-", text.lower()).strip("-")
    return s[:32] or "device"


def hostname() -> str:
    return socket.gethostname().split(".")[0]


def tcp_open(host: str, port: int, timeout: float = 2.0) -> bool:
    try:
        with socket.create_connection((host, port), timeout=timeout):
            return True
    except OSError:
        return False


def port_free(port: int) -> bool:
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    # Like a real server (and Rust's std): ignore TIME_WAIT leftovers from a hub that just stopped.
    # Not on Windows, where SO_REUSEADDR would let us bind over a live listener.
    if os_name() != "windows":
        s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        s.bind(("0.0.0.0", port))
        return True
    except OSError:
        return False
    finally:
        s.close()


def log(msg: str) -> None:
    print(f"[multiview] {msg}", flush=True)


def tail(text: str, lines: int = 6) -> str:
    return "\n".join((text or "").strip().splitlines()[-lines:])

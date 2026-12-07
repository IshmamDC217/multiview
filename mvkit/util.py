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


# Windows: a service started with pythonw has no console, so every console child (ffmpeg, MediaMTX)
# would open its own visible window, and closing that window kills the stream. 0 elsewhere.
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)


_JOB = None


def kill_children_on_exit() -> None:
    """Windows: put this process in a job object that ends its children (ffmpeg, MediaMTX) when it ends,
    however it ends. Without it, stopping the login task or killing Python leaves them running.
    Elsewhere the service manager (systemd, launchd) already stops the whole group."""
    global _JOB
    if os_name() != "windows" or _JOB:
        return
    import ctypes
    from ctypes import wintypes

    class Basic(ctypes.Structure):
        _fields_ = [("PerProcessUserTimeLimit", ctypes.c_int64), ("PerJobUserTimeLimit", ctypes.c_int64),
                    ("LimitFlags", wintypes.DWORD), ("MinimumWorkingSetSize", ctypes.c_size_t),
                    ("MaximumWorkingSetSize", ctypes.c_size_t), ("ActiveProcessLimit", wintypes.DWORD),
                    ("Affinity", ctypes.c_size_t), ("PriorityClass", wintypes.DWORD),
                    ("SchedulingClass", wintypes.DWORD)]

    class Extended(ctypes.Structure):
        _fields_ = [("Basic", Basic), ("IoInfo", ctypes.c_uint64 * 6), ("ProcessMemoryLimit", ctypes.c_size_t),
                    ("JobMemoryLimit", ctypes.c_size_t), ("PeakProcessMemoryUsed", ctypes.c_size_t),
                    ("PeakJobMemoryUsed", ctypes.c_size_t)]

    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateJobObjectW.restype = wintypes.HANDLE
    k.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
    k.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    k.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    k.GetCurrentProcess.restype = wintypes.HANDLE
    job = k.CreateJobObjectW(None, None)
    info = Extended()
    info.Basic.LimitFlags = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    # 9 = JobObjectExtendedLimitInformation. The handle is kept open for the life of this process.
    if job and k.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info)) \
            and k.AssignProcessToJobObject(job, k.GetCurrentProcess()):
        _JOB = job


def run(cmd, timeout: float = 30, binary: bool = False) -> subprocess.CompletedProcess:
    """Run and capture. A timeout returns code 124 instead of raising."""
    try:
        return subprocess.run(
            cmd,
            capture_output=True,
            timeout=timeout,
            creationflags=NO_WINDOW,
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

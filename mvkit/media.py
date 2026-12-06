"""ffmpeg / ffprobe discovery and probing."""
from __future__ import annotations

import functools
import json
import re

from .util import find_tool, run


def ffmpeg() -> str | None:
    return find_tool("ffmpeg")


def ffprobe() -> str | None:
    return find_tool("ffprobe")


@functools.lru_cache(None)
def version() -> tuple[str, tuple[int, ...] | None]:
    """('7.1.1-1ubuntu4.2', (7, 1, 1)). Git builds have no number: (text, None)."""
    out = run([ffmpeg(), "-hide_banner", "-version"], timeout=10).stdout
    first = out.splitlines()[0] if out else ""
    m = re.search(r"version\s+(\S+)", first)
    text = m.group(1) if m else "unknown"
    n = re.match(r"n?(\d+)\.(\d+)(?:\.(\d+))?", text)
    return text, (tuple(int(x or 0) for x in n.groups()) if n else None)


@functools.lru_cache(None)
def formats() -> dict[str, str]:
    """name -> flags ('D', 'E' or 'DE') from `ffmpeg -formats` (devices included)."""
    out = run([ffmpeg(), "-hide_banner", "-formats"], timeout=10).stdout
    res: dict[str, str] = {}
    for line in out.splitlines():
        if len(line) < 5 or line[1] not in "D " or line[2] not in "E ":
            continue
        flags = (line[1] + line[2]).replace(" ", "")
        if not flags:
            continue
        for name in line[4:].split()[0].split(","):
            res[name] = res.get(name, "") + "".join(f for f in flags if f not in res.get(name, ""))
    return res


@functools.lru_cache(None)
def encoders() -> set[str]:
    out = run([ffmpeg(), "-hide_banner", "-encoders"], timeout=10).stdout
    return {p[1] for p in (line.split() for line in out.splitlines()) if len(p) > 1 and p[0].startswith("V")}


@functools.lru_cache(None)
def filters() -> set[str]:
    out = run([ffmpeg(), "-hide_banner", "-filters"], timeout=10).stdout
    return {p[1] for p in (line.split() for line in out.splitlines()) if len(p) > 2 and "->" in p[2]}


def probe(src: str, seconds: float | None = None, timeout: float = 25) -> tuple[dict | None, str]:
    """Inspect the first video stream of a file or URL. With seconds, decode that long and count frames.

    Returns ({codec, width, height, frames}, '') or (None, error text).
    """
    cmd = [ffprobe(), "-v", "error"]
    if src.startswith("rtsp://"):
        cmd += ["-rtsp_transport", "tcp", "-timeout", "5000000"]
    if seconds:
        cmd += ["-read_intervals", f"%+{seconds}", "-count_frames"]
    cmd += ["-select_streams", "v:0", "-show_entries", "stream=codec_name,width,height,nb_read_frames", "-of", "json", src]
    r = run(cmd, timeout=timeout)
    if r.returncode != 0:
        return None, (r.stderr or "").strip() or f"ffprobe exited {r.returncode}"
    try:
        streams = json.loads(r.stdout).get("streams", [])
    except ValueError:
        return None, "ffprobe returned invalid JSON"
    if not streams:
        return None, "no video stream"
    s = streams[0]
    frames = s.get("nb_read_frames")
    return {
        "codec": s.get("codec_name"),
        "width": s.get("width"),
        "height": s.get("height"),
        "frames": int(frames) if frames not in (None, "N/A") else None,
    }, ""


def luma_spread(path: str) -> int | None:
    """Brightest minus darkest pixel of a small greyscale thumbnail of the last second. ~0 means a blank frame."""
    r = run(
        [ffmpeg(), "-hide_banner", "-loglevel", "error", "-sseof", "-1", "-i", path,
         "-vf", "scale=64:36,format=gray", "-frames:v", "1", "-f", "rawvideo", "-"],
        timeout=20,
        binary=True,
    )
    if r.returncode != 0 or not r.stdout:
        return None
    return max(r.stdout) - min(r.stdout)

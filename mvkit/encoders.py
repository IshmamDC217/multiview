"""H.264 encoder selection. Hardware first, libx264 as the fallback; every candidate is proven with a real test encode."""
from __future__ import annotations

import functools
import glob
from dataclasses import dataclass, field

from . import media
from .util import os_name, run, tail

CANDIDATES = {
    "windows": ["h264_nvenc", "h264_qsv", "h264_amf", "h264_mf", "libx264"],
    "macos": ["h264_videotoolbox", "libx264"],
    "linux": ["h264_vaapi", "h264_nvenc", "h264_qsv", "libx264"],
}


@dataclass(frozen=True)
class Encoder:
    name: str
    global_args: tuple = ()  # before the inputs (device init)
    filter_tail: str = ""  # appended to the video filter chain (pixel format, GPU upload)
    args: tuple = field(default_factory=tuple)

    @property
    def hardware(self) -> bool:
        return self.name != "libx264"


def _vaapi_device() -> str:
    nodes = sorted(glob.glob("/dev/dri/renderD*"))
    return nodes[0] if nodes else "/dev/dri/renderD128"


def build(name: str, bitrate: str, fps: int) -> Encoder:
    # Low latency for every encoder: no B-frames, a keyframe every 2 s, capped rate.
    common = ("-b:v", bitrate, "-maxrate", bitrate, "-bufsize", bitrate, "-g", str(fps * 2), "-bf", "0")
    if name == "libx264":
        return Encoder(name, (), "format=yuv420p", ("-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency") + common)
    if name == "h264_vaapi":
        return Encoder(name, ("-vaapi_device", _vaapi_device()), "format=nv12,hwupload", ("-c:v", name) + common)
    if name == "h264_nvenc":
        return Encoder(name, (), "format=yuv420p", ("-c:v", name, "-preset", "p4", "-tune", "ll") + common)
    if name == "h264_qsv":
        return Encoder(name, (), "format=nv12", ("-c:v", name, "-preset", "veryfast") + common)
    if name == "h264_amf":
        return Encoder(name, (), "format=nv12", ("-c:v", name, "-usage", "lowlatency") + common)
    if name == "h264_mf":
        return Encoder(name, (), "format=nv12", ("-c:v", name, "-hw_encoding", "1") + common)
    if name == "h264_videotoolbox":
        return Encoder(name, (), "format=nv12", ("-c:v", name, "-realtime", "1") + common)
    # Unknown name from config: pass it straight through.
    return Encoder(name, (), "format=yuv420p", ("-c:v", name) + common)


def test(enc: Encoder, width: int, height: int, fps: int) -> tuple[bool, str]:
    cmd = [media.ffmpeg(), "-hide_banner", "-loglevel", "error", *enc.global_args,
           "-f", "lavfi", "-i", f"testsrc2=size={width}x{height}:rate={fps}", "-t", "1",
           "-vf", enc.filter_tail or "null", *enc.args, "-f", "null", "-"]
    r = run(cmd, timeout=30)
    return r.returncode == 0, tail(r.stderr, 3)


@functools.lru_cache(None)
def pick(preference: str, bitrate: str, fps: int, width: int, height: int) -> tuple[Encoder | None, list[str]]:
    """First encoder that really works. Returns (encoder or None, notes on the ones that failed)."""
    names = CANDIDATES[os_name()] if preference == "auto" else [preference]
    available = media.encoders()
    notes = []
    for name in names:
        if name not in available:
            if preference != "auto":
                notes.append(f"{name}: not in this ffmpeg build")
            continue
        enc = build(name, bitrate, fps)
        ok, err = test(enc, width, height, fps)
        if ok:
            return enc, notes
        notes.append(f"{name}: {err or 'test encode failed'}")
    return None, notes

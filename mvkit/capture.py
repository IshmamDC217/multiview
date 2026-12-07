"""Screen capture recipes per platform, and the capture -> encode pipeline that senders and the doctor share.

A recipe either gives ffmpeg input args (ffmpeg grabs the screen itself) or a command that writes raw
or encoded video to stdout, which ffmpeg then reads from a pipe. Everything after capture is identical
on every platform: letterbox to the sender size, pin the frame rate, encode H.264, publish.
"""
from __future__ import annotations

import json
import os
import shlex
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

from . import media
from .encoders import Encoder
from .util import NO_WINDOW, find_tool, os_name, run, session_type


@dataclass
class Recipe:
    id: str
    desc: str
    input_args: list = field(default_factory=list)  # ffmpeg grabs directly
    pipe_cmd: list | str | None = None  # or: a producer writing to stdout (str = run via shell)
    pipe_format: str = "nut"
    pre_filter: str = ""
    needs: list = field(default_factory=list)  # tools that must exist (beyond ffmpeg)

    def missing(self) -> list[str]:
        return [t for t in self.needs if not find_tool(t)]


def _hypr_first_output() -> str | None:
    if not find_tool("hyprctl"):
        return None
    r = run(["hyprctl", "monitors", "-j"], timeout=5)
    try:
        mons = json.loads(r.stdout)
        focused = [m for m in mons if m.get("focused")]
        return (focused or mons)[0]["name"]
    except (ValueError, IndexError, KeyError):
        return None


def recipes(cfg: dict) -> list[Recipe]:
    """Candidate recipes for this device, best first. Custom config wins outright."""
    s = cfg["sender"]
    fps, w, h, disp = s["fps"], s["width"], s["height"], s["display"]

    if s.get("capture_input"):
        return [Recipe("custom-input", "ffmpeg input args from multiview.local.json", list(s["capture_input"]),
                       pre_filter=s.get("pre_filter", ""))]
    if s.get("capture_cmd"):
        cmd = s["capture_cmd"].format(fps=fps, width=w, height=h)
        return [Recipe("custom-pipe", "capture_cmd from multiview.local.json", pipe_cmd=cmd,
                       pipe_format=s.get("pipe_format") or "nut", pre_filter=s.get("pre_filter", ""))]

    out: list[Recipe] = []
    osn = os_name()
    if osn == "windows":
        idx = disp or 0
        out.append(Recipe("windows-ddagrab", "DXGI desktop duplication (GPU, ffmpeg 6+)",
                          ["-f", "lavfi", "-i", f"ddagrab=output_idx={idx}:framerate={fps}:draw_mouse=1"],
                          pre_filter="hwdownload,format=bgra"))
        out.append(Recipe("windows-gdigrab", "GDI screen grab (slower fallback)",
                          ["-f", "gdigrab", "-framerate", str(fps), "-draw_mouse", "1", "-i", "desktop"]))
    elif osn == "macos":
        out.append(Recipe("macos-avfoundation", "AVFoundation screen capture (needs Screen Recording permission)",
                          ["-f", "avfoundation", "-capture_cursor", "1", "-framerate", str(fps),
                           "-i", f"Capture screen {disp or 0}:none"]))
    else:
        st = session_type()
        if st == "wayland":
            output = disp or _hypr_first_output()
            cmd = ["wf-recorder", "-y", *(["-o", str(output)] if output else []), "-r", str(fps), "-D",
                   "-F", f"scale={w}:{h}:force_original_aspect_ratio=decrease",
                   "-c", "rawvideo", "-x", "bgr0", "-m", "nut", "-f", "/dev/stdout"]
            out.append(Recipe("wlroots-wf-recorder", "wlr-screencopy via wf-recorder (Hyprland, Sway, river...)",
                              pipe_cmd=cmd, needs=["wf-recorder"]))
        if st == "x11" and os.environ.get("DISPLAY"):
            out.append(Recipe("x11grab", "X11 screen grab",
                              ["-f", "x11grab", "-framerate", str(fps), "-draw_mouse", "1", "-i", os.environ["DISPLAY"]]))
    if s["capture"] != "auto":
        out = [r for r in out if r.id == s["capture"]]
    return out


def normalize_filter(cfg: dict, recipe: Recipe, enc: Encoder) -> str:
    s = cfg["sender"]
    w, h, fps = s["width"], s["height"], s["fps"]
    norm = (f"scale={w}:{h}:force_original_aspect_ratio=decrease,"
            f"pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,fps={fps}")
    return ",".join(p for p in (recipe.pre_filter, norm, enc.filter_tail) if p)


def ffmpeg_cmd(cfg: dict, recipe: Recipe, enc: Encoder, output: list, seconds: float | None = None) -> list:
    inp = recipe.input_args if not recipe.pipe_cmd else ["-f", recipe.pipe_format, "-i", "pipe:0"]
    cmd = [media.ffmpeg(), "-hide_banner", "-loglevel", "warning", *enc.global_args, *inp, "-an",
           "-vf", normalize_filter(cfg, recipe, enc), *enc.args]
    if seconds:
        cmd += ["-t", str(seconds)]
    return cmd + output


def rtsp_output(url: str) -> list:
    return ["-f", "rtsp", "-rtsp_transport", "tcp", url]


class Pipeline:
    """Producer (optional) piped into ffmpeg. Stop with .stop(); .wait() returns ffmpeg's exit code."""

    def __init__(self, cfg: dict, recipe: Recipe, enc: Encoder, output: list, seconds: float | None = None,
                 stderr=None):
        self.producer = None
        stdin = None
        if recipe.pipe_cmd:
            shell = isinstance(recipe.pipe_cmd, str)
            self.producer = subprocess.Popen(recipe.pipe_cmd, shell=shell, stdout=subprocess.PIPE,
                                             stderr=subprocess.DEVNULL, creationflags=NO_WINDOW)
            stdin = self.producer.stdout
        self.cmd = ffmpeg_cmd(cfg, recipe, enc, output, seconds)
        self.proc = subprocess.Popen(self.cmd, stdin=stdin if stdin else subprocess.DEVNULL,
                                     stdout=subprocess.DEVNULL, stderr=stderr or subprocess.PIPE,
                                     text=True, errors="replace", creationflags=NO_WINDOW)
        if self.producer:
            self.producer.stdout.close()  # ffmpeg owns the read end now

    def wait(self, timeout: float | None = None) -> int:
        try:
            code = self.proc.wait(timeout=timeout)
        finally:
            self._stop_producer()
        return code

    def stderr_text(self) -> str:
        try:
            return self.proc.stderr.read() if self.proc.stderr else ""
        except (OSError, ValueError):
            return ""

    def _stop_producer(self):
        if self.producer and self.producer.poll() is None:
            self.producer.terminate()
            try:
                self.producer.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.producer.kill()

    def stop(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        self._stop_producer()


def test_capture(cfg: dict, recipe: Recipe, enc: Encoder, path: Path, seconds: float = 3.0) -> tuple[dict | None, str]:
    """Record `seconds` through the real pipeline into a local file and probe it."""
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.unlink()
    p = Pipeline(cfg, recipe, enc, ["-y", str(path)], seconds=seconds)
    try:
        code = p.wait(timeout=seconds + 20)
    except subprocess.TimeoutExpired:
        p.stop()
        return None, "capture did not finish in time (producer stalled?)"
    err = p.stderr_text()
    if code != 0 or not path.exists():
        return None, (err.strip().splitlines() or [f"ffmpeg exited {code}"])[-1]
    info, perr = media.probe(str(path), seconds=seconds + 5)
    return info, perr


def describe(recipe: Recipe) -> str:
    cmd = recipe.pipe_cmd if recipe.pipe_cmd else recipe.input_args
    shown = cmd if isinstance(cmd, str) else shlex.join(str(c) for c in cmd)
    return f"{recipe.id}: {recipe.desc}\n    {shown}"

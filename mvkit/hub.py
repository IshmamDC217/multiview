"""The hub: MediaMTX receives every device's stream, a compositor ffmpeg tiles the live ones into `wall`.

The compositor is restarted whenever the set of live devices changes (a device joins or drops), so the grid
always fits who is connected. Viewers (TV, a PC on HDMI, anything with mpv) just play rtsp://hub:8554/wall.
"""
from __future__ import annotations

import math
import subprocess
import threading
import time
from pathlib import Path

from . import discovery, encoders, media, mediamtx
from .util import LOGS, NO_WINDOW, STATE, log, run

BG = "0x05060c"
EMPTY = "0x0b0f17"


def grid(n: int) -> tuple[int, int]:
    """Columns x rows for n tiles: 1, 2x1, 2x2, 3x2, 3x3, 4x3, 4x4."""
    n = max(1, n)
    cols = math.ceil(math.sqrt(n))
    rows = math.ceil(n / cols)
    return cols, rows


def order(names: list[str], preferred: list[str], max_tiles: int) -> list[str]:
    devices = [n for n in names if n != "wall" and not n.startswith("_")]
    first = [n for n in preferred if n in devices]
    rest = sorted(n for n in devices if n not in first)
    return (first + rest)[:max_tiles]


def labels_supported() -> bool:
    if "drawtext" not in media.filters():
        return False
    r = run([media.ffmpeg(), "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=s=64x64",
             "-frames:v", "1", "-vf", "drawtext=text=x:fontsize=12", "-f", "null", "-"], timeout=15)
    return r.returncode == 0


def compositor_cmd(cfg: dict, names: list[str], enc: encoders.Encoder, rtsp_port: int, labels: bool) -> list:
    w = cfg["wall"]
    W, H, fps = w["width"], w["height"], w["fps"]
    cols, rows = grid(len(names))
    tw, th = (W // cols) & ~1, (H // rows) & ~1

    cmd = [media.ffmpeg(), "-hide_banner", "-loglevel", "warning", *enc.global_args]
    for name in names:
        cmd += ["-rtsp_transport", "tcp", "-timeout", "5000000", "-fflags", "nobuffer", "-flags", "low_delay",
                "-i", f"rtsp://127.0.0.1:{rtsp_port}/{name}"]

    def label(text: str, size: int) -> str:
        if not labels:
            return ""
        return (f",drawtext=text='{text}':x=14:y=h-th-12:fontsize={size}:fontcolor=white@0.85"
                f":box=1:boxcolor=black@0.45:boxborderw=6")

    parts, tiles = [], []
    for i, name in enumerate(names):
        parts.append(f"[{i}:v]scale={tw}:{th}:force_original_aspect_ratio=decrease,"
                     f"pad={tw}:{th}:(ow-iw)/2:(oh-ih)/2:color={BG},setsar=1,fps={fps}"
                     f"{label(name, max(14, th // 24))}[t{i}]")
        tiles.append(f"[t{i}]")
    for j in range(len(names), cols * rows):
        waiting = label("waiting for devices", max(16, th // 20)) if not names else ""
        parts.append(f"color=c={EMPTY}:s={tw}x{th}:r={fps}{waiting}[e{j}]")
        tiles.append(f"[e{j}]")
    if len(tiles) == 1:
        parts.append(f"{tiles[0]}null[wall]")
    else:
        layout = "|".join(f"{(k % cols) * tw}_{(k // cols) * th}" for k in range(len(tiles)))
        parts.append(f"{''.join(tiles)}xstack=inputs={len(tiles)}:layout={layout}:fill={BG}[wall]")
    parts.append(f"[wall]{enc.filter_tail or 'null'}[out]")

    return cmd + ["-filter_complex", ";".join(parts), "-map", "[out]", "-an", *enc.args,
                  "-f", "rtsp", "-rtsp_transport", "tcp", f"rtsp://127.0.0.1:{rtsp_port}/wall"]


class Hub:
    def __init__(self, cfg: dict, rtsp_port: int | None = None, api_port: int | None = None,
                 beacon: bool = True, tag: str = "hub"):
        self.cfg = cfg
        self.rtsp = rtsp_port or cfg["ports"]["rtsp"]
        self.api = api_port or cfg["ports"]["api"]
        self.beacon = beacon
        self.tag = tag
        self.stop_event = threading.Event()
        self.mtx: subprocess.Popen | None = None
        self.comp: subprocess.Popen | None = None
        self.current: list[str] | None = None
        self.restarts = 0
        self.enc: encoders.Encoder | None = None
        self.labels = False

    # -- lifecycle -------------------------------------------------------------------------------
    def start(self) -> None:
        binary = mediamtx.binary()
        if not binary:
            raise RuntimeError("MediaMTX not found: run `python3 multiview.py install-hub`")
        w = self.cfg["wall"]
        self.enc, notes = encoders.pick(w["encoder"], w["bitrate"], w["fps"], w["width"], w["height"])
        if not self.enc:
            raise RuntimeError("no working H.264 encoder: " + "; ".join(notes))
        self.labels = bool(w["labels"]) and labels_supported()
        LOGS.mkdir(parents=True, exist_ok=True)
        conf = mediamtx.write_config(STATE / f"mediamtx-{self.tag}.yml", self.rtsp, self.api)
        self.mtx_log = open(LOGS / f"mediamtx-{self.tag}.log", "w")
        # cwd = .multiview: MediaMTX writes files next to itself (e.g. a self-signed auto.crt/auto.key).
        self.mtx = subprocess.Popen([binary, str(conf)], stdout=self.mtx_log, stderr=subprocess.STDOUT, cwd=str(STATE),
                                    creationflags=NO_WINDOW)
        deadline = time.monotonic() + 15
        while mediamtx.paths(self.api) is None:
            if self.mtx.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError(f"MediaMTX did not start; see {LOGS / f'mediamtx-{self.tag}.log'}")
            time.sleep(0.3)
        if self.beacon:
            threading.Thread(target=discovery.beacon_loop, daemon=True,
                             args=(self.stop_event, self.cfg["ports"]["beacon"], self.rtsp)).start()

    def stop(self) -> None:
        self.stop_event.set()
        for p in (self.comp, self.mtx):
            if p and p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    p.kill()

    # -- compositor ------------------------------------------------------------------------------
    def live(self) -> list[str] | None:
        names = mediamtx.ready_names(self.api)
        if names is None:
            return None
        w = self.cfg["wall"]
        return order(names, w["order"], w["max_tiles"])

    def _start_compositor(self, names: list[str]) -> None:
        if self.comp and self.comp.poll() is None:
            self.comp.terminate()
            try:
                self.comp.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.comp.kill()
        cmd = compositor_cmd(self.cfg, names, self.enc, self.rtsp, self.labels)
        logf = open(LOGS / f"compositor-{self.tag}.log", "a")
        logf.write(f"\n--- {time.strftime('%H:%M:%S')} tiles={names or ['(none)']}\n")
        logf.flush()
        self.comp = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=logf,
                                     creationflags=NO_WINDOW)
        self.current = names
        self.restarts += 1

    def step(self) -> None:
        """One supervision tick: (re)start the compositor if the live set changed or it died."""
        names = self.live()
        if names is None:
            return
        dead = self.comp is None or self.comp.poll() is not None
        if dead or names != self.current:
            if self.tag == "hub":
                log(f"wall: {', '.join(names) if names else 'no devices yet'} ({self.enc.name})")
            self._start_compositor(names)
            # A fresh compositor needs a moment to open its inputs; don't thrash.
            self.stop_event.wait(2)

    def run_forever(self, interval: float = 2.0) -> None:
        while not self.stop_event.is_set():
            if self.mtx and self.mtx.poll() is not None:
                raise RuntimeError("MediaMTX exited; see .multiview/logs")
            self.step()
            self.stop_event.wait(interval)


def serve(cfg: dict) -> int:
    hub = Hub(cfg)
    try:
        hub.start()
    except RuntimeError as e:
        log(str(e))
        return 1
    log(f"hub up: senders publish to rtsp://<this-host>:{hub.rtsp}/<name>, viewers play rtsp://<this-host>:{hub.rtsp}/wall")
    log(f"encoder {hub.enc.name}, labels {'on' if hub.labels else 'off'}, beacon on udp/{cfg['ports']['beacon']}")
    try:
        hub.run_forever()
    except KeyboardInterrupt:
        pass
    except RuntimeError as e:
        log(str(e))
        return 1
    finally:
        hub.stop()
    return 0

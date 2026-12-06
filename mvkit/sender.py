"""Sender: capture this screen and publish it to the hub, reconnecting forever."""
from __future__ import annotations

import time

from . import capture, discovery, encoders
from .util import LOGS, SCRATCH, log, tail


def choose(cfg: dict, quick: bool = True) -> tuple[capture.Recipe | None, encoders.Encoder | None, list[str]]:
    """First recipe + encoder pair that produces real frames on this device."""
    s = cfg["sender"]
    enc, notes = encoders.pick(s["encoder"], s["bitrate"], s["fps"], s["width"], s["height"])
    if not enc:
        return None, None, ["no working H.264 encoder"] + notes
    for r in capture.recipes(cfg):
        if r.missing():
            notes.append(f"{r.id}: missing {', '.join(r.missing())}")
            continue
        info, err = capture.test_capture(cfg, r, enc, SCRATCH / f"choose-{r.id}.mkv", seconds=1.5 if quick else 3)
        if info and (info.get("frames") or 0) > 0:
            return r, enc, notes
        notes.append(f"{r.id}: {err or 'no frames'}")
    return None, enc, notes or ["no capture recipe for this platform; see docs/SPEC.md (Custom capture)"]


def run(cfg: dict) -> int:
    recipe, enc, notes = choose(cfg)
    for n in notes:
        log(n)
    if not recipe:
        log("cannot capture this screen; run `python3 multiview.py doctor --role sender`")
        return 1
    log(f"capture {recipe.id}, encoder {enc.name}, {cfg['sender']['width']}x{cfg['sender']['height']}@{cfg['sender']['fps']}")
    backoff = 2
    p = None
    try:
        while True:
            hub = discovery.resolve_hub(cfg)
            if not hub:
                log("no hub found yet (hub_host=auto); retrying")
                time.sleep(backoff)
                continue
            url = f"rtsp://{hub[0]}:{hub[1]}/{cfg['name']}"
            log(f"publishing {url}")
            started = time.monotonic()
            # ffmpeg's stderr goes to a file: a pipe nobody reads would fill up and stall a long run.
            LOGS.mkdir(parents=True, exist_ok=True)
            logpath = LOGS / "sender.log"
            with open(logpath, "a") as logf:
                p = capture.Pipeline(cfg, recipe, enc, capture.rtsp_output(url), stderr=logf)
                code = p.wait()
            err = tail(logpath.read_text(errors="replace"), 3)
            log(f"stream ended (ffmpeg {code}){': ' + err if err else ''}; reconnecting")
            # Back off only when it fails fast (hub down); a long healthy run resets it.
            backoff = 2 if time.monotonic() - started > 30 else min(backoff * 2, 30)
            time.sleep(backoff)
    except KeyboardInterrupt:
        if p:
            p.stop()
        return 0

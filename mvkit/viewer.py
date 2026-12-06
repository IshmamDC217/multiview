"""Viewer: play the hub's wall full screen on this device (e.g. a PC plugged into the TV over HDMI)."""
from __future__ import annotations

import subprocess
import time

from . import discovery
from .util import find_tool, log


def player(cfg: dict) -> str | None:
    pref = cfg["viewer"]["player"]
    if pref != "auto":
        return pref if find_tool(pref) else None
    return next((p for p in ("mpv", "ffplay") if find_tool(p)), None)


def player_cmd(cfg: dict, url: str, fullscreen: bool = True) -> list:
    p = player(cfg)
    screen = cfg["viewer"]["screen"]
    if p == "mpv":
        cmd = [find_tool("mpv"), url, "--profile=low-latency", "--untimed", "--no-cache", "--rtsp-transport=tcp",
               "--no-audio", "--osd-level=0", "--no-osc", "--really-quiet", "--title=multiview"]
        if fullscreen:
            cmd.append("--fs")
        if screen is not None:
            cmd.append(f"--fs-screen={screen}")
        return cmd
    cmd = [find_tool("ffplay"), "-hide_banner", "-loglevel", "warning", "-fflags", "nobuffer", "-flags", "low_delay",
           "-framedrop", "-rtsp_transport", "tcp", "-an", "-autoexit", "-window_title", "multiview"]
    if fullscreen:
        cmd.append("-fs")
    return cmd + [url]


def run(cfg: dict, once: bool = False, fullscreen: bool = True) -> int:
    if not player(cfg):
        log("no player: install mpv (preferred) or ffplay")
        return 1
    try:
        while True:
            hub = discovery.resolve_hub(cfg)
            if not hub:
                log("no hub found yet; retrying")
                time.sleep(3)
                continue
            url = f"rtsp://{hub[0]}:{hub[1]}/wall"
            log(f"playing {url}")
            subprocess.call(player_cmd(cfg, url, fullscreen))
            if once:
                return 0
            log("player exited; reopening in 3 s (Ctrl+C to stop)")
            time.sleep(3)
    except KeyboardInterrupt:
        return 0

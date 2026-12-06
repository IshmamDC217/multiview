"""Settings: built-in defaults, overlaid by multiview.local.json (per device, gitignored), then CLI flags."""
from __future__ import annotations

import copy
import json
import re

from .util import ROOT, hostname, slug

LOCAL = ROOT / "multiview.local.json"

DEFAULTS: dict = {
    # Stream name for this device. Becomes the RTSP path and the label on the wall. Default: hostname.
    "name": "",
    # Where the hub is: a hostname / IP (a Tailscale name works too), or "auto" to find it by LAN beacon.
    "hub_host": "auto",
    "ports": {"rtsp": 8554, "api": 9997, "beacon": 47800},
    "sender": {
        "width": 960,
        "height": 540,
        "fps": 30,
        "bitrate": "3M",
        "encoder": "auto",  # or an ffmpeg encoder name, e.g. h264_nvenc
        "capture": "auto",  # or a recipe id from `python3 multiview.py info`
        "display": None,  # monitor index / output name; None = primary
        # Escape hatches for platforms without a built-in recipe (see docs/SPEC.md, "Custom capture"):
        "capture_input": None,  # list of ffmpeg input args, e.g. ["-f", "kmsgrab", "-i", "-"]
        "capture_cmd": None,  # shell command writing video to stdout ({fps} {width} {height} placeholders)
        "pipe_format": "nut",  # container capture_cmd writes
        "pre_filter": "",  # ffmpeg filters applied before scaling, e.g. "hwdownload,format=bgra"
    },
    "wall": {
        "width": 1920,
        "height": 1080,
        "fps": 30,
        "bitrate": "8M",
        "encoder": "auto",
        "order": [],  # device names to place first, left to right, top to bottom
        "labels": True,
        "max_tiles": 16,
    },
    "viewer": {"player": "auto", "screen": None},
}

NAME_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,31}$")
RESERVED = {"wall"}


def _merge(base: dict, over: dict) -> dict:
    for k, v in over.items():
        if isinstance(v, dict) and isinstance(base.get(k), dict):
            _merge(base[k], v)
        else:
            base[k] = v
    return base


def load(overrides: dict | None = None) -> tuple[dict, list[str]]:
    """Returns (config, problems). Problems are human-readable; empty means valid."""
    cfg = copy.deepcopy(DEFAULTS)
    problems: list[str] = []
    if LOCAL.exists():
        try:
            _merge(cfg, json.loads(LOCAL.read_text()))
        except (OSError, ValueError) as e:
            problems.append(f"{LOCAL.name} is not valid JSON: {e}")
    if overrides:
        _merge(cfg, {k: v for k, v in overrides.items() if v is not None})
    if not cfg["name"]:
        cfg["name"] = slug(hostname())
    name = cfg["name"]
    if not NAME_RE.match(name) or name in RESERVED:
        problems.append(f"name {name!r} must be lowercase letters, digits and dashes (max 32), not starting with '_' and not 'wall'")
    for section, keys in (("sender", ("width", "height", "fps")), ("wall", ("width", "height", "fps"))):
        for k in keys:
            v = cfg[section][k]
            if not isinstance(v, int) or v <= 0 or (k != "fps" and v % 2):
                problems.append(f"{section}.{k} must be a positive{' even' if k != 'fps' else ''} integer, got {v!r}")
    return cfg, problems

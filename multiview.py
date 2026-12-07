#!/usr/bin/env python3
"""multiview: share any number of screens into one tiled wall on a TV.

  python3 multiview.py info                       what this device has (platform, encoders, capture recipes)
  python3 multiview.py doctor --role sender       acceptance checks (see docs/SPEC.md); add --final when done
  python3 multiview.py send                       publish this screen to the hub (runs forever, reconnects)
  python3 multiview.py install-hub                download MediaMTX into .multiview/bin
  python3 multiview.py hub                        run the hub (MediaMTX + wall compositor + LAN beacon)
  python3 multiview.py view                       play the wall full screen on this device
  python3 multiview.py discover                   listen for a hub beacon on the LAN

Common flags: --name NAME, --hub HOST (overrides multiview.local.json for this run).
"""
from __future__ import annotations

import argparse
import sys

if sys.version_info < (3, 9):
    sys.exit("multiview needs Python 3.9 or newer")

from mvkit import capture, config, discovery, encoders, hub, media, mediamtx, sender, util, viewer  # noqa: E402
from mvkit.util import log, platform_label  # noqa: E402


def overrides(a: argparse.Namespace) -> dict:
    return {"name": getattr(a, "name", None), "hub_host": getattr(a, "hub", None)}


def load(a) -> dict:
    cfg, problems = config.load(overrides(a))
    for p in problems:
        log(f"config: {p}")
    if problems:
        sys.exit(1)
    return cfg


def cmd_info(a) -> int:
    cfg, problems = config.load(overrides(a))
    print(f"platform   {platform_label()}")
    print(f"name       {cfg['name']}")
    print(f"hub_host   {cfg['hub_host']}")
    for p in problems:
        print(f"config     PROBLEM: {p}")
    ff = media.ffmpeg()
    print(f"ffmpeg     {media.version()[0] + ' at ' + ff if ff else 'NOT FOUND'}")
    if ff:
        s = cfg["sender"]
        enc, notes = encoders.pick(s["encoder"], s["bitrate"], s["fps"], s["width"], s["height"])
        print(f"encoder    {enc.name if enc else 'NONE WORKS'}")
        for n in notes:
            print(f"           tried {n}")
    print("capture recipes (best first):")
    rs = capture.recipes(cfg)
    for r in rs:
        miss = r.missing()
        print(f"  {capture.describe(r)}" + (f"\n    MISSING: {', '.join(miss)}" if miss else ""))
    if not rs:
        print("  none built in for this platform: see docs/SPEC.md, 'Custom capture'")
    mtx = mediamtx.binary()
    print(f"mediamtx   {mediamtx.version(mtx)[0] + ' at ' + mtx if mtx else 'not installed (only the hub needs it)'}")
    print(f"player     {viewer.player(cfg) or 'none (only viewers need mpv/ffplay)'}")
    return 0


def cmd_doctor(a) -> int:
    from mvkit import doctor
    return doctor.main(a.role, overrides(a), a.final, a.json)


def cmd_send(a) -> int:
    util.kill_children_on_exit()
    return sender.run(load(a))


def cmd_hub(a) -> int:
    util.kill_children_on_exit()
    return hub.serve(load(a))


def cmd_view(a) -> int:
    return viewer.run(load(a), once=a.once, fullscreen=not a.window)


def cmd_install_hub(a) -> int:
    try:
        path = mediamtx.install()
    except Exception as e:  # network, GitHub rate limit, unknown arch
        log(f"install failed: {e}")
        return 1
    log(f"installed {mediamtx.version(path)[0]} at {path}")
    return 0


def cmd_discover(a) -> int:
    cfg, _ = config.load(overrides(a))
    found = discovery.discover(cfg["ports"]["beacon"], timeout=a.timeout)
    if not found:
        log(f"no hub beacon heard on udp/{cfg['ports']['beacon']} within {a.timeout:.0f} s")
        return 1
    print(f"hub {found[2]} at {found[0]}, rtsp port {found[1]}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(prog="multiview", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def add(name, fn, help):
        p = sub.add_parser(name, help=help)
        p.add_argument("--name", help="device / stream name (default: hostname)")
        p.add_argument("--hub", help="hub host or IP (default: from config, else LAN beacon)")
        p.set_defaults(fn=fn)
        return p

    add("info", cmd_info, "show what this device has")
    d = add("doctor", cmd_doctor, "run the acceptance checks from docs/SPEC.md")
    d.add_argument("--role", required=True, choices=["sender", "hub", "viewer"])
    d.add_argument("--final", action="store_true", help="also require the installed service to be live; skips become failures")
    d.add_argument("--json", action="store_true", help="machine-readable output")
    add("send", cmd_send, "publish this screen to the hub")
    add("hub", cmd_hub, "run the hub")
    v = add("view", cmd_view, "play the wall")
    v.add_argument("--once", action="store_true", help="exit when the player closes instead of reopening")
    v.add_argument("--window", action="store_true", help="windowed instead of full screen")
    add("install-hub", cmd_install_hub, "download MediaMTX")
    x = add("discover", cmd_discover, "listen for a hub beacon")
    x.add_argument("--timeout", type=float, default=6.0)

    a = ap.parse_args()
    return a.fn(a)


if __name__ == "__main__":
    sys.exit(main())

# multiview spec

This is the contract every device must meet. A device is **done** when

```
python3 multiview.py doctor --role <role> --final
```

exits 0 and prints `Result: READY`. Every requirement below names the doctor check that proves it. If
a requirement has no check, it says how to verify it by hand.

## Architecture

```
 sender (any OS) ──RTSP/TCP──┐
 sender (any OS) ──RTSP/TCP──┤      ┌──────────── hub ─────────────┐
 sender (any OS) ──RTSP/TCP──┼────▶ │ MediaMTX :8554                │ ──RTSP──▶ viewer: PC on HDMI (mpv)
 sender (any OS) ──RTSP/TCP──┘      │ compositor ffmpeg → /wall     │ ──RTSP──▶ viewer: Fire TV (FireHome)
                                    │ UDP beacon :47800 (LAN)       │
                                    └───────────────────────────────┘
```

* **Sender**: captures its own screen, publishes `rtsp://HUB:8554/<name>`.
* **Hub**: runs MediaMTX, and a compositor that tiles every live sender into one 1920x1080 stream at
  `rtsp://HUB:8554/wall`. When a device joins or drops, the grid re-lays out (1, 2x1, 2x2, 3x2, 3x3,
  4x3, 4x4) within a few seconds.
* **Viewer**: plays `/wall` full screen. Any PC with mpv (e.g. the hub itself plugged into the TV over
  HDMI), or the Fire TV via FireHome.

A device can hold more than one role (the planned Windows PC is hub + sender + viewer). Run doctor
once per role.

There is no fixed list of devices. Any machine that passes the sender checks joins the wall.

## The stream contract

Everything a sender publishes must match this, whatever tool produces it:

| Property | Value |
|---|---|
| Transport | RTSP over TCP, published to `rtsp://HUB:8554/<name>` |
| Codec | H.264, **no B-frames**, keyframe every 2 s |
| Size / rate | `sender.width` x `sender.height` @ `sender.fps` (default 960x540 @ 30), letterboxed, square pixels |
| Bitrate | `sender.bitrate` (default 3M) |
| Audio | none |
| Name | lowercase `a-z0-9-`, max 32, unique on the hub, not `wall`, not starting `_` (reserved for tests) |

`mvkit/capture.py` already builds this from any capture source. You only have to supply the capture
part (see Custom capture).

## Ports

| Port | Proto | Where | Who opens it |
|---|---|---|---|
| 8554 | TCP | hub, LAN | senders publish, viewers play |
| 9997 | TCP | hub, localhost only | MediaMTX API (the hub reads it) |
| 47800 | UDP broadcast | LAN | hub sends beacons; senders/viewers with `hub_host: "auto"` listen |
| 18554, 19997 | TCP | hub, localhost | doctor's throwaway self-test hub |

Beacons do not cross subnets, VPNs or Tailscale. Off-LAN devices set `hub_host` to the hub's address
(a Tailscale MagicDNS name works).

## Configuration

Built-in defaults live in `mvkit/config.py`. Per-device settings go in **`multiview.local.json`** at
the repo root. It is gitignored: never commit it, never put device-specific values in tracked files.
Only write the keys you change:

```json
{
  "name": "win",
  "hub_host": "auto",
  "sender": { "encoder": "auto", "display": null }
}
```

All keys: see `DEFAULTS` in `mvkit/config.py`. `multiview.example.json` shows the common ones.

## Requirements

### Common (every role)

| ID | Requirement | Check |
|---|---|---|
| C1 | Python 3.9+ runs `multiview.py` (stdlib only, no pip packages) | doctor C1 |
| C2 | Config is valid; `name` is unique across your devices | doctor C2 (uniqueness: by hand) |
| C3 | `ffmpeg` and `ffprobe` 5+ (6+ recommended) on PATH **or** in `.multiview/bin/` | doctor C3 |
| C4 | ffmpeg can read/write RTSP and has `lavfi` and `xstack` | doctor C4 |
| C5 | A working H.264 encoder; hardware preferred. libx264 passes with a WARN | doctor C5 |

### Sender

| ID | Requirement | Check |
|---|---|---|
| S1 | A capture recipe grabs this device's main screen | doctor S1 |
| S2 | Capture + encode keeps up: ≥80% of expected frames in 3 s, at exactly the sender size | doctor S2 |
| S3 | The picture is real (not a flat colour from a missing permission) | doctor S3 (WARN only: a genuinely black screen is legal) |
| S4 | The hub is found and its RTSP port reachable | doctor S4 |
| S5 | A test stream published to `/_doctor-<name>` reads back from the hub as H.264 at full rate | doctor S5 |
| S6 | The installed sender service is live at `/<name>` | doctor S6 (`--final` makes it required) |

### Hub

| ID | Requirement | Check |
|---|---|---|
| H1 | MediaMTX 1.22+ (`python3 multiview.py install-hub` downloads it into `.multiview/bin`) | doctor H1 |
| H2 | Ports 8554 and 9997 are free, or held by this hub | doctor H2 |
| H3 | Self-test: 3 synthetic senders become a 1920x1080 wall at full frame rate | doctor H3 |
| H4 | Self-test: when one drops, the wall re-lays out and keeps streaming | doctor H4 |
| H5 | The firewall allows inbound TCP 8554 from the LAN | doctor H5 on Windows; by hand elsewhere (`docs/platforms/`) |
| H6 | The installed hub service is serving `/wall` | doctor H6 (`--final` makes it required) |

### Viewer

| ID | Requirement | Check |
|---|---|---|
| V1 | mpv (preferred) or ffplay installed | doctor V1 |
| V2 | The hub is found and reachable | doctor V2 |
| V3 | `/wall` decodes | doctor V3 |
| V4 | Full screen on the TV's display, reopens by itself if the stream restarts | by hand: run `python3 multiview.py view`, restart the hub, the picture must come back within ~10 s |

### Running for real

| ID | Requirement | Check |
|---|---|---|
| R-AUTO | Each role this device holds starts at login and restarts if it dies, using the OS's own service manager (recipes in `docs/platforms/`). Senders must start inside the graphical session, because capture needs the display | doctor S6 / H6 with `--final`; then reboot once and check again |
| R-SLEEP | The device must not sleep while it is meant to be on the wall (screen blanking is fine on most OSes; system sleep kills the stream) | by hand |

## Custom capture (any OS without a built-in recipe)

Built-in recipes: Windows (`ddagrab`, `gdigrab`), macOS (`avfoundation`), Linux X11 (`x11grab`), Linux
Wayland on wlroots compositors such as Hyprland or Sway (`wf-recorder`). Run `python3 multiview.py
info` to see which apply.

Anything else (GNOME/KDE Wayland, SteamOS Game Mode, a Raspberry Pi console, ...) needs one of these in
`multiview.local.json`:

* **`sender.capture_input`**: ffmpeg input args, when ffmpeg can grab the screen itself.
  Example: `["-f", "kmsgrab", "-i", "-"]` with `"pre_filter": "hwdownload,format=bgr0"`.
* **`sender.capture_cmd`**: a shell command that writes video to **stdout** in the container named by
  `sender.pipe_format` (default `nut`; `matroska` and `mpegts` also work). `{fps}`, `{width}`,
  `{height}` are substituted. Raw frames are fine: the sender re-encodes. Example:
  `"gst-launch-1.0 -q pipewiresrc path=42 ! videoconvert ! videoscale ! video/x-raw,format=BGRx,width={width},height={height} ! matroskamux streamable=true ! fdsink fd=1"`
  with `"pipe_format": "matroska"`.

Then doctor S1 to S3 must pass. If the recipe would help other machines of the same kind, add it to
`recipes()` in `mvkit/capture.py` and its notes to `docs/platforms/`, and tell the user, so they can
commit it and `git pull` it everywhere.

## Rules for an agent setting up a device

1. Read this file and the matching `docs/platforms/*.md`. Run `python3 multiview.py info`.
2. Install what is missing using the OS's normal package manager, or drop static ffmpeg/MediaMTX
   binaries into `.multiview/bin/` when the system is read-only (SteamOS) or you lack admin rights.
3. Iterate on `doctor --role <role>` until every local check passes. Exit 2 (hub checks skipped) is
   fine until the hub exists.
4. Install the service (R-AUTO), then `doctor --role <role> --final` until it exits 0.
5. **Do not edit checks in `mvkit/doctor.py` to make them pass**, or loosen the stream contract. If a
   check is wrong for a legitimate reason, stop and explain it to the user.
6. Device-specific settings go only in `multiview.local.json`. Do not commit; tell the user what you
   changed in tracked files.

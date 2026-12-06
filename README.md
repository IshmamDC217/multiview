# multiview

Put any number of computers' screens on one TV, tiled. Every machine pulls this repo; one of them runs
the hub.

- **Senders** capture their screen and publish it to the hub (H.264 over RTSP).
- **The hub** tiles every live sender into one 1080p stream, re-laying out as devices come and go.
- **Viewers** show that stream full screen (a PC on the TV's HDMI, or the Fire TV).

Needs only Python 3.9+ and ffmpeg on each device (the hub also downloads MediaMTX).

## Quick start

```sh
# on the hub machine
python3 multiview.py install-hub
python3 multiview.py doctor --role hub
python3 multiview.py hub

# on each machine whose screen should be on the wall
python3 multiview.py doctor --role sender
python3 multiview.py send

# on the machine connected to the TV
python3 multiview.py view
```

On Windows use `py` instead of `python3`.

## Setting up a new device with Claude

Open Claude Code in this repo on the new device and say which role(s) it has, e.g. "set this up as a
sender". `CLAUDE.md` points it at `docs/SPEC.md`, the requirements and the checks that prove them; it
installs what is missing and stops when `doctor --role <role> --final` passes.

Per-device settings live in `multiview.local.json` (gitignored); see `multiview.example.json`.

## Desktop app (in progress)

`app/` is the Tauri 2 desktop app (Rust + Svelte). One layout, three looks picked by OS: Night glass on
Windows, Control room on Linux and everything else, Daylight on macOS (switchable in the app). It runs
on fake data for now; the Rust core that replaces the Python CLI comes next.

```sh
cd app && npm install && npm run tauri dev
```

## Docs

- `docs/SPEC.md`: architecture, stream contract, ports, requirements and checks
- `docs/platforms/`: per-OS notes (install, capture, autostart, firewall)

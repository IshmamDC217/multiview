# SteamOS (Steam Deck or SteamOS PC)

The hardest platform: read-only root filesystem, and two different display modes. **Nothing here has
been verified on a real SteamOS device yet**; treat the commands as starting points, and record what
actually works back in this file.

## Install without touching the read-only root

- Python 3 ships with SteamOS (`python3 --version`).
- ffmpeg: download a **static** Linux build (x86_64) and put `ffmpeg` and `ffprobe` in
  `.multiview/bin/` (the app looks there before PATH). Check it has `rtsp`, `xstack` and an H.264
  encoder with `python3 multiview.py doctor --role sender`.
- Do not `steamos-readonly disable` / pacman: updates wipe it.

## Encoder

The Deck's AMD APU supports VA-API: `h264_vaapi` should pass C5 if the static ffmpeg was built with
VA-API. If not, libx264 (C5 WARN) is acceptable at 960x540.

## Capture

**Desktop Mode** (KDE Plasma, Wayland): no built-in recipe. The portal route: a `capture_cmd` using
GStreamer `pipewiresrc` fed by the KDE screencast portal, or gpu-screen-recorder (Flathub
`com.dec05eba.gpu_screen_recorder`) with `-w portal`, writing to stdout. The portal asks permission once.

**Game Mode** (gamescope): gamescope publishes its composited output as a PipeWire video node, usually
named `gamescope`. Find it with `pw-dump | grep -i gamescope` or `pw-cli ls Node`. Then try:

```json
{
  "sender": {
    "capture_cmd": "gst-launch-1.0 -q pipewiresrc path=<node-id> do-timestamp=true ! videoconvert ! videoscale ! video/x-raw,format=BGRx,width={width},height={height} ! matroskamux streamable=true ! fdsink fd=1",
    "pipe_format": "matroska"
  }
}
```

If `gst-launch-1.0` or `pipewiresrc` is not available on the host, try it from inside a Flatpak
that ships GStreamer, or fall back to Desktop Mode only. Game Mode capture passing S1 to S3 is the
goal; if it cannot be made to work, stop and tell the user (the hardware fallback is an HDMI cable
to a quad multiviewer).

## Autostart (R-AUTO)

A systemd **user** service in `~/.config/systemd/user/` (lives in /home, survives updates). Game Mode
runs as the same `deck` user, so the PipeWire node is reachable from a user service.

```ini
[Unit]
Description=multiview sender
After=pipewire.service

[Service]
ExecStart=/usr/bin/python3 %h/multiview/multiview.py send
Restart=always
RestartSec=5

[Install]
WantedBy=default.target
```

```sh
systemctl --user daemon-reload && systemctl --user enable --now multiview-send
```

## Sleep (R-SLEEP)

A Deck suspends on idle and when the power button is tapped. While it is on the wall, keep it plugged
in and turn off "suspend when idle" in Settings > Power.

# Linux (desktop distros)

For SteamOS see `steamos.md`.

## Install (Debian/Ubuntu names; use the distro's equivalents)

```sh
sudo apt install python3 ffmpeg mpv
sudo apt install wf-recorder          # wlroots Wayland (Hyprland, Sway, river)
sudo apt install intel-media-va-driver # or mesa-va-drivers (AMD): makes h264_vaapi work
```

No sudo? Put static `ffmpeg`/`ffprobe` builds in `.multiview/bin/`.

## Capture by session type

| Session | Recipe | Notes |
|---|---|---|
| X11 | `x11grab` | built in to ffmpeg |
| Wayland, wlroots (Hyprland, Sway) | `wlroots-wf-recorder` | output auto-picked on Hyprland (focused monitor); else set `sender.display` to the output name (`wlr-randr`) |
| Wayland, GNOME / KDE | none built in | needs the screencast portal: write a `capture_cmd` (e.g. gpu-screen-recorder with `-w portal`, or GStreamer `pipewiresrc`); the portal asks for permission once, so pick "remember" |

## Encoder

`h264_vaapi` (Intel/AMD, needs the VA driver), `h264_nvenc` (NVIDIA proprietary driver), then
`libx264`. `vainfo` shows whether VA-API works.

## Autostart (R-AUTO)

Capture needs the graphical session's environment (`WAYLAND_DISPLAY` / `DISPLAY`). Two ways:

**Compositor autostart** (simplest on Hyprland), in `hyprland.conf`:

```
exec-once = python3 ~/Documents/PersonalDevelopment/multiview/multiview.py send
```

(no auto-restart: the sender itself reconnects forever, so it only matters if Python crashes.)

**systemd user service** (restarts on crash), `~/.config/systemd/user/multiview-send.service`:

```ini
[Unit]
Description=multiview sender
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart=/usr/bin/python3 %h/Documents/PersonalDevelopment/multiview/multiview.py send
Restart=always
RestartSec=5

[Install]
WantedBy=graphical-session.target
```

```sh
systemctl --user daemon-reload && systemctl --user enable --now multiview-send
```

On Hyprland the session environment must reach systemd: add
`exec-once = dbus-update-activation-environment --systemd WAYLAND_DISPLAY XDG_CURRENT_DESKTOP HYPRLAND_INSTANCE_SIGNATURE`
to `hyprland.conf` (many setups already have it). A hub or viewer service is the same with `hub` / `view`.

## Firewall (hub)

`sudo ufw allow 8554/tcp` (or firewalld: `sudo firewall-cmd --add-port=8554/tcp --permanent && sudo firewall-cmd --reload`).
Senders on `hub_host: auto` with a firewall also need `47800/udp` in.

## Sleep (R-SLEEP)

Laptops: do not let lid close / idle suspend while on the wall (`systemd-inhibit` or the DE's power
settings). Screen blanking is fine with wlroots capture but the tile shows black.

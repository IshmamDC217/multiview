# macOS

## Install

```sh
xcode-select --install        # gives python3 (or: brew install python)
brew install ffmpeg           # has videotoolbox, rtsp, drawtext
brew install mpv              # viewer only
```

## Capture and the Screen Recording permission

`macos-avfoundation` uses "Capture screen 0". macOS gates it behind **Screen Recording** permission,
granted to the app that launched ffmpeg:

- From a terminal: grant it to Terminal / iTerm / the Claude app in System Settings > Privacy &
  Security > Screen & System Audio Recording, then restart that app.
- Without permission, capture either fails (S1) or records only the wallpaper / black (S3 WARN).
- List screens: `ffmpeg -f avfoundation -list_devices true -i ""`; set `"sender": {"display": 1}` for
  "Capture screen 1".

## Encoder

`h264_videotoolbox`: hardware on every Mac; libx264 is the fallback.

## Autostart (R-AUTO)

A LaunchAgent (runs in the user's GUI session). Permission is the tricky part: launchd starts
`/usr/bin/python3` (or Homebrew's python), so **that binary** needs Screen Recording permission. Add it
by hand with the + button in the Privacy pane (Cmd+Shift+G to type the path), or approve the prompt
the first time the agent runs.

`~/Library/LaunchAgents/dev.multiview.send.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>dev.multiview.send</string>
  <key>ProgramArguments</key>
  <array><string>/opt/homebrew/bin/python3</string><string>/Users/YOU/multiview/multiview.py</string><string>send</string></array>
  <key>WorkingDirectory</key><string>/Users/YOU/multiview</string>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>/opt/homebrew/bin:/usr/bin:/bin</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardErrorPath</key><string>/tmp/multiview-send.log</string>
</dict></plist>
```

```sh
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/dev.multiview.send.plist
launchctl kickstart -k gui/$(id -u)/dev.multiview.send
```

## Firewall

If the macOS firewall is on and this Mac is the hub, allow incoming connections for the python binary
(System Settings > Network > Firewall > Options).

## Sleep (R-SLEEP)

Capture stops while the display sleeps or the Mac is locked. Either accept a frozen tile, or
`caffeinate -d` alongside the sender, or set display sleep to Never while it is on the wall.

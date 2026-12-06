# Windows

Planned roles for the main Windows PC: **hub + sender + viewer** (plugged into the TV over HDMI).

## Install

```powershell
winget install Python.Python.3.12
winget install Gyan.FFmpeg          # full build: ddagrab, nvenc/qsv/amf, rtsp, drawtext
winget install mpv                  # viewer only (or: scoop install mpv)
```

Open a new terminal so PATH picks them up, then `py multiview.py info`.

## Capture

- `windows-ddagrab` (default): DXGI desktop duplication, ffmpeg 6+. Cheap, GPU side.
- `windows-gdigrab`: fallback, more CPU.
- UAC prompts and the lock screen capture as black: expected (S3 may WARN while locked).
- Multiple monitors: `"sender": {"display": 1}` picks the second output.

## Encoder

`auto` tries `h264_nvenc` (NVIDIA), `h264_qsv` (Intel), `h264_amf` (AMD), `h264_mf`, then `libx264`.
If the GPU one fails C5, update the GPU driver first.

## Firewall (hub)

Run once in an **admin** terminal (doctor H5 checks for this rule name):

```powershell
netsh advfirewall firewall add rule name=multiview-rtsp dir=in action=allow protocol=TCP localport=8554
```

Senders and viewers using `hub_host: "auto"` also need inbound UDP 47800 for the beacon:

```powershell
netsh advfirewall firewall add rule name=multiview-beacon dir=in action=allow protocol=UDP localport=47800
```

The first time Python listens, Windows may also pop up its own "allow access" dialog: allow on Private
networks. Check that the home network is set to **Private**, not Public.

## Autostart (R-AUTO)

Use Task Scheduler at logon, one task per role, with `pythonw.exe` so no console window stays open.
The task must run as the logged-in user, **only when the user is logged on** (capture needs the desktop).

```powershell
$repo = "$HOME\multiview"   # adjust
$py = (Get-Command pythonw).Source
foreach ($role in "hub","send","view") {
  $a = New-ScheduledTaskAction -Execute $py -Argument "`"$repo\multiview.py`" $role" -WorkingDirectory $repo
  $t = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
  $s = New-ScheduledTaskSettingsSet -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -ExecutionTimeLimit 0 -AllowStartIfOnBatteries
  Register-ScheduledTask -TaskName "multiview-$role" -Action $a -Trigger $t -Settings $s -Force
}
Start-ScheduledTask multiview-hub; Start-ScheduledTask multiview-send; Start-ScheduledTask multiview-view
```

Drop the roles this machine does not have. For the viewer, set `"viewer": {"screen": N}` if the TV
is not the primary display.

## Sleep (R-SLEEP)

Settings > System > Power: "When plugged in, put my device to sleep after" = Never. Screen off is fine.

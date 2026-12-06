"""Acceptance checks. Each check id matches a requirement in docs/SPEC.md.

Exit codes: 0 = every check passed; 1 = something failed; 2 = local checks passed but hub checks were skipped
(no hub reachable yet). A device is done when `doctor --role <role> --final` exits 0.
"""
from __future__ import annotations

import json
import subprocess
import sys
import time
from dataclasses import asdict, dataclass

from . import capture, config, discovery, encoders, media, mediamtx, viewer
from .hub import Hub
from .util import SCRATCH, os_name, platform_label, port_free, run, tcp_open

PASS, WARN, FAIL, SKIP = "PASS", "WARN", "FAIL", "SKIP"


@dataclass
class Result:
    id: str
    status: str
    title: str
    detail: str = ""
    fix: str = ""


class Doctor:
    def __init__(self, cfg: dict, problems: list[str], role: str, final: bool):
        self.cfg, self.problems, self.role, self.final = cfg, problems, role, final
        self.results: list[Result] = []
        self.hub: tuple[str, int] | None = None

    def add(self, id: str, status: str, title: str, detail: str = "", fix: str = "") -> bool:
        r = Result(id, status, title, detail, fix)
        self.results.append(r)
        if not self.json:
            print(f"  {status:4}  {id:4} {title}" + (f"  ({detail})" if detail and status == PASS else ""), flush=True)
            if status != PASS and detail:
                for line in detail.splitlines():
                    print(f"              {line}")
            if status in (FAIL, WARN) and fix:
                print(f"              fix: {fix}")
        return status in (PASS, WARN)

    # -- common ----------------------------------------------------------------------------------
    def common(self) -> bool:
        v = sys.version_info
        self.add("C1", PASS if v >= (3, 9) else FAIL, f"Python {v.major}.{v.minor}.{v.micro}", fix="install Python 3.9+")
        if self.problems:
            self.add("C2", FAIL, "configuration", "\n".join(self.problems), fix="edit multiview.local.json")
        else:
            self.add("C2", PASS, "configuration", f"name={self.cfg['name']} hub_host={self.cfg['hub_host']}")

        if not media.ffmpeg() or not media.ffprobe():
            self.add("C3", FAIL, "ffmpeg and ffprobe on PATH", "not found",
                     fix="install ffmpeg 6+ (see docs/platforms/)")
            return False
        text, num = media.version()
        if num and num < (5, 0, 0):
            self.add("C3", FAIL, f"ffmpeg {text}", "version 5+ required (6+ recommended)", fix="upgrade ffmpeg")
            return False
        self.add("C3", PASS if num else WARN, f"ffmpeg {text}", media.ffmpeg(),
                 fix="" if num else "could not read a version number; fine for git builds")

        fmts = media.formats()
        missing = [f for f, need in (("rtsp", "DE"), ("lavfi", "D")) if not all(c in fmts.get(f, "") for c in need)]
        if "xstack" not in media.filters():
            missing.append("xstack filter")
        self.add("C4", FAIL if missing else PASS, "ffmpeg has RTSP in/out, lavfi and xstack",
                 f"missing: {', '.join(missing)}" if missing else "", fix="use a full ffmpeg build")
        if missing:
            return False

        section = self.cfg["wall" if self.role == "hub" else "sender"]
        enc, notes = encoders.pick(section["encoder"], section["bitrate"], section["fps"], section["width"], section["height"])
        if not enc:
            self.add("C5", FAIL, "H.264 encoder", "\n".join(notes), fix="install an ffmpeg build with libx264 or a GPU encoder")
            return False
        self.add("C5", PASS if enc.hardware else WARN, f"H.264 encoder {enc.name}",
                 "hardware" if enc.hardware else "software only: works, but costs CPU",
                 fix="" if enc.hardware else "install GPU drivers / an ffmpeg build with your GPU's encoder" + (
                     f" (tried: {'; '.join(notes)})" if notes else ""))
        self.enc = enc
        return True

    # -- hub address (senders and viewers) -------------------------------------------------------
    def find_hub(self, id: str) -> bool:
        self.hub = discovery.resolve_hub(self.cfg, timeout=6)
        if not self.hub:
            how = "no beacon heard on udp/{}".format(self.cfg["ports"]["beacon"]) if self.cfg["hub_host"] == "auto" \
                else f"{self.cfg['hub_host']} did not resolve"
            self.add(id, FAIL if self.final else SKIP, "hub address", how,
                     fix="start the hub, or set hub_host in multiview.local.json (beacons do not cross subnets/VPNs)")
            return False
        if not tcp_open(self.hub[0], self.hub[1], timeout=3):
            self.add(id, FAIL if self.final else SKIP, f"hub RTSP port {self.hub[0]}:{self.hub[1]}", "not reachable",
                     fix="check the hub is running and its firewall allows TCP {}".format(self.hub[1]))
            self.hub = None
            return False
        self.add(id, PASS, "hub reachable", f"rtsp://{self.hub[0]}:{self.hub[1]}")
        return True

    # -- sender ----------------------------------------------------------------------------------
    def sender(self) -> None:
        recipes = capture.recipes(self.cfg)
        if not recipes:
            self.add("S1", FAIL, "capture recipe for this platform", platform_label(),
                     fix="no built-in recipe: write sender.capture_input or sender.capture_cmd (docs/SPEC.md, Custom capture)")
            return
        usable = [r for r in recipes if not r.missing()]
        if not usable:
            self.add("S1", FAIL, "capture recipe for this platform",
                     "\n".join(f"{r.id}: needs {', '.join(r.missing())}" for r in recipes), fix="install the missing tool")
            return
        s = self.cfg["sender"]
        chosen, info, errs = None, None, []
        for r in usable:
            info, err = capture.test_capture(self.cfg, r, self.enc, SCRATCH / f"doctor-{r.id}.mkv", seconds=3)
            if info and info.get("frames"):
                chosen = r
                break
            errs.append(f"{r.id}: {err or 'no frames'}")
        if not chosen:
            self.add("S1", FAIL, "screen capture", "\n".join(errs),
                     fix="see docs/platforms/ for this OS; permissions are the usual cause")
            return
        self.add("S1", PASS, "screen capture", chosen.id)

        expected = s["fps"] * 3
        frames = info.get("frames") or 0
        size_ok = (info.get("width"), info.get("height")) == (s["width"], s["height"])
        rate_ok = frames >= expected * 0.8
        self.add("S2", PASS if size_ok and rate_ok else FAIL, "capture keeps up in real time",
                 f"{frames}/{expected} frames at {info.get('width')}x{info.get('height')}",
                 fix="lower sender.fps or sender size, or use a hardware encoder")

        spread = media.luma_spread(str(SCRATCH / f"doctor-{chosen.id}.mkv"))
        if spread is None:
            self.add("S3", WARN, "captured picture has content", "could not analyse the recording")
        elif spread < 8:
            self.add("S3", WARN, "captured picture has content", "frame is one flat colour (blank, locked, or no permission?)",
                     fix="if the screen really shows something, grant screen-capture permission; see docs/platforms/")
        else:
            self.add("S3", PASS, "captured picture has content", f"luma spread {spread}")

        if not self.find_hub("S4"):
            self.add("S5", SKIP, "publish to hub", "no hub")
            self.add("S6", FAIL if self.final else SKIP, "this device is live on the hub", "no hub")
            return

        # S5: publish a short test stream under a private name and read it back from the hub.
        url = f"rtsp://{self.hub[0]}:{self.hub[1]}/_doctor-{self.cfg['name']}"
        p = capture.Pipeline(self.cfg, chosen, self.enc, capture.rtsp_output(url), seconds=12)
        try:
            time.sleep(4)
            got, err = media.probe(url, seconds=3, timeout=15)
        finally:
            p.stop()
        good = bool(got) and got.get("codec") == "h264" and (got.get("frames") or 0) >= s["fps"]
        self.add("S5", PASS if good else FAIL, "publish to hub and read back",
                 f"{got}" if got else (err or "nothing came back"),
                 fix="check firewalls between this device and the hub; see the hub's .multiview/logs")

        # S6: the real, autostarted sender is publishing under this device's name.
        live, _ = media.probe(f"rtsp://{self.hub[0]}:{self.hub[1]}/{self.cfg['name']}", timeout=12)
        if live:
            self.add("S6", PASS, "this device is live on the hub", f"/{self.cfg['name']} {live['width']}x{live['height']}")
        else:
            self.add("S6", FAIL if self.final else WARN, "this device is live on the hub",
                     f"nothing at /{self.cfg['name']}",
                     fix="install the sender as a login service (docs/SPEC.md R-AUTO) and start it")

    # -- hub -------------------------------------------------------------------------------------
    def hub_checks(self) -> None:
        binary = mediamtx.binary()
        if not binary:
            self.add("H1", FAIL, "MediaMTX installed", "not found", fix="python3 multiview.py install-hub")
            return
        text, num = mediamtx.version(binary)
        ok = num is None or num >= mediamtx.MIN_VERSION
        self.add("H1", PASS if ok else FAIL, f"MediaMTX {text}", binary,
                 fix="python3 multiview.py install-hub (needs 1.22+)")
        if not ok:
            return

        rtsp, api = self.cfg["ports"]["rtsp"], self.cfg["ports"]["api"]
        running = mediamtx.paths(api) is not None
        if running:
            self.add("H2", PASS, f"ports {rtsp}/{api}", "hub already running")
        elif port_free(rtsp) and port_free(api):
            self.add("H2", PASS, f"ports {rtsp}/{api} free")
        else:
            self.add("H2", FAIL, f"ports {rtsp}/{api} free", "in use by another program",
                     fix="stop it, or change ports in multiview.local.json on every device")

        self.selftest()

        if os_name() == "windows":
            r = run(["netsh", "advfirewall", "firewall", "show", "rule", "name=multiview-rtsp"], timeout=10)
            self.add("H5", PASS if r.returncode == 0 else FAIL, "firewall allows inbound RTSP", "",
                     fix=f'(admin) netsh advfirewall firewall add rule name=multiview-rtsp dir=in action=allow protocol=TCP localport={rtsp}')
        else:
            self.add("H5", PASS, "firewall allows inbound RTSP", "not checked on this OS; see docs/platforms/")

        if running:
            live, err = media.probe(f"rtsp://127.0.0.1:{rtsp}/wall", seconds=2, timeout=12)
            self.add("H6", PASS if live else FAIL, "hub service is serving /wall",
                     f"{live}" if live else err, fix="check .multiview/logs/compositor-hub.log")
        else:
            self.add("H6", FAIL if self.final else WARN, "hub service is serving /wall", "hub not running",
                     fix="install the hub as a login service (docs/SPEC.md R-AUTO) and start it")

    def selftest(self) -> None:
        """H3 + H4: a throwaway hub on spare ports, fed by synthetic senders, must build and rebuild the wall."""
        w = self.cfg["wall"]
        rtsp, api = 18554, 19997
        hub = Hub(self.cfg, rtsp_port=rtsp, api_port=api, beacon=False, tag="selftest")
        fakes: list[subprocess.Popen] = []
        try:
            hub.start()
            fast = encoders.Encoder("libx264", (), "format=yuv420p",
                                    ("-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-g", "30", "-bf", "0")) \
                if "libx264" in media.encoders() else self.enc
            for i, colour in enumerate(("0x3b6ea5", "0xa53b6e", "0x6ea53b")):
                fakes.append(subprocess.Popen(
                    [media.ffmpeg(), "-hide_banner", "-loglevel", "error", "-re", *fast.global_args,
                     "-f", "lavfi", "-i", f"testsrc2=size=640x360:rate=30,drawbox=c={colour}:t=fill:w=120:h=120",
                     "-vf", fast.filter_tail or "null", *fast.args,
                     "-f", "rtsp", "-rtsp_transport", "tcp", f"rtsp://127.0.0.1:{rtsp}/fake-{i}"],
                    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            if not self._wait(lambda: len(hub.live() or []) == 3, 15):
                self.add("H3", FAIL, "hub builds the wall from live devices", f"fake senders not ready: {hub.live()}")
                return
            hub.step()
            got = self._wait_wall(rtsp, api)
            want = (w["width"], w["height"])
            ok = bool(got) and (got["width"], got["height"]) == want and (got.get("frames") or 0) >= w["fps"]
            self.add("H3", PASS if ok else FAIL, "hub builds the wall from live devices",
                     f"3 devices -> {got}" if got else "no wall stream",
                     fix="see .multiview/logs/compositor-selftest.log")
            if not ok:
                return
            # H4: a device drops out; the wall must re-layout and keep streaming.
            fakes[0].terminate()
            before = hub.restarts
            changed = self._wait(lambda: (hub.step() or True) and hub.restarts > before and hub.current == ["fake-1", "fake-2"], 20)
            got = self._wait_wall(rtsp, api) if changed else None
            self.add("H4", PASS if got else FAIL, "wall recovers when a device drops",
                     f"re-laid out to {hub.current}" if got else f"still {hub.current}",
                     fix="see .multiview/logs/compositor-selftest.log")
        except RuntimeError as e:
            self.add("H3", FAIL, "hub builds the wall from live devices", str(e))
        finally:
            for f in fakes:
                if f.poll() is None:
                    f.terminate()
            hub.stop()

    @staticmethod
    def _wait(cond, seconds: float) -> bool:
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if cond():
                return True
            time.sleep(0.5)
        return False

    @staticmethod
    def _wait_wall(rtsp: int, api: int) -> dict | None:
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            if "wall" in (mediamtx.ready_names(api) or []):
                got, _ = media.probe(f"rtsp://127.0.0.1:{rtsp}/wall", seconds=3, timeout=15)
                if got:
                    return got
            time.sleep(1)
        return None

    # -- viewer ----------------------------------------------------------------------------------
    def viewer_checks(self) -> None:
        p = viewer.player(self.cfg)
        self.add("V1", PASS if p else FAIL, "video player", p or "mpv/ffplay not found", fix="install mpv")
        if not self.find_hub("V2"):
            self.add("V3", FAIL if self.final else SKIP, "wall stream plays", "no hub")
            return
        got, err = media.probe(f"rtsp://{self.hub[0]}:{self.hub[1]}/wall", seconds=3, timeout=15)
        self.add("V3", PASS if got else FAIL, "wall stream plays", f"{got}" if got else err,
                 fix="is the hub running (H6) with at least its placeholder wall?")

    # -- driver ----------------------------------------------------------------------------------
    def run(self, as_json: bool) -> int:
        self.json = as_json
        if not as_json:
            print(f"multiview doctor  role={self.role}  device={self.cfg['name']}  platform={platform_label()}"
                  + ("  (final)" if self.final else ""))
        if self.common():
            {"sender": self.sender, "hub": self.hub_checks, "viewer": self.viewer_checks}[self.role]()
        statuses = [r.status for r in self.results]
        code = 1 if FAIL in statuses else 2 if SKIP in statuses else 0
        verdict = {0: "READY", 1: "NOT READY", 2: "LOCAL READY (hub checks skipped)"}[code]
        if as_json:
            print(json.dumps({"role": self.role, "device": self.cfg["name"], "platform": platform_label(),
                              "verdict": verdict, "exit": code, "checks": [asdict(r) for r in self.results]}, indent=2))
        else:
            print(f"Result: {verdict}")
        return code


def main(role: str, overrides: dict, final: bool, as_json: bool) -> int:
    cfg, problems = config.load(overrides)
    return Doctor(cfg, problems, role, final).run(as_json)

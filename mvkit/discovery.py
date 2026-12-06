"""LAN hub discovery: the hub broadcasts a small UDP beacon, senders and viewers listen for it."""
from __future__ import annotations

import json
import socket
import threading
import time

from .util import hostname

MAGIC = "multiview/1"


def beacon_loop(stop: threading.Event, port: int, rtsp_port: int, interval: float = 2.0) -> None:
    msg = json.dumps({"app": MAGIC, "host": hostname(), "rtsp": rtsp_port}).encode()
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
    try:
        while not stop.is_set():
            try:
                sock.sendto(msg, ("255.255.255.255", port))
            except OSError:
                pass  # no network right now; keep trying
            stop.wait(interval)
    finally:
        sock.close()


def discover(port: int, timeout: float = 6.0) -> tuple[str, int, str] | None:
    """(ip, rtsp_port, hub hostname) of the first hub heard, or None."""
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    if hasattr(socket, "SO_REUSEPORT"):
        try:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
        except OSError:
            pass
    try:
        sock.bind(("", port))
    except OSError:
        sock.close()
        return None
    deadline = time.monotonic() + timeout
    try:
        while (left := deadline - time.monotonic()) > 0:
            sock.settimeout(left)
            try:
                data, addr = sock.recvfrom(2048)
            except socket.timeout:
                return None
            try:
                msg = json.loads(data)
            except ValueError:
                continue
            if msg.get("app") == MAGIC:
                return addr[0], int(msg.get("rtsp", 8554)), str(msg.get("host", ""))
        return None
    finally:
        sock.close()


def resolve_hub(cfg: dict, timeout: float = 6.0) -> tuple[str, int] | None:
    """Configured hub host, or the one found by beacon when hub_host is 'auto'."""
    host = cfg["hub_host"]
    if host and host != "auto":
        return host, cfg["ports"]["rtsp"]
    found = discover(cfg["ports"]["beacon"], timeout)
    return (found[0], found[1]) if found else None

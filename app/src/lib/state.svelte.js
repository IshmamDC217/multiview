// Fake data for the UI phase. The Rust core will replace this with live state from the hub
// (MediaMTX API + compositor) and the local sender, keeping the same shape.

export const hub = $state({ name: "win-desktop", address: "192.168.68.50:8554", live: true, encoder: "nvenc" });

export const devices = $state([
  { id: "linux", os: "Hyprland", screen: "code", live: true, fps: 30, encoder: "vaapi", mbps: 3.0 },
  { id: "win", os: "Windows 11", screen: "game", live: true, fps: 30, encoder: "nvenc", mbps: 3.1 },
  { id: "mac", os: "macOS", screen: "design", live: true, fps: 29.8, encoder: "videotoolbox", mbps: 2.8 },
  { id: "steamdeck", os: "Game Mode", screen: "deck", live: true, fps: 30, encoder: "vaapi", mbps: 2.9 },
]);

export const viewers = $state([
  { id: "tv", name: "Living room TV", via: "HDMI from win-desktop", on: true },
  { id: "firetv", name: "Fire TV", via: "FireHome", on: false },
]);

export const log = $state([{ t: "17:38:02", text: "hub up · nvenc" }]);

// This device's own sender (the "This device" view).
export const self = $state({ id: "linux", sharing: true, checks: [
  ["C1", "Python / runtime"], ["C2", "Configuration"], ["C3", "ffmpeg 7.1"], ["C4", "RTSP, lavfi, xstack"],
  ["C5", "Encoder h264_vaapi"], ["S1", "Screen capture"], ["S2", "Keeps up in real time"],
  ["S3", "Picture has content"], ["S4", "Hub reachable"], ["S5", "Publish and read back"], ["S6", "Live on the hub"],
] });

const stamp = () => new Date().toTimeString().slice(0, 8);

/** Make the wall feel alive: the Steam Deck drops and comes back, a fifth device visits now and then. */
export function simulate() {
  let tick = 0;
  return setInterval(() => {
    tick++;
    const deck = devices.find((d) => d.id === "steamdeck");
    if (tick % 3 === 1 && deck) {
      deck.live = !deck.live;
      log.unshift({ t: stamp(), text: deck.live ? "steamdeck back" : "steamdeck dropped" });
    }
    if (tick % 8 === 4) {
      const i = devices.findIndex((d) => d.id === "pi");
      if (i === -1) devices.push({ id: "pi", os: "Raspberry Pi", screen: "terminal", live: true, fps: 30, encoder: "v4l2m2m", mbps: 2.0 });
      else devices.splice(i, 1);
      log.unshift({ t: stamp(), text: i === -1 ? "pi joined" : "pi left" });
    }
    for (const d of devices) if (d.live) d.mbps = +(d.mbps + (Math.random() - 0.5) * 0.2).toFixed(1);
    log.splice(6);
  }, 4000);
}

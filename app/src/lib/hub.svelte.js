import { invoke } from "@tauri-apps/api/core";
import { devices, hub } from "./state.svelte.js";

// The hub on THIS device (Rust core). When it's live, the wall view shows its real tiles.
export const local = $state({ state: "stopped", message: "", encoder: null, tiles: [], address: "", rtsp_port: 8554, restarts: 0, watching: 0, external: false, busy: false });

export const inApp = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// Stand-in art until live previews land: pick by the usual device names.
const kindFor = (name) =>
  /^(linux|arch|ubuntu|fedora)/.test(name) ? "code"
    : /^(win|pc|desktop)/.test(name) ? "game"
    : /^(mac|mbp|imac)/.test(name) ? "design"
    : /^(steam|deck)/.test(name) ? "deck"
    : "terminal";

/** Mirror the hub's tiles into the shared devices list the wall and sidebar render. */
function sync() {
  const tiles = local.state === "live" ? local.tiles : [];
  for (let i = devices.length - 1; i >= 0; i--) if (!tiles.includes(devices[i].id)) devices.splice(i, 1);
  for (const name of tiles) {
    if (!devices.some((d) => d.id === name)) {
      devices.push({ id: name, os: "", screen: kindFor(name), live: true, fps: 30, encoder: "", mbps: 3.0 });
    }
  }
  devices.sort((a, b) => tiles.indexOf(a.id) - tiles.indexOf(b.id));
  hub.live = local.state === "live";
  hub.name = local.state === "live" ? "this device" : "not running";
  hub.address = local.state === "live" ? `${local.address}:${local.rtsp_port}` : "";
  hub.encoder = local.encoder?.replace("h264_", "") ?? "--";
}

async function call(cmd) {
  try {
    Object.assign(local, await invoke(cmd));
    sync();
  } catch {
    /* plain browser preview */
  }
}

export const refresh = () => call("hub_status");

export async function setHub(on) {
  local.busy = true;
  await call(on ? "hub_start" : "hub_stop");
  local.busy = false;
}

export function poll(ms = 1500) {
  refresh();
  const t = setInterval(refresh, ms);
  return () => clearInterval(t);
}

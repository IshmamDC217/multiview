import { invoke } from "@tauri-apps/api/core";

// Live state of this device's sender (Rust core), polled while the app is open.
export const sender = $state({ state: "stopped", name: "", url: null, recipe: null, encoder: null, message: "", since: 0, external: false, busy: false });

async function call(cmd) {
  try {
    Object.assign(sender, await invoke(cmd));
  } catch {
    // Plain browser preview: no core to talk to.
  }
}

export const refresh = () => call("sender_status");

export async function setSharing(on) {
  sender.busy = true;
  await call(on ? "sender_start" : "sender_stop");
  sender.busy = false;
}

export function poll(ms = 1000) {
  refresh();
  const t = setInterval(refresh, ms);
  return () => clearInterval(t);
}

const WORDS = {
  stopped: "Not sharing",
  starting: "Getting ready…",
  searching: "Looking for the hub…",
  live: "Sharing my screen",
  retrying: "Reconnecting…",
  error: "Can't share",
};
export const headline = (s) => WORDS[s] ?? s;
export const isOn = (s) => s !== "stopped" && s !== "error";

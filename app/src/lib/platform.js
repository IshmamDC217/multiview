import { invoke } from "@tauri-apps/api/core";

export const SKINS = [
  { id: "glass", name: "Night glass", os: "Windows" },
  { id: "control", name: "Control room", os: "Linux" },
  { id: "daylight", name: "Daylight", os: "macOS" },
];

const KEY = "multiview.skin";

/** OS info from the Rust side; in a plain browser (vite dev) guess from the user agent. */
export async function detect() {
  try {
    return await invoke("platform");
  } catch {
    const ua = navigator.userAgent;
    const os = ua.includes("Windows") ? "windows" : ua.includes("Mac") ? "macos" : "linux";
    const default_skin = { windows: "glass", macos: "daylight" }[os] ?? "control";
    return { os, default_skin, hostname: "this-device" };
  }
}

/** The look to use: a saved choice from settings, else the OS default. */
export function chosenSkin(defaultSkin) {
  return localStorage.getItem(KEY) ?? defaultSkin;
}

export function saveSkin(id, defaultSkin) {
  if (id === defaultSkin) localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, id);
}

import { invoke } from "@tauri-apps/api/core";

// Local MJPEG preview server (Rust core). Turns any rtsp:// stream into something an <img> can show.
export const preview = $state({ port: 0 });

export async function initPreview() {
  try {
    preview.port = await invoke("preview_port");
  } catch {
    preview.port = 0; // plain browser: stand-in art only
  }
}

/** <img> URL for an RTSP stream, or null when previews are unavailable. */
export function previewUrl(rtsp, width = 480) {
  if (!preview.port || !rtsp) return null;
  return `http://127.0.0.1:${preview.port}/preview?src=${encodeURIComponent(rtsp)}&w=${width}`;
}

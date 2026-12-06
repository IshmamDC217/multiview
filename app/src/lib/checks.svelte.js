import { invoke } from "@tauri-apps/api/core";

// Live results of the spec's checks for this device, from the Rust core.
export const checks = $state({ role: "sender", running: false, list: [], ran: null });

export async function runChecks(role = checks.role) {
  checks.role = role;
  checks.running = true;
  try {
    checks.list = await invoke("run_checks", { role });
  } catch {
    // Plain browser (vite dev without Tauri): nothing to run.
    checks.list = [{ id: "--", status: "SKIP", title: "Checks run inside the app only", detail: "", fix: "" }];
  }
  checks.ran = new Date().toTimeString().slice(0, 5);
  checks.running = false;
}

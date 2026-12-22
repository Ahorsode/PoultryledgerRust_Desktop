import { invoke } from "@tauri-apps/api/core";

/** Enough to find a problem; a loop of errors must not fill the disk. */
const MOST = 50;
let logged = 0;

/** Writes an error in the window to the log file. Never fails itself. */
export function logError(kind: string, error: unknown, more = "") {
  if (logged >= MOST) return;
  logged += 1;
  const text = error instanceof Error ? (error.stack ?? error.message) : typeof error === "string" ? error : JSON.stringify(error);
  void Promise.resolve(invoke("ui_error_log", { message: `${kind}: ${text}\n${more}`.trim() })).catch(() => {});
}

/** Errors nothing else caught. */
export function watchErrors() {
  window.addEventListener("error", (event) => logError("window", event.error ?? event.message));
  window.addEventListener("unhandledrejection", (event) => logError("promise", event.reason));
}

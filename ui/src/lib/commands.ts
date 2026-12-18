import { invoke } from "@tauri-apps/api/core";
import type { AppInfo } from "../bindings/AppInfo";
import type { CommandError } from "../bindings/CommandError";

// Every call into Rust goes through this file. The UI makes no network calls
// and holds no business rules; types come from the Rust structs via ts-rs.

/** Turns whatever a command rejected with into a readable message. */
export function errorMessage(err: unknown): string {
  if (typeof err === "object" && err !== null && "message" in err) {
    return String((err as CommandError).message);
  }
  return String(err);
}

export function appInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("app_info");
}

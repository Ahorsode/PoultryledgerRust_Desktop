import { invoke } from "@tauri-apps/api/core";
import type { AppInfo } from "../bindings/AppInfo";
import type { CommandError } from "../bindings/CommandError";
import type { FlockCreateInput } from "../bindings/FlockCreateInput";
import type { FlockUpdateInput } from "../bindings/FlockUpdateInput";
import type { FlockView } from "../bindings/FlockView";
import type { HouseInput } from "../bindings/HouseInput";
import type { HouseView } from "../bindings/HouseView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import type { Saved } from "../bindings/Saved";
import type { Session } from "../bindings/Session";
import type { SyncStatus } from "../bindings/SyncStatus";

// Every call into Rust goes through this file. The UI makes no network calls
// and holds no business rules; types come from the Rust structs via ts-rs.

/** A rejected command, with the form field at fault when there is one. */
export function asCommandError(err: unknown): CommandError {
  if (typeof err === "object" && err !== null && "message" in err) {
    const e = err as CommandError;
    return { message: String(e.message), field: e.field ?? null };
  }
  return { message: String(err), field: null };
}

export function errorMessage(err: unknown): string {
  return asCommandError(err).message;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  session: () => invoke<Session>("session"),
  syncStatus: () => invoke<SyncStatus>("sync_status"),

  housesList: () => invoke<HouseView[]>("houses_list"),
  houseSave: (input: HouseInput) => invoke<Saved>("house_save", { input }),
  houseDelete: (id: string) => invoke<null>("house_delete", { id }),

  livestockCatalog: () => invoke<LivestockCatalog>("livestock_catalog"),
  flocksList: () => invoke<FlockView[]>("flocks_list"),
  flockCreate: (input: FlockCreateInput) => invoke<Saved>("flock_create", { input }),
  flockUpdate: (input: FlockUpdateInput) => invoke<null>("flock_update", { input }),
  flockDelete: (id: string, reason: string) => invoke<null>("flock_delete", { id, reason }),
};

// What the Rust side tells the window without being asked (syncing.rs).

import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

type AppEvent = "sync-status" | "records-changed" | "account-changed";

export function useAppEvent(name: AppEvent, handler: () => void) {
  const latest = useRef(handler);
  useEffect(() => {
    latest.current = handler;
  });
  useEffect(() => {
    const stop = listen(name, () => latest.current());
    return () => void stop.then((off) => off());
  }, [name]);
}

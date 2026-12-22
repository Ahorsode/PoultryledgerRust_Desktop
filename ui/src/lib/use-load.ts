import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "./commands";

/** Reads a page's data, and again on `reload` without blanking the page. */
export function useLoad<T>(read: () => Promise<T>) {
  const [state, setState] = useState<{ data: T | null; error: string | null }>({ data: null, error: null });
  const reload = useCallback(async () => {
    try {
      setState({ data: await read(), error: null });
    } catch (err) {
      setState((s) => ({ ...s, error: errorMessage(err) }));
    }
  }, [read]);
  useEffect(() => {
    void reload();
  }, [reload]);
  return { ...state, reload };
}

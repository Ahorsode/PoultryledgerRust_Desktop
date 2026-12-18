import { useEffect, useState } from "react";
import type { AppInfo } from "./bindings/AppInfo";
import { appInfo, errorMessage } from "./lib/commands";

type State =
  | { kind: "loading" }
  | { kind: "ready"; info: AppInfo }
  | { kind: "error"; message: string };

export default function App() {
  const [state, setState] = useState<State>({ kind: "loading" });

  useEffect(() => {
    appInfo()
      .then((info) => setState({ kind: "ready", info }))
      .catch((err: unknown) => setState({ kind: "error", message: errorMessage(err) }));
  }, []);

  return (
    <main className="min-h-screen bg-page text-fg">
      <header className="flex items-center justify-between border-b border-raised-2 bg-card px-6 py-4">
        <h1 className="text-lg font-semibold tracking-tight">Poultry Ledger</h1>
        <span className="rounded-md bg-raised px-2 py-1 text-xs text-fg-3">Desktop</span>
      </header>

      <section className="mx-auto max-w-xl px-6 py-10">
        {state.kind === "loading" && <p className="text-fg-3">Opening the local database…</p>}

        {state.kind === "error" && (
          <div className="rounded-lg border border-neg/40 bg-card p-4 text-sm text-neg">
            {state.message}
          </div>
        )}

        {state.kind === "ready" && (
          <div className="rounded-lg border border-raised-2 bg-card p-5">
            <h2 className="mb-4 text-sm font-medium text-fg-2">This installation</h2>
            <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-sm">
              <dt className="text-fg-3">Version</dt>
              <dd className="font-mono">{state.info.version}</dd>
              <dt className="text-fg-3">Local database</dt>
              <dd className="font-mono">schema v{state.info.schemaVersion}</dd>
              <dt className="text-fg-3">Data folder</dt>
              <dd className="break-all font-mono text-xs text-fg-2">{state.info.dataDir}</dd>
            </dl>
          </div>
        )}
      </section>
    </main>
  );
}

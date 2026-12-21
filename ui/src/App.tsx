import { useCallback, useEffect, useState } from "react";
import { Bird, CloudOff, Home, ShieldAlert } from "lucide-react";
import type { AppInfo } from "./bindings/AppInfo";
import type { FlockView } from "./bindings/FlockView";
import type { HouseView } from "./bindings/HouseView";
import type { LivestockCatalog } from "./bindings/LivestockCatalog";
import type { Session } from "./bindings/Session";
import type { SyncStatus } from "./bindings/SyncStatus";
import { api, errorMessage } from "./lib/commands";
import { cn } from "./lib/format";
import { ToastProvider } from "./components/toast";
import HousesPage from "./pages/Houses";
import FlocksPage from "./pages/Flocks";

type Page = "flocks" | "houses";

type Data = {
  info: AppInfo;
  session: Session;
  sync: SyncStatus;
  houses: HouseView[];
  flocks: FlockView[];
  catalog: LivestockCatalog;
};

/** The web's /dashboard/unauthorized screen. */
function Unauthorized() {
  return (
    <div className="mx-auto max-w-md px-6 py-24 text-center">
      <ShieldAlert className="mx-auto h-8 w-8 text-fg-3" strokeWidth={1.5} />
      <h1 className="mt-4 text-xl font-semibold text-fg">Access denied</h1>
      <p className="mt-2 text-sm text-fg-2">
        You do not have the required permissions to view this module. Please contact your Farm Owner or Manager.
      </p>
    </div>
  );
}

function NavItem({ active, onClick, icon, label }: { active: boolean; onClick: () => void; icon: React.ReactNode; label: string }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={cn(
        "flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition-colors",
        active ? "bg-raised text-fg" : "text-fg-2 hover:bg-fg/[0.04] hover:text-fg",
      )}
    >
      {icon}
      {label}
    </button>
  );
}

export default function App() {
  const [data, setData] = useState<Data | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("flocks");

  const load = useCallback(async () => {
    try {
      const [info, session, sync, houses, flocks, catalog] = await Promise.all([
        api.appInfo(),
        api.session(),
        api.syncStatus(),
        api.housesList(),
        api.flocksList(),
        api.livestockCatalog(),
      ]);
      setData({ info, session, sync, houses, flocks, catalog });
      setError(null);
    } catch (err) {
      setError(errorMessage(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  if (error) {
    return (
      <main className="min-h-screen bg-page p-10">
        <div className="mx-auto max-w-xl rounded-lg border border-neg/40 bg-card p-4 text-sm text-neg">{error}</div>
      </main>
    );
  }
  if (!data) {
    return <main className="min-h-screen bg-page p-10 text-fg-3">Opening the local database…</main>;
  }

  const { session, sync } = data;
  const pending = sync.outbox.pending;

  return (
    <ToastProvider>
      <div className="flex min-h-screen bg-page text-fg">
        <aside className="flex w-60 shrink-0 flex-col border-r border-fg/[0.08] bg-card">
          <div className="border-b border-fg/[0.08] px-5 py-4">
            <p className="text-base font-semibold tracking-tight">Poultry Ledger</p>
            <p className="mt-0.5 truncate text-sm text-fg-3">{session.farmName}</p>
          </div>
          <nav className="flex-1 space-y-1 p-3">
            <NavItem active={page === "flocks"} onClick={() => setPage("flocks")} icon={<Bird className="h-4 w-4" strokeWidth={1.5} />} label="Livestock" />
            <NavItem active={page === "houses"} onClick={() => setPage("houses")} icon={<Home className="h-4 w-4" strokeWidth={1.5} />} label="Houses" />
          </nav>
          <div className="space-y-1 border-t border-fg/[0.08] px-5 py-4 text-xs text-fg-3">
            <p className="flex items-center gap-2 font-medium text-fg-2">
              <CloudOff className="h-3.5 w-3.5" strokeWidth={1.75} />
              {sync.online ? "Online" : "Offline"}
            </p>
            <p>
              {pending === 0 ? "No changes waiting" : `${pending} change${pending === 1 ? "" : "s"} waiting to sync`}
            </p>
            <p className="font-mono">v{data.info.version}</p>
          </div>
        </aside>

        <div className="flex min-w-0 flex-1 flex-col">
          {session.localOnly ? (
            <div role="note" className="border-b border-yolk/30 bg-yolk/10 px-6 py-2.5 text-sm text-fg-2">
              <span className="font-semibold text-fg">Local mode.</span> Signing in and syncing with the web app are not
              ready yet, so everything you enter stays on this computer for now.
            </div>
          ) : null}
          <main className="custom-scrollbar flex-1 overflow-y-auto">
            {page === "houses" ? (
              session.canViewHouses ? (
                <HousesPage houses={data.houses} canEdit={session.canEditHouses} onChanged={load} />
              ) : (
                <Unauthorized />
              )
            ) : session.canViewFlocks ? (
              <FlocksPage
                flocks={data.flocks}
                houses={data.houses}
                catalog={data.catalog}
                canEdit={session.canEditFlocks}
                canManageHouses={session.canManageHouses}
                onChanged={load}
              />
            ) : (
              <Unauthorized />
            )}
          </main>
        </div>
      </div>
    </ToastProvider>
  );
}

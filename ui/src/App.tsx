import { useCallback, useEffect, useState } from "react";
import { Activity, Banknote, Bird, CloudOff, Egg, HeartPulse, Home, LayoutDashboard, ShieldAlert, Truck, Users, Wallet, Wheat, XCircle } from "lucide-react";
import type { AppInfo } from "./bindings/AppInfo";
import type { EggSaleView } from "./bindings/EggSaleView";
import type { EggLogView } from "./bindings/EggLogView";
import type { EggSettingsView } from "./bindings/EggSettingsView";
import type { FeedData } from "./bindings/FeedData";
import type { HealthData } from "./bindings/HealthData";
import type { FlockView } from "./bindings/FlockView";
import type { HouseView } from "./bindings/HouseView";
import type { IsolationRoomView } from "./bindings/IsolationRoomView";
import type { LivestockCatalog } from "./bindings/LivestockCatalog";
import type { MortalityLogView } from "./bindings/MortalityLogView";
import type { MortalityReason } from "./bindings/MortalityReason";
import type { PartnerStatView } from "./bindings/PartnerStatView";
import type { FinanceData } from "./bindings/FinanceData";
import type { Session } from "./bindings/Session";
import type { SyncStatus } from "./bindings/SyncStatus";
import { api, errorMessage } from "./lib/commands";
import { farmCurrency } from "./lib/countries";
import { cn } from "./lib/format";
import { ToastProvider } from "./components/toast";
import HousesPage from "./pages/Houses";
import FlocksPage from "./pages/Flocks";
import FlockDetailPage from "./pages/FlockDetail";
import EggsPage from "./pages/Eggs";
import FeedPage from "./pages/Feed";
import HealthPage from "./pages/Health";
import MortalityPage from "./pages/Mortality";
import QuarantinePage from "./pages/Quarantine";
import PartnersPage from "./pages/Partners";
import PartnerStatementPage from "./pages/PartnerStatement";
import FinancePage from "./pages/Finance";
import SalesPage from "./pages/Sales";
import InventoryPage from "./pages/Inventory";
import InventoryUsagePage from "./pages/InventoryUsage";

type Page = "flocks" | "houses" | "eggs" | "feed" | "mortality" | "quarantine" | "health" | "sales" | "customers" | "suppliers" | "finance" | "inventory";

type NavItem = {
  page: Page;
  label: string;
  Icon: typeof Bird;
  /** Roles that see the item in the sidebar (`APP_NAV_CATEGORIES[].items[].roles`). */
  roles: string[];
  /** The page's own gate (`checkWorkerPermissions(…, 'view')`). */
  canView: (s: Session) => boolean;
};

const WORKERS = ["OWNER", "MANAGER", "WORKER"];

/** The web sidebar's groups and items, in its order (app-navigation.ts); the rest come with later phases. */
const NAV_GROUPS: Array<{ name: string; items: NavItem[] }> = [
  {
    name: "Farm",
    items: [
      { page: "flocks", label: "Livestock", Icon: Bird, roles: WORKERS, canView: (s) => s.canViewFlocks },
      { page: "houses", label: "Houses", Icon: Home, roles: ["OWNER", "MANAGER"], canView: (s) => s.canViewHouses },
      { page: "eggs", label: "Eggs", Icon: Egg, roles: WORKERS, canView: (s) => s.canViewEggs },
      { page: "feed", label: "Feeding", Icon: Wheat, roles: WORKERS, canView: (s) => s.canViewFeeding },
      { page: "mortality", label: "Mortality", Icon: XCircle, roles: WORKERS, canView: (s) => s.canViewMortality },
      { page: "quarantine", label: "Quarantine", Icon: Activity, roles: WORKERS, canView: (s) => s.canViewMortality },
      { page: "health", label: "Health", Icon: HeartPulse, roles: WORKERS, canView: (s) => s.canViewHealth },
    ],
  },
  {
    name: "Business",
    items: [
      {
        page: "sales",
        label: "Sales",
        Icon: Banknote,
        roles: ["OWNER", "MANAGER", "WORKER", "CASHIER", "ACCOUNTANT", "FINANCE_OFFICER"],
        canView: (s) => s.canViewSales,
      },
      {
        page: "customers",
        label: "Customers",
        Icon: Users,
        roles: ["OWNER", "MANAGER", "CASHIER", "ACCOUNTANT"],
        canView: (s) => s.canViewCustomers,
      },
      { page: "suppliers", label: "Suppliers", Icon: Truck, roles: ["OWNER", "MANAGER", "ACCOUNTANT"], canView: (s) => s.canViewCustomers },
      {
        page: "finance",
        label: "Finance Control",
        Icon: Wallet,
        roles: ["OWNER", "MANAGER", "ACCOUNTANT", "FINANCE_OFFICER"],
        canView: (s) => s.canViewFinance,
      },
      {
        page: "inventory",
        label: "Inventory",
        Icon: LayoutDashboard,
        roles: ["OWNER", "MANAGER", "ACCOUNTANT"],
        canView: (s) => s.canViewInventory,
      },
    ],
  },
];
const NAV = NAV_GROUPS.flatMap((g) => g.items);

type Data = {
  info: AppInfo;
  session: Session;
  sync: SyncStatus;
  houses: HouseView[];
  flocks: FlockView[];
  catalog: LivestockCatalog;
  reasons: MortalityReason[];
  mortality: MortalityLogView[];
  rooms: IsolationRoomView[];
  eggSettings: EggSettingsView;
  eggs: EggLogView[];
  eggSales: EggSaleView[];
  feed: FeedData;
  health: HealthData;
  customers: PartnerStatView[];
  suppliers: PartnerStatView[];
  finance: FinanceData;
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
  /** The open unit's Manage page (`/dashboard/flocks/[id]`), under Livestock. */
  const [flockId, setFlockId] = useState<string | null>(null);
  /** The open customer's or supplier's statement. */
  const [partnerId, setPartnerId] = useState<string | null>(null);
  const [stockItemId, setStockItemId] = useState<string | null>(null);
  /** The flock a "Quick sell" starts on (`/dashboard/sales?sellBatchId=`). */
  const [sellFlockId, setSellFlockId] = useState<string | null>(null);
  const closeStatement = useCallback(() => setPartnerId(null), []);

  const load = useCallback(async () => {
    try {
      const [info, session, sync, houses, flocks, catalog, reasons, mortality, rooms, eggSettings, eggs, eggSales, feed, health, customers, suppliers, finance] =
        await Promise.all([
        api.appInfo(),
        api.session(),
        api.syncStatus(),
        api.housesList(),
        api.flocksList(),
        api.livestockCatalog(),
        api.mortalityReasons(),
        api.mortalityList(),
        api.isolationRoomsList(),
        api.eggSettings(),
        api.eggList(),
        api.eggSales(),
        api.feedData(),
        api.healthData(),
        api.partnersList("CUSTOMER"),
        api.partnersList("SUPPLIER"),
        api.financeData(),
      ]);
      setData({
        info,
        session,
        sync,
        houses,
        flocks,
        catalog,
        reasons,
        mortality,
        rooms,
        eggSettings,
        eggs,
        eggSales,
        feed,
        health,
        customers,
        suppliers,
        finance,
      });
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
  const currency = farmCurrency(session.farmCountry, session.settingsCurrency);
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
            {NAV_GROUPS.map((group) => {
              const items = group.items.filter((item) => item.roles.includes(session.role));
              if (items.length === 0) return null;
              return (
                <div key={group.name} className="space-y-1 pb-3">
                  <p className="px-3 pb-1 pt-2 text-xs font-medium text-fg-3">{group.name}</p>
                  {items.map(({ page: target, label, Icon }) => (
                    <NavItem
                      key={target}
                      active={page === target}
                      onClick={() => {
                        setPage(target);
                        setFlockId(null);
                        setPartnerId(null);
                        setStockItemId(null);
                        setSellFlockId(null);
                      }}
                      icon={<Icon className="h-4 w-4" strokeWidth={1.5} />}
                      label={label}
                    />
                  ))}
                </div>
              );
            })}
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
            {!NAV.find((n) => n.page === page)?.canView(session) ? (
              <Unauthorized />
            ) : page === "houses" ? (
              <HousesPage houses={data.houses} canEdit={session.canEditHouses} onChanged={load} />
            ) : page === "flocks" && flockId ? (
              <FlockDetailPage
                key={flockId}
                id={flockId}
                eggsPerCrate={data.eggSettings.eggsPerCrate}
                currency={currency}
                canEditHealth={session.canEditHealth}
                onBack={() => setFlockId(null)}
                onChanged={load}
              />
            ) : page === "flocks" ? (
              <FlocksPage
                flocks={data.flocks}
                houses={data.houses}
                catalog={data.catalog}
                reasons={data.reasons}
                rooms={data.rooms}
                canEdit={session.canEditFlocks}
                canManageHouses={session.canManageHouses}
                currency={currency}
                onChanged={load}
                onOpen={setFlockId}
                onSell={(id) => {
                  setSellFlockId(id);
                  setPage("sales");
                }}
              />
            ) : page === "eggs" ? (
              <EggsPage
                flocks={data.flocks}
                logs={data.eggs}
                sales={data.eggSales}
                currency={currency}
                onOpenFlock={(id) => {
                  setFlockId(id);
                  setPage("flocks");
                }}
                onOpenSales={() => setPage("sales")}
                settings={data.eggSettings}
                canEdit={session.canEditEggs}
                onChanged={load}
              />
            ) : page === "feed" ? (
              <FeedPage
                data={data.feed}
                flocks={data.flocks}
                canEdit={session.canEditFeeding}
                onChanged={load}
                onOpenInventory={() => setPage("inventory")}
              />
            ) : (page === "customers" || page === "suppliers") && partnerId ? (
              <PartnerStatementPage
                key={partnerId}
                kind={page === "customers" ? "CUSTOMER" : "SUPPLIER"}
                id={partnerId}
                currency={currency}
                onBack={closeStatement}
              />
            ) : page === "customers" || page === "suppliers" ? (
              <PartnersPage
                key={page}
                kind={page === "customers" ? "CUSTOMER" : "SUPPLIER"}
                partners={page === "customers" ? data.customers : data.suppliers}
                currency={currency}
                canEdit={session.canEditCustomers}
                onChanged={load}
                onOpenStatement={setPartnerId}
              />
            ) : page === "inventory" && stockItemId ? (
              <InventoryUsagePage
                key={stockItemId}
                id={stockItemId}
                currency={currency}
                onBack={() => setStockItemId(null)}
                onOpenFlock={(id) => {
                  setStockItemId(null);
                  setPage("flocks");
                  setFlockId(id);
                }}
              />
            ) : page === "inventory" ? (
              <InventoryPage
                canEdit={session.canEditInventory}
                currency={currency}
                eggsPerCrate={data.eggSettings.eggsPerCrate}
                onChanged={load}
                onOpenItem={setStockItemId}
              />
            ) : page === "sales" ? (
              <SalesPage
                key={sellFlockId ?? "sales"}
                canEdit={session.canEditSales}
                canViewCustomers={session.canViewCustomers}
                currency={currency}
                sellFlockId={sellFlockId}
                onChanged={load}
                onOpenCustomers={() => setPage("customers")}
              />
            ) : page === "finance" ? (
              <FinancePage data={data.finance} currency={currency} canEdit={session.canEditFinance} onChanged={load} />
            ) : page === "health" ? (
              <HealthPage data={data.health} flocks={data.flocks} canEdit={session.canEditHealth} onChanged={load} />
            ) : page === "mortality" ? (
              <MortalityPage
                flocks={data.flocks}
                logs={data.mortality}
                catalog={data.catalog}
                reasons={data.reasons}
                canEdit={session.canEditMortality}
                onChanged={load}
                onOpenFlock={(id) => {
                  setPartnerId(null);
                  setPage("flocks");
                  setFlockId(id);
                }}
              />
            ) : (
              <QuarantinePage
                flocks={data.flocks}
                rooms={data.rooms}
                catalog={data.catalog}
                reasons={data.reasons}
                canEdit={session.canEditMortality}
                onChanged={load}
              />
            )}
          </main>
        </div>
      </div>
    </ToastProvider>
  );
}

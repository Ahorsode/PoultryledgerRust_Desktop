import logo from "./assets/logo.png";
import { useCallback, useEffect, useRef, useState } from "react";
import { Activity, Banknote, BarChart3, Bird, Egg, FileText, HeartPulse, Home, Inbox, LayoutDashboard, LayoutGrid, Settings, ShieldCheck, User, ShieldAlert, Truck, Users, Wallet, Wheat, XCircle } from "lucide-react";
import type { AccountState } from "./bindings/AccountState";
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
import { useAppEvent } from "./lib/events";
import { cn } from "./lib/format";
import { ToastProvider } from "./components/toast";
import DashboardPage from "./pages/Dashboard";
import ComparePage from "./pages/Compare";
import ReportsPage from "./pages/Reports";
import { EggAnalyticsPage, FeedAnalyticsPage, FlockPerformancePage, SalesAnalyticsPage } from "./pages/Analytics";
import SettingsPage, { type SettingsTab } from "./pages/Settings";
import { AuditPage, TrashPage } from "./pages/Records";
import { ProfilePage, TeamPage } from "./pages/Account";
import InboxPage from "./pages/Inbox";
import { takenLabel } from "./pages/Backup";
import { SyncCorner, SyncDialog } from "./pages/SyncPanel";
import { ErrorBoundary } from "./components/ErrorBoundary";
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

type Page =
  | "dashboard"
  | "compare"
  | "reports"
  | "profile"
  | "inbox"
  | "team"
  | "audit"
  | "settings"
  // Pages under another one: the sidebar marks their parent.
  | "flock-reports"
  | "egg-analytics"
  | "feed-analytics"
  | "sales-analytics"
  | "trash"
  | "flocks" | "houses" | "eggs" | "feed" | "mortality" | "quarantine" | "health" | "sales" | "customers" | "suppliers" | "finance" | "inventory";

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
const ALL_ROLES = ["OWNER", "MANAGER", "WORKER", "CASHIER", "ACCOUNTANT", "FINANCE_OFFICER"];
const LEADERS = ["OWNER", "MANAGER"];
const isLeader = (s: Session) => LEADERS.includes(s.role);

const PARENT: Partial<Record<Page, Page>> = {
  "flock-reports": "flocks",
  "egg-analytics": "eggs",
  "feed-analytics": "feed",
  "sales-analytics": "sales",
  trash: "settings",
};

/** `DASHBOARD_NAV_ITEM`: ahead of the groups. */
const DASHBOARD: NavItem = {
  page: "dashboard",
  label: "Dashboard",
  Icon: LayoutGrid,
  roles: ["OWNER", "MANAGER", "WORKER", "ACCOUNTANT", "FINANCE_OFFICER"],
  canView: () => true,
};

/** The web sidebar's groups and items, in its order (app-navigation.ts); the rest come with later phases. */
const NAV_GROUPS: Array<{ name: string; items: NavItem[] }> = [
  {
    name: "Farm",
    items: [
      { page: "flocks", label: "Livestock", Icon: Bird, roles: WORKERS, canView: (s) => s.canViewFlocks },
      { page: "compare", label: "Analytics", Icon: BarChart3, roles: ["OWNER", "MANAGER"], canView: (s) => s.canViewFlocks },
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
        page: "reports",
        label: "Reports",
        Icon: FileText,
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
  {
    name: "Governance",
    items: [
      { page: "profile", label: "My Profile", Icon: User, roles: ALL_ROLES, canView: () => true },
      { page: "inbox", label: "Inbox", Icon: Inbox, roles: ALL_ROLES, canView: () => true },
      { page: "team", label: "Team Management", Icon: Users, roles: LEADERS, canView: (s) => s.canViewTeam },
      { page: "audit", label: "Audit Logs", Icon: ShieldCheck, roles: LEADERS, canView: isLeader },
      { page: "settings", label: "Settings", Icon: Settings, roles: LEADERS, canView: isLeader },
    ],
  },
];
const NAV = [DASHBOARD, ...NAV_GROUPS.flatMap((g) => g.items)];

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

/** Pages that read their own records: after a sync they are opened afresh. */
const SELF_LOADING: Page[] = [
  "compare", "inbox", "team", "audit", "trash", "flock-reports", "egg-analytics", "feed-analytics", "sales-analytics",
  "flocks", "customers", "suppliers", "inventory", "sales",
];

/** Someone is in the middle of something that must not be swept away. */
const isBusy = () => Boolean(document.querySelector('[role="dialog"]')) || Boolean(document.activeElement?.matches("input, textarea, select"));

/** Until the farm has come from the website once, there is nothing to show. */
function FirstLoad({ sync, account }: { sync: SyncStatus; account: AccountState }) {
  return (
    <main className="flex min-h-screen items-center justify-center bg-page p-6 text-center text-fg">
      <div className="max-w-sm space-y-4" role="status">
        <img src={logo} alt="" className="mx-auto h-14 w-14 rounded-xl object-cover" />
        <h1 className="text-xl font-semibold">Fetching your farm</h1>
        <p className="text-sm text-fg-2">
          {sync.problem ??
            (sync.loading > 0 ? `${sync.loading.toLocaleString("en-US")} records so far` : "This takes a moment the first time on a computer.")}
        </p>
        {sync.problem ? <p className="text-xs text-fg-3">The app keeps trying. The first time needs internet.</p> : null}
        <button type="button" className="text-sm font-medium text-fg-2 underline" onClick={() => void api.signOut()}>
          {account.name ? `Not ${account.name}? Sign out` : "Sign out"}
        </button>
      </div>
    </main>
  );
}

export default function App({ account }: { account: AccountState }) {
  const [data, setData] = useState<Data | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [syncOpen, setSyncOpen] = useState(false);
  /** Goes up when a sync brought records, to open self-loading pages afresh. */
  const [round, setRound] = useState(0);
  const [page, setPage] = useState<Page>("dashboard");
  /** The open unit's Manage page (`/dashboard/flocks/[id]`), under Livestock. */
  const [flockId, setFlockId] = useState<string | null>(null);
  /** The open customer's or supplier's statement. */
  const [partnerId, setPartnerId] = useState<string | null>(null);
  const [stockItemId, setStockItemId] = useState<string | null>(null);
  /** The flock a "Quick sell" starts on (`/dashboard/sales?sellBatchId=`). */
  const [sellFlockId, setSellFlockId] = useState<string | null>(null);
  /** The page opens with its form showing (the web's `?quick=`). */
  const [quick, setQuick] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("farm");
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

  useAppEvent("records-changed", () => {
    void load();
    if (!isBusy()) setRound((n) => n + 1);
  });
  useAppEvent("sync-status", () => {
    api.syncStatus().then(
      (sync) => setData((data) => data && { ...data, sync }),
      () => {},
    );
  });

  // Each page opens at its top, not where the last one was scrolled to.
  const main = useRef<HTMLElement>(null);
  useEffect(() => {
    if (main.current) main.current.scrollTop = 0;
  }, [page, flockId, partnerId, stockItemId]);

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
  if (!sync.loaded) return <FirstLoad sync={sync} account={account} />;
  /** Opens a page from its start, as following a link does on the web. */
  const go = (target: Page, options: { flock?: string; sell?: string; quick?: boolean; settings?: SettingsTab } = {}) => {
    setPage(target);
    setFlockId(options.flock ?? null);
    setSellFlockId(options.sell ?? null);
    setQuick(options.quick ?? false);
    setSettingsTab(options.settings ?? "farm");
    setPartnerId(null);
    setStockItemId(null);
  };
  const goHome = () => go("dashboard");
  const openFlock = (id: string) => go("flocks", { flock: id });
  const section = PARENT[page] ?? page;

  return (
    <ToastProvider>
      <div className="flex h-screen overflow-hidden bg-page text-fg">
        <aside className="flex w-60 shrink-0 flex-col border-r border-fg/[0.08] bg-card">
          <div className="flex items-center gap-3 border-b border-fg/[0.08] px-5 py-4">
            <img src={logo} alt="" className="h-10 w-10 shrink-0 rounded-lg object-cover" />
            <div className="min-w-0">
              <p className="text-base font-semibold tracking-tight">Poultry Ledger</p>
              <p className="mt-0.5 truncate text-sm text-fg-3">{session.farmName}</p>
            </div>
          </div>
          <nav aria-label="Main" className="custom-scrollbar min-h-0 flex-1 space-y-1 overflow-y-auto p-3">
            {DASHBOARD.roles.includes(session.role) ? (
              <div className="pb-2">
                <NavItem
                  active={page === "dashboard"}
                  onClick={goHome}
                  icon={<DASHBOARD.Icon className="h-4 w-4" strokeWidth={1.5} />}
                  label={DASHBOARD.label}
                />
              </div>
            ) : null}
            {NAV_GROUPS.map((group) => {
              const items = group.items.filter((item) => item.roles.includes(session.role));
              if (items.length === 0) return null;
              return (
                <div key={group.name} className="space-y-1 pb-3">
                  <p className="px-3 pb-1 pt-2 text-xs font-medium text-fg-3">{group.name}</p>
                  {items.map(({ page: target, label, Icon }) => (
                    <NavItem
                      key={target}
                      active={section === target}
                      onClick={() => go(target)}
                      icon={<Icon className="h-4 w-4" strokeWidth={1.5} />}
                      label={label}
                    />
                  ))}
                </div>
              );
            })}
          </nav>
          <SyncCorner sync={sync} local={session.localOnly} version={data.info.version} onOpen={() => setSyncOpen(true)} />
        </aside>

        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          {session.localOnly ? (
            <div role="note" className="flex items-center justify-between gap-4 border-b border-yolk/30 bg-yolk/10 px-6 py-2 text-sm text-fg-2">
              <p>
                <span className="font-semibold text-fg">Working without an account.</span> Everything you enter stays on this computer.
              </p>
              <button
                type="button"
                className="shrink-0 rounded-lg px-3 py-1.5 font-medium text-fg underline hover:bg-fg/[0.06] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
                onClick={() => setSyncOpen(true)}
              >
                Sign in
              </button>
            </div>
          ) : sync.readOnly ? (
            <div role="alert" className="border-b border-neg/30 bg-neg/10 px-6 py-2.5 text-sm text-fg-2">
              <span className="font-semibold text-fg">Read only.</span> {sync.readOnly}
            </div>
          ) : null}
          {data.info.recoveredFrom ? (
            <div role="alert" className="border-b border-neg/30 bg-neg/10 px-6 py-2.5 text-sm text-fg-2">
              <span className="font-semibold text-fg">Some entries may be missing.</span> The database was damaged or missing when the app started,
              so the copy from {takenLabel(data.info.recoveredFrom)} was opened. Check what you entered since then. A damaged file is kept, not deleted.
            </div>
          ) : null}
          <main ref={main} className="custom-scrollbar min-h-0 flex-1 overflow-y-auto">
            <ErrorBoundary key={SELF_LOADING.includes(page) ? `${page} ${round}` : page}>
            {!NAV.find((n) => n.page === section)?.canView(session) ? (
              <Unauthorized />
            ) : page === "dashboard" ? (
              <DashboardPage
                session={session}
                currency={currency}
                eggsPerCrate={data.eggSettings.eggsPerCrate}
                version={data}
                onRegister={() => go("flocks", { quick: true })}
                onOpenFlock={openFlock}
                onOpenInventory={() => go("inventory")}
                onQuick={(target) => go(target, { quick: true })}
              />
            ) : page === "compare" ? (
              <ComparePage currency={currency} onHome={goHome} />
            ) : page === "reports" ? (
              <ReportsPage
                flocks={data.flocks}
                eggsPerCrate={data.eggSettings.eggsPerCrate}
                currency={currency}
                onOpenFlock={openFlock}
              />
            ) : page === "profile" ? (
              <ProfilePage onChanged={load} />
            ) : page === "inbox" ? (
              <InboxPage
                canEditReminders={isLeader(session)}
                onHome={goHome}
                onOpen={(target) => go(target)}
                onOpenReminders={() => go("settings", { settings: "notifications" })}
              />
            ) : page === "team" ? (
              <TeamPage role={session.role} />
            ) : page === "audit" ? (
              <AuditPage currency={currency} onChanged={load} />
            ) : page === "settings" ? (
              <SettingsPage
                initialTab={settingsTab}
                onChanged={load}
                onOpenHouses={() => go("houses")}
                onOpenTrash={() => go("trash")}
              />
            ) : page === "trash" ? (
              <TrashPage currency={currency} onBack={() => go("settings")} onChanged={load} />
            ) : page === "flock-reports" ? (
              <FlockPerformancePage currency={currency} onHome={goHome} onBack={() => go("flocks")} />
            ) : page === "egg-analytics" ? (
              <EggAnalyticsPage eggsPerCrate={data.eggSettings.eggsPerCrate} onHome={goHome} onBack={() => go("eggs")} />
            ) : page === "feed-analytics" ? (
              <FeedAnalyticsPage onHome={goHome} onBack={() => go("feed")} />
            ) : page === "sales-analytics" ? (
              <SalesAnalyticsPage currency={currency} onHome={goHome} onBack={() => go("sales")} />
            ) : page === "houses" ? (
              <HousesPage houses={data.houses} canEdit={session.canEditHouses} onChanged={load} openAddOnLoad={quick} />
            ) : page === "flocks" && flockId ? (
              <FlockDetailPage
                key={flockId}
                id={flockId}
                eggsPerCrate={data.eggSettings.eggsPerCrate}
                currency={currency}
                canEditHealth={session.canEditHealth}
                onHome={goHome}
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
                onSell={(id) => go("sales", { sell: id })}
                onOpenReports={() => go("flock-reports")}
                openAddOnLoad={quick}
              />
            ) : page === "eggs" ? (
              <EggsPage
                flocks={data.flocks}
                logs={data.eggs}
                sales={data.eggSales}
                currency={currency}
                onOpenFlock={openFlock}
                onOpenSales={() => go("sales")}
                onOpenAnalytics={() => go("egg-analytics")}
                openLogOnLoad={quick}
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
                onOpenInventory={() => go("inventory")}
                onOpenAnalytics={() => go("feed-analytics")}
                openLogOnLoad={quick}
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
                onHome={goHome}
              />
            ) : page === "inventory" && stockItemId ? (
              <InventoryUsagePage
                key={stockItemId}
                id={stockItemId}
                currency={currency}
                onBack={() => setStockItemId(null)}
                onOpenFlock={openFlock}
              />
            ) : page === "inventory" ? (
              <InventoryPage
                canEdit={session.canEditInventory}
                currency={currency}
                eggsPerCrate={data.eggSettings.eggsPerCrate}
                onChanged={load}
                onOpenItem={setStockItemId}
                openAddOnLoad={quick}
              />
            ) : page === "sales" ? (
              <SalesPage
                key={sellFlockId ?? "sales"}
                canEdit={session.canEditSales}
                canViewCustomers={session.canViewCustomers}
                currency={currency}
                sellFlockId={sellFlockId}
                openSellOnLoad={quick}
                onChanged={load}
                onOpenCustomers={() => go("customers")}
                onOpenAnalytics={() => go("sales-analytics")}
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
                onOpenFlock={openFlock}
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
            </ErrorBoundary>
          </main>
        </div>
      </div>
      <SyncDialog isOpen={syncOpen} onClose={() => setSyncOpen(false)} sync={sync} account={account} />
    </ToastProvider>
  );
}

// Port of poultry-pms src/app/dashboard/eggs (page.tsx, EggsView.tsx,
// EggActions.tsx and EggProductionHistoryPanel.tsx). Not yet here: the
// CSV / PDF downloads and "Egg analytics".

import { useMemo, useState } from "react";
import { ArrowUpRight, Pencil, Plus, Trash2 } from "lucide-react";
import type { EggLogView } from "../bindings/EggLogView";
import type { EggSaleView } from "../bindings/EggSaleView";
import type { EggSettingsView } from "../bindings/EggSettingsView";
import type { FlockView } from "../bindings/FlockView";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCount, formatCurrency, formatDate, formatShortDate } from "../lib/format";
import { g } from "../lib/graphite";
import { DeleteConfirmationDialog, Dialog, QUICK_ICON, quickButtonClass } from "../components/ui";
import { useToast } from "../components/toast";
import { EggForm } from "./EggForm";

type StockFilter = "active" | "sold_out" | "all";
type PanelTab = "production" | "sales";

const usableEggs = (log: EggLogView) => Math.max(0, log.eggsCollected - Number(log.unusableCount || 0));
const soldEggs = (log: EggLogView) => Math.max(0, usableEggs(log) - Number(log.eggsRemaining || 0));
const pct = (part: number, whole: number) => (whole > 0 ? Math.round((part / whole) * 100) : 0);

/** `formatCratesAndEggs`: "3 crates / 4 eggs". */
export function formatCratesAndEggs(eggs: number, eggsPerCrate: number): string {
  const epc = eggsPerCrate > 0 ? eggsPerCrate : 30;
  const total = Math.max(0, Math.floor(Number(eggs) || 0));
  const crates = Math.floor(total / epc);
  const remainder = total % epc;
  const crateLabel = crates === 1 ? "crate" : "crates";
  if (remainder === 0) return `${crates} ${crateLabel}`;
  return `${crates} ${crateLabel} / ${remainder} eggs`;
}

/** The page's today / last 7 days totals (every egg laid, as the web sums them). */
export function collectionTotals(logs: EggLogView[], now = new Date()) {
  const today = now.toDateString();
  const weekAgo = new Date(now);
  weekAgo.setDate(weekAgo.getDate() - 7);
  let todayTotal = 0;
  let weekTotal = 0;
  for (const log of logs) {
    const date = new Date(log.logDate);
    if (date.toDateString() === today) todayTotal += log.eggsCollected;
    if (date >= weekAgo) weekTotal += log.eggsCollected;
  }
  return { todayTotal, weekTotal };
}

export default function EggsPage({
  flocks,
  logs,
  sales,
  settings,
  currency,
  canEdit,
  onChanged,
  onOpenFlock,
  onOpenSales,
}: {
  flocks: FlockView[];
  logs: EggLogView[];
  /** Completed egg sales, newest first. */
  sales: EggSaleView[];
  settings: EggSettingsView;
  currency: string;
  canEdit: boolean;
  onChanged: () => void;
  onOpenFlock: (id: string) => void;
  onOpenSales: () => void;
}) {
  const { eggsPerCrate } = settings;
  const layerBatches = flocks.filter((b) => b.type === "POULTRY_LAYER" && b.status === "active");
  const [logFor, setLogFor] = useState<string | null>(null);
  const { todayTotal, weekTotal } = collectionTotals(logs);
  const todayCrates = Math.floor(todayTotal / eggsPerCrate);
  const todayLoose = todayTotal % eggsPerCrate;
  const weekCrates = Math.floor(weekTotal / eggsPerCrate);
  const weekLoose = weekTotal % eggsPerCrate;

  return (
    <div className="flex w-full flex-col gap-6 px-4 py-8">
      <div className="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
        <div>
          <h1 className={g.title}>Egg production</h1>
          <p className={`mt-2 text-sm ${g.secondary}`}>Daily collection and stock for your layer flocks</p>
        </div>
        {canEdit && (
          <button type="button" onClick={() => setLogFor("")} className={g.buttonPrimary}>
            <Plus className="h-4 w-4" strokeWidth={1.5} />
            Log production
          </button>
        )}
      </div>

      <div className="grid grid-cols-1 gap-6 xl:grid-cols-4">
        <section className={`${g.card} xl:col-span-3`}>
          <div className={`flex items-baseline justify-between border-b ${g.hairline} px-5 py-4`}>
            <h2 className={g.sectionTitle}>Layer flocks</h2>
            <span className={`${g.ledger} tabular-nums`}>{layerBatches.length} active</span>
          </div>
          <div className="p-5">
            {layerBatches.length === 0 ? (
              <p className={`rounded-xl border border-dashed ${g.hairline} py-12 text-center text-sm ${g.secondary}`}>
                No active layer flocks
              </p>
            ) : (
              <ul className="grid gap-2 md:grid-cols-2">
                {layerBatches.map((batch, index) => (
                  <li key={batch.id} className={`${g.tile} flex items-center justify-between gap-4 px-4 py-3`}>
                    <div className="min-w-0">
                      <p className={`truncate text-sm font-medium ${g.text}`}>{batch.batchName || `Layer flock ${index + 1}`}</p>
                      <p className={`${g.ledger} truncate tabular-nums`}>
                        {batch.houseName || "No house"} · {formatCount(batch.currentCount)}{" "}
                        {batch.type.toLowerCase().includes("poultry") ? "birds" : "animals"}
                      </p>
                    </div>
                    {canEdit && (
                      <button type="button" onClick={() => setLogFor(batch.id)} className={`${g.buttonSecondary} h-8 px-3`}>
                        Log production
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </section>

        <section className={`${g.card} flex flex-col p-5`}>
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0">
              <h2 className={`text-sm ${g.secondary}`}>Collected today</h2>
              <p className={`mt-2 text-3xl font-medium leading-none tabular-nums ${g.text}`}>
                {todayCrates} {todayCrates === 1 ? "crate" : "crates"}
              </p>
              <p className={`mt-2 ${g.ledger} tabular-nums`}>
                {todayLoose > 0 ? `+ ${todayLoose} loose · ` : ""}
                {formatCount(todayTotal)} eggs
              </p>
              <p className={`mt-1 ${g.ledger} tabular-nums`}>
                Open crate · {Math.min(todayLoose, eggsPerCrate)} of {eggsPerCrate}
              </p>
            </div>
            <EggTray filled={todayLoose} size={eggsPerCrate} />
          </div>
          <div className={`mt-auto flex items-baseline justify-between border-t ${g.hairline} pt-3`}>
            <span className={`text-sm ${g.secondary}`}>Last 7 days</span>
            <span className={`text-sm font-medium tabular-nums ${g.text}`}>
              {weekCrates} {weekCrates === 1 ? "crate" : "crates"}
              {weekLoose > 0 ? ` / ${weekLoose} eggs` : ""}
            </span>
          </div>
        </section>
      </div>

      <EggHistory
        logs={logs}
        sales={sales}
        layerBatches={layerBatches}
        settings={settings}
        currency={currency}
        canEdit={canEdit}
        onChanged={onChanged}
        onOpenFlock={onOpenFlock}
        onOpenSales={onOpenSales}
      />

      <Dialog isOpen={logFor !== null} onOpenChange={(open) => !open && setLogFor(null)} title="Log egg production">
        {logFor !== null && (
          <EggForm
            batches={layerBatches}
            settings={settings}
            defaultBatchId={logFor || undefined}
            onClose={() => setLogFor(null)}
            onSaved={onChanged}
          />
        )}
      </Dialog>
    </div>
  );
}

/** The open crate: one cell per egg slot, the loose eggs collected today filled in. */
function EggTray({ filled, size }: { filled: number; size: number }) {
  const slots = Math.min(Math.max(size, 1), 60);
  const columns = slots === 30 ? 6 : Math.ceil(Math.sqrt(slots));
  return (
    <div
      className="mb-4 grid w-fit shrink-0 gap-1 rounded-lg border border-fg/[0.06] bg-page p-2"
      style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
      aria-hidden="true"
    >
      {Array.from({ length: slots }, (_, i) => (
        <span
          key={i}
          className={
            i < filled
              ? "h-2.5 w-2 rounded-[50%] bg-yolk shadow-[inset_0_-1px_0_rgba(0,0,0,0.18)]"
              : "h-2.5 w-2 rounded-[50%] border border-fg/[0.1]"
          }
        />
      ))}
    </div>
  );
}

export function EggHistory({
  logs,
  sales,
  layerBatches,
  settings,
  currency,
  canEdit,
  onChanged,
  onOpenFlock,
  onOpenSales,
}: {
  logs: EggLogView[];
  sales: EggSaleView[];
  layerBatches: FlockView[];
  settings: EggSettingsView;
  currency: string;
  canEdit: boolean;
  onChanged: () => void;
  onOpenFlock: (id: string) => void;
  onOpenSales: () => void;
}) {
  const { eggsPerCrate } = settings;
  const [tab, setTab] = useState<PanelTab>("production");
  const [stockFilter, setStockFilter] = useState<StockFilter>("active");

  const filteredLogs = useMemo(
    () =>
      logs.filter((log) => {
        const remaining = Number(log.eggsRemaining || 0);
        const collected = Number(log.eggsCollected || 0);
        if (stockFilter === "active") return remaining > 0 && collected > 0;
        if (stockFilter === "sold_out") return collected > 0 && remaining <= 0;
        return collected > 0 || Number(log.unusableCount || 0) > 0;
      }),
    [logs, stockFilter],
  );

  const summary = useMemo(() => {
    let totalUsable = 0;
    let totalRemaining = 0;
    let totalSold = 0;
    for (const log of logs) {
      totalUsable += usableEggs(log);
      totalRemaining += Number(log.eggsRemaining || 0);
      totalSold += soldEggs(log);
    }
    return { totalUsable, totalRemaining, totalSold };
  }, [logs]);

  return (
    <section className={`${g.card} flex flex-col overflow-hidden`}>
      <div className={`space-y-4 border-b ${g.hairline} px-5 py-4`}>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className={g.sectionTitle}>Egg stock and history</h2>
            <p className={`mt-1 text-sm ${g.secondary}`}>The oldest collections sell first</p>
          </div>
          <div className="flex items-center gap-2">
            <div role="tablist" aria-label="History" className={g.segmented}>
              {(
                [
                  ["production", "Production"],
                  ["sales", "Sales"],
                ] as const
              ).map(([value, label]) => (
                <button
                  key={value}
                  type="button"
                  role="tab"
                  aria-selected={tab === value}
                  onClick={() => setTab(value)}
                  className={cn(g.segment, tab === value ? g.segmentOn : g.segmentOff)}
                >
                  {label}
                </button>
              ))}
            </div>
            <button type="button" onClick={onOpenSales} className={g.buttonQuiet}>
              Sales page
              <ArrowUpRight className="h-4 w-4" strokeWidth={1.5} />
            </button>
          </div>
        </div>

        <dl className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          {[
            { label: "In stock", eggs: summary.totalRemaining, note: `${pct(summary.totalRemaining, summary.totalUsable)}% of usable` },
            { label: "Sold", eggs: summary.totalSold, note: `${pct(summary.totalSold, summary.totalUsable)}% of usable` },
            { label: "Usable logged", eggs: summary.totalUsable, note: "all collections" },
          ].map((item) => (
            <div key={item.label} className={`${g.tile} min-w-0 px-4 py-3`}>
              <dt className={`text-sm ${g.secondary}`}>{item.label}</dt>
              <dd className={`mt-1 truncate text-xl font-medium tabular-nums ${g.text}`}>
                {formatCratesAndEggs(item.eggs, eggsPerCrate)}
              </dd>
              <dd className={`mt-1 truncate ${g.ledger} tabular-nums`}>
                {formatCount(item.eggs)} eggs · {item.note}
              </dd>
            </div>
          ))}
        </dl>

        {tab === "production" ? (
          <div role="radiogroup" aria-label="Stock filter" className={`${g.segmented} w-fit`}>
            {(
              [
                ["active", "In stock"],
                ["sold_out", "Sold out"],
                ["all", "All logs"],
              ] as const
            ).map(([value, label]) => (
              <button
                key={value}
                type="button"
                role="radio"
                aria-checked={stockFilter === value}
                onClick={() => setStockFilter(value)}
                className={cn(g.segment, stockFilter === value ? g.segmentOn : g.segmentOff)}
              >
                {label}
              </button>
            ))}
          </div>
        ) : null}
      </div>

      {tab === "sales" ? (
        <EggSalesTable sales={sales} eggsPerCrate={eggsPerCrate} currency={currency} />
      ) : filteredLogs.length === 0 ? (
        <p className={`px-5 py-12 text-center text-sm ${g.secondary}`}>No collections match this filter</p>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full">
            <thead>
              <tr className={`border-b ${g.hairline} text-left text-sm ${g.muted}`}>
                <th scope="col" className="h-11 px-5 font-semibold">Collection</th>
                <th scope="col" className="h-11 px-5 font-semibold">Remaining</th>
                <th scope="col" className="h-11 px-5 font-semibold">Sold</th>
                <th scope="col" className="hidden h-11 px-5 font-semibold lg:table-cell">Sizes</th>
                <th scope="col" className="h-11 px-5 font-semibold">Status</th>
                <th scope="col" className="h-11 px-5 text-right font-semibold">
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-fg/[0.06]">
              {filteredLogs.map((log, index) => (
                <EggLogRow
                  key={log.id}
                  log={log}
                  label={log.batchName || `Livestock ${index + 1}`}
                  eggsPerCrate={eggsPerCrate}
                  onOpen={onOpenFlock}
                  actions={
                    canEdit ? (
                      <EggLogActions log={log} batches={layerBatches} settings={settings} onChanged={onChanged} />
                    ) : null
                  }
                />
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

function EggLogRow({
  log,
  label,
  eggsPerCrate,
  onOpen,
  actions,
}: {
  log: EggLogView;
  label: string;
  eggsPerCrate: number;
  onOpen: (id: string) => void;
  actions: React.ReactNode;
}) {
  const remaining = Number(log.eggsRemaining || 0);
  const sold = pct(soldEggs(log), usableEggs(log));
  const inStock = pct(remaining, usableEggs(log));
  const unusable = Number(log.unusableCount || 0);
  return (
    <tr
      onDoubleClick={(e) => {
        const target = e.target as HTMLElement;
        if (!log.batchId || !e.currentTarget.contains(target)) return;
        if (target.closest('button, a, input, select, textarea, [role="dialog"]')) return;
        onOpen(log.batchId);
      }}
      title={log.batchId ? "Double-click to open the batch" : undefined}
      className="cursor-pointer select-none transition-colors duration-150 hover:bg-fg/[0.04]"
    >
      <td className="max-w-[240px] px-5 py-4 align-top">
        <p className={`truncate text-base font-semibold ${g.text}`}>{label}</p>
        <p className={`mt-0.5 font-mono text-sm font-medium tabular-nums ${g.muted}`}>{formatShortDate(log.logDate)}</p>
      </td>
      <td className="whitespace-nowrap px-5 py-4 align-top">
        <p className={`text-base font-semibold tabular-nums ${g.text}`}>{formatCratesAndEggs(remaining, eggsPerCrate)}</p>
        <p className={`mt-0.5 text-sm font-medium ${g.muted}`}>
          of <span className="tabular-nums">{formatCratesAndEggs(log.eggsCollected, eggsPerCrate)}</span> collected
        </p>
      </td>
      <td className="w-56 min-w-44 px-5 py-4 align-top">
        <div className="flex items-baseline justify-between gap-3">
          <span className={`text-base font-semibold tabular-nums ${g.text}`}>
            {formatCratesAndEggs(soldEggs(log), eggsPerCrate)}
          </span>
          <span className={`text-sm font-medium tabular-nums ${g.muted}`}>{sold}%</span>
        </div>
        <div
          className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-fg/[0.06]"
          role="img"
          aria-label={`${sold}% sold, ${inStock}% in stock`}
        >
          <div className="h-full rounded-full bg-accent" style={{ width: `${sold}%` }} />
        </div>
      </td>
      <td className="hidden whitespace-nowrap px-5 py-4 align-top lg:table-cell">
        <p className={`text-base font-semibold tabular-nums ${log.isSorted ? g.text : g.muted}`}>
          {log.isSorted ? `${log.smallCount || 0} / ${log.mediumCount || 0} / ${log.largeCount || 0}` : "Not sorted"}
        </p>
        <p className={`mt-0.5 text-sm font-medium ${unusable > 0 ? "text-neg-solid" : g.muted}`}>
          {log.isSorted ? "S / M / L · " : ""}
          <span className="tabular-nums">{unusable}</span> unusable
        </p>
      </td>
      <td className="whitespace-nowrap px-5 py-4 align-top">
        <span className="inline-flex items-center gap-2 whitespace-nowrap text-xs text-fg-2">
          <span className={cn("h-1.5 w-1.5 rounded-full", remaining > 0 ? "bg-pos" : "bg-fg-3")} />
          {remaining > 0 ? "In stock" : "Sold out"}
        </span>
      </td>
      <td className="whitespace-nowrap px-5 py-3 align-top">{actions}</td>
    </tr>
  );
}

function EggLogActions({
  log,
  batches,
  settings,
  onChanged,
}: {
  log: EggLogView;
  batches: FlockView[];
  settings: EggSettingsView;
  onChanged: () => void;
}) {
  const toast = useToast();
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);

  async function confirmDelete(reason: string) {
    setBusy(true);
    try {
      await api.eggDelete(log.id, reason);
      setDeleting(false);
      onChanged();
    } catch (err) {
      toast.error(errorMessage(err) || "Failed to delete log");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex items-center justify-end gap-2">
      <button type="button" aria-label="Edit egg record" title="Edit" onClick={() => setEditing(true)} className={quickButtonClass("edit")}>
        <Pencil {...QUICK_ICON} />
      </button>
      <button
        type="button"
        aria-label="Delete egg record"
        title="Delete"
        onClick={() => setDeleting(true)}
        className={quickButtonClass("delete")}
      >
        <Trash2 {...QUICK_ICON} />
      </button>

      <Dialog isOpen={editing} onOpenChange={setEditing} title="Edit production log">
        {editing && (
          <EggForm log={log} batches={batches} settings={settings} onClose={() => setEditing(false)} onSaved={onChanged} />
        )}
      </Dialog>
      <DeleteConfirmationDialog
        isOpen={deleting}
        onClose={() => setDeleting(false)}
        onConfirm={confirmDelete}
        itemName={`Egg collection log (${new Date(log.logDate).toLocaleDateString()})`}
        isLoading={busy}
      />
    </div>
  );
}

/** Free eggs in a sale: only the "free items" kind of discount gives any. */
function giveawayEggs(row: EggSaleView) {
  const unitPrice = Number(row.unitPrice);
  const discount = Number(row.lineDiscountAmount || 0);
  if (row.lineDiscountType !== "item" || unitPrice <= 0 || discount <= 0) return 0;
  return Math.max(0, Math.round(discount / unitPrice));
}

export const giveawayCrates = (row: EggSaleView, eggsPerCrate: number) =>
  Math.max(0, Math.round(giveawayEggs(row) / (eggsPerCrate > 0 ? eggsPerCrate : 30)));

export const paidEggs = (row: EggSaleView) => Math.max(0, Math.max(0, Math.floor(row.quantity || 0)) - giveawayEggs(row));

const th = "px-4 py-3 text-left text-xs font-normal text-fg-3 whitespace-nowrap";
const thNum = "px-4 py-3 text-right text-xs font-normal text-fg-3 whitespace-nowrap";
const td = "px-4 py-3 whitespace-nowrap text-sm text-fg-2";
const tdNum = "px-4 py-3 whitespace-nowrap text-right text-sm tabular-nums text-fg";

export function EggSalesTable({ sales, eggsPerCrate, currency }: { sales: EggSaleView[]; eggsPerCrate: number; currency: string }) {
  return (
    <div className="overflow-auto">
      <table className="w-full min-w-[960px]">
        <thead className={`border-b ${g.hairline}`}>
          <tr>
            <th className={th}>Date</th>
            <th className={th}>Customer</th>
            <th className={th}>Product</th>
            <th className={thNum}>Quantity</th>
            <th className={thNum}>Giveaway</th>
            <th className={thNum}>Unit price</th>
            <th className={thNum}>Total</th>
          </tr>
        </thead>
        <tbody>
          {sales.length === 0 ? (
            <tr>
              <td colSpan={7} className={`px-4 py-12 text-center text-sm ${g.secondary}`}>
                No completed egg sales yet
              </td>
            </tr>
          ) : (
            sales.map((row) => {
              const free = giveawayCrates(row, eggsPerCrate);
              return (
                <tr key={row.id} className="border-b border-fg/[0.06] transition-colors duration-150 hover:bg-fg/[0.03]">
                  <td className={`${td} font-mono text-xs tabular-nums`}>{formatDate(row.orderDate)}</td>
                  <td className={`${td} font-medium text-fg`}>{row.customerName || "Walk-in customer"}</td>
                  <td className={td}>{row.product}</td>
                  <td className={tdNum}>{formatCratesAndEggs(paidEggs(row), eggsPerCrate)}</td>
                  <td className={free > 0 ? tdNum : `${tdNum} text-fg-3`}>
                    {free > 0 ? `${free} ${free === 1 ? "crate" : "crates"}` : "–"}
                  </td>
                  <td className={tdNum}>{formatCurrency(row.unitPrice, currency)}</td>
                  <td className={`${tdNum} font-medium`}>{formatCurrency(row.totalPrice, currency)}</td>
                </tr>
              );
            })
          )}
        </tbody>
      </table>
    </div>
  );
}

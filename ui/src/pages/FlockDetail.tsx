// Port of poultry-pms src/app/dashboard/flocks/[id] (page.tsx,
// FlockDetailClient.tsx and FlockLogsHistory.tsx): one unit's Manage page.
// The PDF report comes with the reports phase.

import { useCallback, useEffect, useMemo, useState } from "react";
import type { ElementType, ReactNode } from "react";
import { Activity, Banknote, ChevronRight, Egg, History, Home, Pill, Scale, ShoppingCart, Skull, Wheat } from "lucide-react";
import type { ExpenseLine } from "../bindings/ExpenseLine";
import type { FlockDetailView } from "../bindings/FlockDetailView";
import type { FlockLogs } from "../bindings/FlockLogs";
import type { InitialCosts } from "../bindings/InitialCosts";
import type { PersonView } from "../bindings/PersonView";
import type { RevenueLine } from "../bindings/RevenueLine";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCount, formatCurrency, formatShortDate } from "../lib/format";
import { Dialog } from "../components/ui";
import { EggTrendPanel, FinanceTrendPanel, MortalityTrendPanel, SalesTrendPanel } from "./FlockCharts";
import { FlockHealthSchedule } from "./FlockHealthSchedule";
import { FlockQuickLog } from "./FlockQuickLog";
import { HeadCount, Panel, PanelHeader, WorkerStamp, flockButtonClass, segmentClass, tone } from "./flock-ui";

export default function FlockDetailPage({
  id,
  eggsPerCrate = 30,
  currency,
  canEditHealth,
  onBack,
  onChanged,
}: {
  id: string;
  eggsPerCrate?: number;
  currency: string;
  canEditHealth: boolean;
  /** Back to the Livestock list (the breadcrumb). */
  onBack: () => void;
  /** Something was saved: the rest of the app reloads too. */
  onChanged: () => void;
}) {
  const [data, setData] = useState<FlockDetailView | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setData(await api.flockDetail(id));
      setError(null);
    } catch (err) {
      setError(errorMessage(err));
    }
  }, [id]);

  useEffect(() => {
    void load();
  }, [load]);

  const changed = useCallback(() => {
    void load();
    onChanged();
  }, [load, onChanged]);

  if (error) {
    return (
      <div className="mx-auto max-w-7xl px-4 py-8">
        <div className="rounded-lg border border-neg/40 bg-card p-4 text-sm text-neg">{error}</div>
      </div>
    );
  }
  if (data === undefined) return <div className="mx-auto max-w-7xl px-4 py-8 text-fg-3">Loading…</div>;
  if (data === null) {
    // The web's notFound().
    return (
      <div className="mx-auto max-w-7xl px-4 py-8">
        <Breadcrumbs onHome={onBack} items={[{ label: "Livestock", onClick: onBack }, { label: "Unit details" }]} />
        <p className="text-sm text-fg-2">This unit could not be found.</p>
      </div>
    );
  }

  const { batch } = data;
  return (
    <div className="mx-auto max-w-7xl px-4 py-8">
      <Breadcrumbs onHome={onBack} items={[{ label: "Livestock", onClick: onBack }, { label: batch.batchName || "Unit details" }]} />

      <header className="mb-6 flex flex-col gap-5 md:flex-row md:items-end md:justify-between">
        <div className="min-w-0">
          <h1 className="text-[32px] font-semibold leading-tight text-fg">{batch.batchName || "Unit details"}</h1>
          <p className="mt-1 text-sm text-fg-2">
            {batch.breedLabel} · {batch.houseName || "House not named"}
          </p>
          <HeadCount
            className="mt-4 max-w-xs"
            current={batch.currentCount}
            initial={batch.initialCount}
            isolated={batch.isolationCount || 0}
            active={batch.isActive}
          />
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <FlockLogsHistory batchName={batch.batchName} logs={data.logs} expenses={data.finance?.expenseBreakdown ?? null} currency={currency} />
        </div>
      </header>

      <FlockDetailBody data={data} eggsPerCrate={eggsPerCrate} currency={currency} canEditHealth={canEditHealth} onChanged={changed} />
    </div>
  );
}

/** `Breadcrumbs`: the home icon, then each step. */
function Breadcrumbs({ items, onHome }: { items: { label: string; onClick?: () => void }[]; onHome: () => void }) {
  return (
    <nav aria-label="Breadcrumb" className="mb-6 flex flex-wrap items-center gap-x-3 gap-y-1 text-lg font-medium text-fg-2">
      <button type="button" onClick={onHome} className="group flex items-center gap-1 transition-colors hover:text-fg">
        <Home className="h-5 w-5 transition-transform" aria-label="Dashboard" />
      </button>
      {items.map((item, index) => (
        <span key={index} className="contents">
          <ChevronRight className="h-5 w-5 text-fg-3" aria-hidden="true" />
          {item.onClick ? (
            <button type="button" onClick={item.onClick} className="transition-colors hover:text-fg">
              {item.label}
            </button>
          ) : (
            <span aria-current="page" className="font-semibold text-fg">
              {item.label}
            </span>
          )}
        </span>
      ))}
    </nav>
  );
}

export function FlockDetailBody({
  data,
  eggsPerCrate = 30,
  currency,
  canEditHealth,
  onChanged,
}: {
  data: FlockDetailView;
  eggsPerCrate?: number;
  currency: string;
  canEditHealth: boolean;
  onChanged: () => void;
}) {
  const { batch, logs, metrics, finance } = data;
  const money = (v: number) => formatCurrency(v, currency);
  const showEggs = metrics.isLayer || metrics.totalEggs > 0;
  const showSales = finance !== null && (data.salesDaily.length > 0 || finance.totalRevenue > 0);

  return (
    <div className="space-y-6">
      <FlockQuickLog
        batchId={batch.id}
        batchName={batch.batchName || "This batch"}
        currentCount={batch.currentCount}
        isLayer={metrics.isLayer}
        feedInventory={data.feedInventory}
        allocationBatches={data.allocationBatches}
        canEditFinance={data.canEditFinance}
        currency={currency}
        onChanged={onChanged}
      />

      <div className="grid grid-cols-2 gap-px overflow-hidden rounded-xl border border-fg/[0.08] bg-raised-2 lg:grid-cols-4">
        <Stat title="Current age" value={`${formatCount(metrics.ageInDays)} days`} subtext={`Arrived ${formatShortDate(batch.arrivalDate)}`} />
        <Stat
          title="Feed conversion (FCR)"
          value={metrics.fcr > 0 ? metrics.fcr.toFixed(2) : "—"}
          subtext={`${formatCount(metrics.totalFeed)} bags fed`}
        />
        <Stat
          title="Mortality rate"
          value={`${metrics.mortalityRate.toFixed(1)}%`}
          subtext={`${formatCount(metrics.totalMortality)} deaths in total`}
        />
        <Stat
          title="Current stock"
          value={formatCount(batch.currentCount)}
          subtext={batch.isolationCount > 0 ? `${formatCount(batch.isolationCount)} in isolation` : `from ${formatCount(batch.initialCount)}`}
        />
      </div>

      {finance ? (
        <div className="grid grid-cols-1 gap-px overflow-hidden rounded-xl border border-fg/[0.08] bg-raised-2 sm:grid-cols-3">
          <Stat title="Total revenue" value={money(finance.totalRevenue)} subtext="From sales" />
          <Stat
            title="Total expenses"
            value={money(finance.totalExpenses)}
            subtext={
              [
                finance.initialInvestment > 0 ? `${money(finance.initialInvestment)} initial` : null,
                finance.consumptionAllocatedTotal > 0 ? `${money(finance.consumptionAllocatedTotal)} feed & med` : null,
                finance.generalAllocatedTotal > 0 ? `${finance.headcountSharePct}% general` : null,
              ]
                .filter(Boolean)
                .join(" · ") || "Operating costs"
            }
          />
          <Stat
            title="Net profit"
            value={money(finance.netProfit)}
            valueClassName={finance.netProfit >= 0 ? tone.accent : tone.negative}
            subtext={finance.netProfit >= 0 ? "In profit" : "In loss"}
          />
        </div>
      ) : null}

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
        <div className="min-w-0 space-y-6 lg:col-span-2">
          <FinanceTrendPanel finance={finance} currency={currency} />
          {showEggs ? <EggTrendPanel data={data.eggDaily} eggsPerCrate={eggsPerCrate} /> : null}
          <MortalityTrendPanel data={data.mortalityDaily} />
          {showSales ? <SalesTrendPanel data={data.salesDaily} currency={currency} /> : null}
        </div>

        {/* On wide screens the sidebar stretches to the charts column's height,
            so Recent activity fills what is left. */}
        <div className="min-w-0 space-y-6 lg:flex lg:flex-col">
          <FlockHealthSchedule
            batchId={batch.id}
            vaccinations={logs.vaccinations}
            medications={logs.medications}
            vaccineInventory={data.vaccineInventory}
            medicineInventory={data.medicineInventory}
            canEdit={canEditHealth}
            onChanged={onChanged}
          />

          {finance ? <RevenueBreakdown rows={finance.revenueBreakdown} currency={currency} /> : null}
          {finance ? <ExpenseBreakdown rows={finance.expenseBreakdown} currency={currency} /> : null}

          <Panel label="Batch details">
            <PanelHeader title="Batch details" />
            <dl className="divide-y divide-fg/[0.06]">
              <MetaItem label="Unit name" value={batch.batchName || "Selected unit"} />
              <MetaItem label="Housing" value={batch.houseName || "House not named"} />
              <MetaItem label="Status" value={batch.statusLabel} />
            </dl>
          </Panel>

          <InitialInvestment costs={data.initialCosts} currency={currency} />

          <div className="lg:relative lg:min-h-[320px] lg:flex-1">
            <ActivityTimeline logs={logs} eggsPerCrate={eggsPerCrate} className="lg:absolute lg:inset-0 lg:flex lg:flex-col" />
          </div>
        </div>
      </div>
    </div>
  );
}

function Stat({
  title,
  value,
  subtext,
  valueClassName,
}: {
  title: string;
  value: string;
  subtext?: string;
  valueClassName?: string;
}) {
  return (
    <div className="min-w-0 bg-card p-4 md:p-5">
      <p className={cn("text-[13px]", tone.text2)}>{title}</p>
      <p className={cn("mt-2 text-2xl font-medium leading-none tabular-nums md:text-[28px]", valueClassName ?? tone.text)}>{value}</p>
      {subtext ? <p className={cn("mt-2 text-xs", tone.muted)}>{subtext}</p> : null}
    </div>
  );
}

function MetaItem({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-4 px-5 py-3">
      <dt className={cn("text-[13px]", tone.text2)}>{label}</dt>
      <dd className={cn("min-w-0 truncate text-right text-sm", tone.text)}>{value}</dd>
    </div>
  );
}

/** "Egg batch", "General 49.24%". */
export function kindLabel(kind: string, percentage: number | null) {
  const label = kind === "EggBatch" ? "Egg batch" : kind;
  return percentage != null ? `${label} ${percentage}%` : label;
}

function BreakdownRow({ title, meta, amount }: { title: string; meta: string; amount: string }) {
  return (
    <div className="flex items-start justify-between gap-3 px-5 py-3">
      <div className="min-w-0">
        <p className={cn("truncate text-sm", tone.text)}>{title}</p>
        <p className={cn("mt-0.5 text-xs", tone.muted)}>{meta}</p>
      </div>
      <span className={cn("shrink-0 text-sm tabular-nums", tone.text)}>{amount}</span>
    </div>
  );
}

function RevenueBreakdown({ rows, currency }: { rows: RevenueLine[]; currency: string }) {
  const total = rows.reduce((sum, item) => sum + item.amount, 0);
  return (
    <Panel label="Revenue breakdown">
      <PanelHeader title="Revenue breakdown" />
      {rows.length === 0 ? (
        <p className={cn("px-5 py-8 text-center text-[13px]", tone.text2)}>No revenue recorded for this batch</p>
      ) : (
        <div className="custom-scrollbar max-h-80 divide-y divide-fg/[0.06] overflow-y-auto">
          {rows.map((item) => (
            <BreakdownRow
              key={item.id}
              title={item.description}
              amount={formatCurrency(item.amount, currency)}
              meta={[
                formatShortDate(item.date),
                item.quantity != null ? `${formatCount(item.quantity)} units` : null,
                kindLabel(item.kind, item.percentage),
              ]
                .filter(Boolean)
                .join(" · ")}
            />
          ))}
        </div>
      )}
      <div className={cn("flex items-baseline justify-between gap-3 border-t px-5 py-4", tone.hairline)}>
        <span className={cn("text-xs", tone.muted)}>
          <span className="font-mono tabular-nums">{rows.length}</span> entr{rows.length === 1 ? "y" : "ies"}
        </span>
        <span className={cn("text-sm font-medium tabular-nums", tone.text)}>{formatCurrency(total, currency)}</span>
      </div>
    </Panel>
  );
}

function ExpenseBreakdown({ rows, currency }: { rows: ExpenseLine[]; currency: string }) {
  return (
    <Panel label="Expense breakdown">
      <PanelHeader title="Expense breakdown" />
      {rows.length === 0 ? (
        <p className={cn("px-5 py-8 text-center text-[13px]", tone.text2)}>No expenses recorded for this batch</p>
      ) : (
        <div className="custom-scrollbar max-h-80 divide-y divide-fg/[0.06] overflow-y-auto">
          {rows.map((item) => (
            <BreakdownRow
              key={item.id}
              title={item.description}
              amount={formatCurrency(item.amount, currency)}
              meta={[
                item.category ? item.category.charAt(0) + item.category.slice(1).toLowerCase() : null,
                formatShortDate(item.date),
                kindLabel(item.kind, item.percentage),
              ]
                .filter(Boolean)
                .join(" · ")}
            />
          ))}
        </div>
      )}
    </Panel>
  );
}

function InitialInvestment({ costs, currency }: { costs: InitialCosts; currency: string }) {
  const total = costs.actual + costs.carriage + costs.other.reduce((s, e) => s + e.amount, 0);
  if (total <= 0) return null;
  const rows = [
    { label: "Purchase cost", amount: costs.actual },
    ...(costs.carriage > 0 ? [{ label: "Transport and carriage", amount: costs.carriage }] : []),
    ...costs.other,
  ];
  return (
    <Panel label="Initial investment">
      <PanelHeader title="Initial investment" />
      <dl className="space-y-3 px-5 py-4">
        {rows.map((row, i) => (
          <div key={i} className="flex items-baseline justify-between gap-4">
            <dt className={cn("text-[13px]", tone.text2)}>{row.label}</dt>
            <dd className={cn("text-sm tabular-nums", tone.text)}>{formatCurrency(row.amount, currency)}</dd>
          </div>
        ))}
      </dl>
      <div className={cn("flex items-baseline justify-between gap-3 border-t px-5 py-4", tone.hairline)}>
        <span className={cn("text-[13px]", tone.text2)}>Total</span>
        <span className={cn("text-base font-medium tabular-nums", tone.text)}>{formatCurrency(total, currency)}</span>
      </div>
    </Panel>
  );
}

const TIMELINE_LABELS = { FEED: "Feed", MORTALITY: "Mortality", EGGS: "Eggs", WEIGHT: "Weight" } as const;
type TimelineItem = { key: string; kind: keyof typeof TIMELINE_LABELS; logDate: string; text: string; user: PersonView | null; sick?: boolean };

/** "Collected 3 crates and 4 eggs" / "Collected 1 crate". */
export function eggLine(eggs: number, eggsPerCrate = 30) {
  const epc = eggsPerCrate > 0 ? eggsPerCrate : 30;
  const crates = Math.floor(eggs / epc);
  const rem = eggs % epc;
  const crateLabel = crates === 1 ? "crate" : "crates";
  return rem > 0 ? `Collected ${crates} ${crateLabel} and ${rem} eggs` : `Collected ${crates} ${crateLabel}`;
}

/** The 15 latest feed, mortality, egg and weight logs, newest first. */
export function recentActivity(logs: FlockLogs, eggsPerCrate = 30): TimelineItem[] {
  const items: TimelineItem[] = [
    ...logs.feedingLogs.map((l) => ({
      key: `f-${l.id}`,
      kind: "FEED" as const,
      logDate: l.logDate,
      text: `Logged ${formatCount(Number(l.amountConsumed))} bags of feed`,
      user: l.user,
    })),
    ...logs.mortalityRecords.map((m) => ({
      key: `m-${m.id}`,
      kind: "MORTALITY" as const,
      logDate: m.logDate,
      text: `Recorded ${formatCount(m.count)} ${m.type === "SICK" ? "sick" : "deaths"}`,
      user: m.user,
    })),
    ...logs.eggProduction.map((e) => ({
      key: `e-${e.id}`,
      kind: "EGGS" as const,
      logDate: e.logDate,
      text: eggLine(Number(e.eggsCollected || 0), eggsPerCrate),
      user: e.user,
    })),
    ...logs.weightRecords.map((w) => ({
      key: `w-${w.id}`,
      kind: "WEIGHT" as const,
      logDate: w.logDate,
      text: `Average weight ${Number(w.averageWeight)} kg`,
      user: w.user,
    })),
  ];
  // Array.prototype.sort is stable, so same-time logs keep feed, mortality, eggs, weight order.
  return items.sort((a, b) => new Date(b.logDate).getTime() - new Date(a.logDate).getTime()).slice(0, 15);
}

function ActivityTimeline({ logs, eggsPerCrate, className }: { logs: FlockLogs; eggsPerCrate: number; className?: string }) {
  const items = recentActivity(logs, eggsPerCrate);
  return (
    <Panel label="Recent activity" className={className}>
      <PanelHeader title="Recent activity" className="shrink-0" />
      {items.length === 0 ? (
        <p className={cn("px-5 py-10 text-center text-[13px]", tone.text2)}>No activity logged yet</p>
      ) : (
        <ol className="px-5 py-2 lg:min-h-0 lg:flex-1 lg:overflow-y-auto">
          {items.map((item, idx) => (
            <li key={item.key} className="relative flex gap-4 py-3">
              <div className="relative flex w-2 shrink-0 justify-center">
                {idx < items.length - 1 ? <span className="absolute bottom-[-12px] top-5 w-px bg-fg/[0.08]" /> : null}
                <span
                  className={cn(
                    "mt-1.5 h-2 w-2 rounded-full",
                    item.kind === "MORTALITY" ? "bg-neg-solid" : item.kind === "EGGS" ? "bg-accent" : "bg-fg-3",
                  )}
                />
              </div>
              <div className="flex min-w-0 flex-1 items-start justify-between gap-3">
                <div className="min-w-0">
                  <p className={cn("text-sm", tone.text)}>{item.text}</p>
                  <p className={cn("mt-0.5 text-xs", tone.muted)}>
                    {TIMELINE_LABELS[item.kind]} ·{" "}
                    <span className="font-mono tabular-nums">
                      {new Date(item.logDate).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" })}
                    </span>
                  </p>
                </div>
                <WorkerStamp user={item.user} />
              </div>
            </li>
          ))}
        </ol>
      )}
    </Panel>
  );
}

// ---------------------------------------------------------------- logs history

type HistoryType = "ALL" | "FEED" | "MORTALITY" | "EGGS" | "WEIGHT" | "HEALTH" | "SALES" | "EXPENSE";

export type BatchLogEntry = {
  id: string;
  type: Exclude<HistoryType, "ALL">;
  date: string;
  title: string;
  detail: string;
  amount?: number;
  user?: PersonView | null;
};

const TYPE_FILTERS: { key: HistoryType; label: string }[] = [
  { key: "ALL", label: "All" },
  { key: "FEED", label: "Feed" },
  { key: "MORTALITY", label: "Mortality" },
  { key: "EGGS", label: "Eggs" },
  { key: "WEIGHT", label: "Weight" },
  { key: "HEALTH", label: "Health" },
  { key: "SALES", label: "Sales" },
  { key: "EXPENSE", label: "Expenses" },
];

const TYPE_META: Record<Exclude<HistoryType, "ALL">, { label: string; icon: ElementType }> = {
  FEED: { label: "Feed", icon: Wheat },
  MORTALITY: { label: "Mortality", icon: Skull },
  EGGS: { label: "Eggs", icon: Egg },
  WEIGHT: { label: "Weight", icon: Scale },
  HEALTH: { label: "Health", icon: Pill },
  SALES: { label: "Sale", icon: ShoppingCart },
  EXPENSE: { label: "Expense", icon: Banknote },
};

/** `compareNewestFirst`: later dates first, then the larger id. */
function compareNewestFirst(a: { date: string; id: string }, b: { date: string; id: string }) {
  const dateDiff = new Date(b.date).getTime() - new Date(a.date).getTime();
  if (dateDiff !== 0) return dateDiff;
  return b.id.localeCompare(a.id);
}

/** `buildBatchLogEntries`. `expenses` is null for those who may not see finance. */
export function buildBatchLogEntries(logs: FlockLogs, expenses: ExpenseLine[] | null, currency: string): BatchLogEntry[] {
  const entries: BatchLogEntry[] = [];
  for (const log of logs.feedingLogs) {
    entries.push({
      id: `feed-${log.id}`,
      type: "FEED",
      date: log.logDate,
      title: log.itemName || "Feed consumption",
      detail: `${Number(log.amountConsumed).toLocaleString()} ${log.unit || "bags"} consumed`,
      user: log.user,
    });
  }
  for (const record of logs.mortalityRecords) {
    entries.push({
      id: `mortality-${record.id}`,
      type: "MORTALITY",
      date: record.logDate,
      title: record.type === "SICK" ? "Sick birds recorded" : "Mortality recorded",
      detail: `${record.count} bird${record.count === 1 ? "" : "s"} · ${record.type === "SICK" ? "Sick" : "Dead"}`,
      user: record.user,
    });
  }
  for (const record of logs.eggProduction) {
    entries.push({
      id: `eggs-${record.id}`,
      type: "EGGS",
      date: record.logDate,
      title: "Egg collection",
      detail: `${record.eggsCollected.toLocaleString()} eggs collected`,
      user: record.user,
    });
  }
  for (const record of logs.weightRecords) {
    entries.push({
      id: `weight-${record.id}`,
      type: "WEIGHT",
      date: record.logDate,
      title: "Weight check",
      detail: `Average weight ${Number(record.averageWeight).toFixed(2)} kg`,
      user: record.user,
    });
  }
  const schedule = (prefix: string, label: string) => (s: FlockLogs["vaccinations"][number]) =>
    entries.push({
      id: `${prefix}-${s.id}`,
      type: "HEALTH",
      date: s.scheduledDate,
      title: `${label} · ${s.name}`,
      detail: [s.status, s.quantity != null ? `${Number(s.quantity)} ${s.unit || "doses"}` : null, s.notes].filter(Boolean).join(" · "),
    });
  logs.vaccinations.forEach(schedule("vaccine", "Vaccination"));
  logs.medications.forEach(schedule("med", "Medication"));
  if (expenses) {
    for (const sale of logs.salesRecords) {
      entries.push({
        id: `sale-${sale.id}`,
        type: "SALES",
        date: sale.logDate,
        title: sale.description || "Sale",
        detail: `${sale.quantity.toLocaleString()} units @ ${formatCurrency(sale.unitPrice, currency)}`,
        amount: sale.totalPrice,
      });
    }
    for (const expense of expenses) {
      entries.push({
        id: `expense-${expense.id}`,
        type: "EXPENSE",
        date: expense.date,
        title: expense.description || expense.category || "Expense",
        detail: [expense.category, expense.kind, expense.percentage != null ? `${expense.percentage}%` : null].filter(Boolean).join(" · "),
        amount: expense.amount,
      });
    }
  }
  return entries.sort((a, b) => compareNewestFirst(a, b));
}

function FlockLogsHistory({
  batchName,
  logs,
  expenses,
  currency,
}: {
  batchName: string | null;
  logs: FlockLogs;
  expenses: ExpenseLine[] | null;
  currency: string;
}) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState<HistoryType>("ALL");
  const allEntries = useMemo(() => buildBatchLogEntries(logs, expenses, currency), [logs, expenses, currency]);
  const visibleFilters = TYPE_FILTERS.filter((row) => expenses !== null || (row.key !== "SALES" && row.key !== "EXPENSE"));

  const counts = useMemo(() => {
    const map: Partial<Record<HistoryType, number>> = { ALL: allEntries.length };
    for (const entry of allEntries) map[entry.type] = (map[entry.type] ?? 0) + 1;
    return map;
  }, [allEntries]);

  const filtered = filter === "ALL" ? allEntries : allEntries.filter((entry) => entry.type === filter);

  return (
    <>
      <button type="button" onClick={() => setOpen(true)} className={flockButtonClass("secondary", "md")}>
        <History className="h-4 w-4 text-fg-2" strokeWidth={1.5} />
        Logs history
      </button>

      <Dialog
        isOpen={open}
        onOpenChange={setOpen}
        wide
        title="Batch logs history"
        description={`${batchName || "This batch"}: feed, mortality, eggs, weight, health, sales and expenses in one place`}
      >
        <div className="mb-4 flex flex-wrap gap-1">
          {visibleFilters.map((row) => {
            const count = counts[row.key] ?? 0;
            const active = filter === row.key;
            return (
              <button key={row.key} type="button" aria-pressed={active} onClick={() => setFilter(row.key)} className={segmentClass(active)}>
                {row.label}
                <span className={cn("font-mono text-xs tabular-nums", active ? "text-accent-fg/80" : tone.muted)}>{count}</span>
              </button>
            );
          })}
        </div>

        {filtered.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-lg border border-dashed border-fg/[0.08] py-16 text-center">
            <Activity className={cn("mb-3 h-6 w-6", tone.muted)} strokeWidth={1.5} />
            <p className={cn("text-[13px]", tone.text2)}>
              No {filter === "ALL" ? "" : `${TYPE_META[filter].label.toLowerCase()} `}logs recorded yet
            </p>
          </div>
        ) : (
          <ul className="custom-scrollbar max-h-[min(60vh,520px)] divide-y divide-fg/[0.06] overflow-y-auto pr-1">
            {filtered.map((entry) => (
              <HistoryRow key={entry.id} entry={entry} currency={currency} />
            ))}
          </ul>
        )}

        <p className={cn("mt-4 text-xs", tone.muted)}>
          Showing <span className="font-mono tabular-nums">{filtered.length}</span> of{" "}
          <span className="font-mono tabular-nums">{allEntries.length}</span> entries
        </p>
      </Dialog>
    </>
  );
}

function HistoryRow({ entry, currency }: { entry: BatchLogEntry; currency: string }): ReactNode {
  const meta = TYPE_META[entry.type];
  const Icon = meta.icon;
  return (
    <li className="flex items-start justify-between gap-4 py-3">
      <div className="flex min-w-0 flex-1 items-start gap-3">
        <span className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-fg/[0.08] bg-raised">
          <Icon className={cn("h-4 w-4", entry.type === "MORTALITY" ? "text-neg" : tone.muted)} strokeWidth={1.5} />
        </span>
        <div className="min-w-0">
          <p className={cn("text-sm", tone.text)}>{entry.title}</p>
          <p className={cn("mt-0.5 text-[13px]", tone.text2)}>{entry.detail}</p>
          <p className={cn("mt-1 text-xs", tone.muted)}>
            {meta.label} ·{" "}
            <span className="font-mono tabular-nums">
              {new Date(entry.date).toLocaleString(undefined, {
                month: "short",
                day: "numeric",
                year: "numeric",
                hour: "2-digit",
                minute: "2-digit",
              })}
            </span>
          </p>
        </div>
      </div>
      <div className="flex shrink-0 flex-col items-end gap-2">
        {entry.amount != null ? <span className={cn("text-sm tabular-nums", tone.text)}>{formatCurrency(entry.amount, currency)}</span> : null}
        {entry.user ? <WorkerStamp user={entry.user} /> : null}
      </div>
    </li>
  );
}

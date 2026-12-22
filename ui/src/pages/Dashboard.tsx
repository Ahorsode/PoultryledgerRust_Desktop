// Port of poultry-pms src/app/dashboard/DashboardContent.tsx and
// src/components/dashboard/*: what each role sees first. On the web an owner
// on the PREMIUM plan gets the "Farm summary" instead of the overview; this
// computer does not know the plan yet, so owners can switch between the two.

import { useEffect, useState, type ReactNode } from "react";
import {
  Activity,
  ArrowRight,
  ArrowUpRight,
  Banknote,
  Egg,
  HeartPulse,
  Home,
  Package,
  Plus,
  ShoppingBag,
  Skull,
  Syringe,
  Wheat,
} from "lucide-react";
import { Bar, CartesianGrid, ComposedChart, Line, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import type { ActiveUnit } from "../bindings/ActiveUnit";
import type { DashboardView } from "../bindings/DashboardView";
import type { DayCount } from "../bindings/DayCount";
import type { ExecutiveView } from "../bindings/ExecutiveView";
import type { MonthSummary } from "../bindings/MonthSummary";
import type { PriorityKind } from "../bindings/PriorityKind";
import type { Session } from "../bindings/Session";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
import { g, ink } from "../lib/graphite";

export type QuickTarget = "feed" | "eggs" | "mortality" | "quarantine" | "sales" | "inventory" | "houses" | "health";

type Props = {
  session: Session;
  currency: string;
  eggsPerCrate: number;
  /** Changes when anything was saved, to read the figures again. */
  version: unknown;
  onRegister: () => void;
  onOpenFlock: (id: string) => void;
  onOpenInventory: () => void;
  /** Goes to a page with its form open. */
  onQuick: (page: QuickTarget) => void;
};

export default function DashboardPage(props: Props) {
  const [data, setData] = useState<DashboardView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { session, version } = props;

  useEffect(() => {
    let live = true;
    api
      .dashboard()
      .then((view) => {
        if (!live) return;
        setData(view);
        setError(null);
      })
      .catch((err) => live && setError(errorMessage(err)));
    return () => {
      live = false;
    };
  }, [version]);

  if (error) {
    return (
      <div className="px-4 py-8">
        <div className="rounded-xl border border-fg/[0.08] bg-card px-6 py-12 text-center">
          <h2 className="mb-2 text-xl font-semibold text-fg">The dashboard could not load</h2>
          <p className="text-sm text-fg-2">{error}</p>
        </div>
      </div>
    );
  }
  if (!data) return <div className="px-4 py-8 text-fg-3">Loading…</div>;

  const { role } = session;
  return (
    <div className="px-4 py-8">
      {role === "ACCOUNTANT" || role === "FINANCE_OFFICER" ? (
        <AccountantDashboard data={data} currency={props.currency} />
      ) : role === "WORKER" || role === "CASHIER" ? (
        <WorkerDashboard data={data} session={session} onQuick={props.onQuick} />
      ) : data.executive ? (
        <OwnerDashboard {...props} data={data} executive={data.executive} />
      ) : (
        <Overview {...props} data={data} />
      )}
    </div>
  );
}

function OwnerDashboard(props: Props & { data: DashboardView; executive: ExecutiveView }) {
  const { data, executive, currency } = props;
  const [view, setView] = useState<"overview" | "summary">(data.isPremium ? "summary" : "overview");
  return (
    <div className="space-y-6">
      <div role="tablist" aria-label="Dashboard" className={`${g.segmented} w-fit`}>
        {(
          [
            ["overview", "Overview"],
            ["summary", "Farm summary"],
          ] as const
        ).map(([value, label]) => (
          <button
            key={value}
            type="button"
            role="tab"
            aria-selected={view === value}
            onClick={() => setView(value)}
            className={cn(g.segment, view === value ? g.segmentOn : g.segmentOff)}
          >
            {label}
          </button>
        ))}
      </div>
      {view === "summary" ? <ExecutiveDashboard data={executive} currency={currency} /> : <Overview {...props} />}
    </div>
  );
}

// ---------------------------------------------------------------- overview

function crates(eggs: number, perCrate: number) {
  return { whole: Math.floor(eggs / perCrate), loose: eggs % perCrate };
}

function Stat({ label, value, note, negative, hue }: { label: string; value: ReactNode; note: ReactNode; negative?: boolean; hue: string }) {
  return (
    <div className="min-w-0 rounded-xl border border-fg/[0.08] bg-card p-5">
      <p className="flex items-center gap-2 text-sm text-fg-2">
        <span className="h-1.5 w-1.5 shrink-0 rounded-full" style={{ backgroundColor: hue }} />
        {label}
      </p>
      <p className={cn("mt-2 truncate text-3xl font-medium leading-tight tabular-nums", negative ? "text-neg" : "text-fg")}>{value}</p>
      <p className={`mt-2 truncate ${g.ledger} tabular-nums`}>{note}</p>
    </div>
  );
}

/** Seven days of egg collection. Today's bar carries the yolk colour. */
function EggWeek({ data, perCrate }: { data: DayCount[]; perCrate: number }) {
  const max = Math.max(...data.map((d) => d.count), 1);
  const total = data.reduce((sum, d) => sum + d.count, 0);
  const week = crates(total, perCrate);
  return (
    <section aria-label="Egg collection" className="rounded-xl border border-fg/[0.08] bg-card lg:col-span-2">
      <div className="flex items-baseline justify-between gap-3 border-b border-fg/[0.08] px-5 py-4">
        <div>
          <h2 className={g.sectionTitle}>Egg collection</h2>
          <p className={`mt-1 text-sm ${g.secondary}`}>Last 7 days</p>
        </div>
        <p className="text-right text-sm tabular-nums text-fg-2">
          <span className="font-medium text-fg">{week.whole} crates</span>
          {week.loose > 0 ? ` / ${week.loose} eggs` : ""}
        </p>
      </div>
      <div className="px-5 pb-5 pt-6">
        {total > 0 ? (
          <ol className="flex h-48 items-end gap-4" aria-label="Eggs collected per day">
            {data.map((day, i) => {
              const isToday = i === data.length - 1;
              const height = Math.max((day.count / max) * 100, day.count > 0 ? 4 : 1);
              return (
                <li key={day.date} className="flex h-full min-w-0 flex-1 flex-col items-center justify-end gap-2">
                  <span className="font-mono text-xs tabular-nums text-fg-3">{day.count.toLocaleString()}</span>
                  {/* The bar's own box, so tall bars keep their proportions. */}
                  <span className="flex min-h-0 w-full flex-1 items-end justify-center">
                    <span
                      className="w-full max-w-12 rounded-t-[4px]"
                      style={{ height: `${height}%`, backgroundColor: isToday ? ink.yolk : ink.bar }}
                    />
                  </span>
                  <span className={cn("font-mono text-xs", isToday ? "text-fg" : "text-fg-3")}>
                    {isToday ? "Today" : new Date(day.date).toLocaleDateString("en-US", { weekday: "short", timeZone: "UTC" })}
                  </span>
                </li>
              );
            })}
          </ol>
        ) : (
          <p className={`flex h-48 items-center justify-center rounded-xl border border-dashed ${g.hairline} text-sm ${g.secondary}`}>
            No eggs logged in the last 7 days
          </p>
        )}
      </div>
    </section>
  );
}

const ALERT_ICONS: Record<string, typeof Wheat> = { VACCINE: Syringe, MEDICATION: Activity, EGGS: Package };

function AlertRow({ Icon, dot, title, detail }: { Icon: typeof Wheat; dot: string; title: string; detail: ReactNode }) {
  return (
    <li className="flex items-start gap-3 rounded-lg px-3 py-2">
      <Icon className="mt-0.5 h-4 w-4 shrink-0 text-fg-3" strokeWidth={1.5} />
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2 text-sm text-fg">
          <span className="h-1.5 w-1.5 shrink-0 rounded-full" style={{ backgroundColor: dot }} />
          <span className="truncate">{title}</span>
        </p>
        {detail}
      </div>
    </li>
  );
}

function AlertRows({ data }: { data: DashboardView }) {
  return (
    <>
      {data.alerts.map((alert, i) => (
        <AlertRow
          key={`alert-${i}`}
          Icon={ALERT_ICONS[alert.type] ?? Wheat}
          dot={alert.severity === "error" ? ink.negative : ink.warning}
          title={alert.title}
          detail={<p className="mt-0.5 text-xs text-fg-2">{alert.message}</p>}
        />
      ))}
      {data.lowFeedItems.map((item, i) => (
        <AlertRow
          key={`feed-${i}`}
          Icon={Wheat}
          dot={ink.negative}
          title={`Low stock: ${item.name}`}
          detail={<p className="mt-0.5 font-mono text-xs tabular-nums text-fg-2">{item.stockLevel} bags left</p>}
        />
      ))}
    </>
  );
}

function Overview({
  data,
  session,
  currency,
  eggsPerCrate,
  onRegister,
  onOpenFlock,
  onOpenInventory,
}: Props & { data: DashboardView }) {
  const perCrate = eggsPerCrate > 0 ? eggsPerCrate : 30;
  const units = data.activeUnits;
  const today = crates(data.todayEggs, perCrate);
  const stock = crates(data.eggStock, perCrate);
  const progress = units.length > 0 ? units.reduce((sum, u) => sum + u.progress, 0) / units.length : 0;
  const alertCount = data.alerts.length + data.lowFeedItems.length;
  const register = (
    <button type="button" onClick={onRegister} className={g.buttonPrimary}>
      <Plus className="h-4 w-4" strokeWidth={1.5} />
      Register unit
    </button>
  );

  return (
    <div className="mx-auto max-w-[1600px] space-y-6 pb-12">
      <header className="flex items-end justify-between gap-4 px-1">
        <div>
          <h1 className={g.title}>Farm overview</h1>
          <p className={`mt-2 text-sm ${g.secondary}`}>
            {units.length} active {units.length === 1 ? "unit" : "units"}
          </p>
        </div>
        {units.length > 0 ? register : null}
      </header>

      {units.length === 0 ? (
        <section className={`${g.card} flex flex-col items-center px-6 py-16 text-center`}>
          <h2 className="text-xl font-semibold text-fg">No units yet</h2>
          <p className={`mb-6 mt-2 max-w-md text-sm ${g.secondary}`}>
            Register your first unit of poultry, cattle or pigs to start tracking eggs, feed, health and sales here.
          </p>
          {register}
        </section>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
            {session.canViewFlocks ? (
              <Stat label="Live animals" hue={ink.accent} value={data.totalBirds.toLocaleString()} note={`${units.length} active units`} />
            ) : null}
            {session.canViewEggs ? (
              <Stat
                label="Collected today"
                hue={ink.yolk}
                value={`${today.whole} crates`}
                note={`${today.loose > 0 ? `+ ${today.loose} loose · ` : ""}${data.todayEggs.toLocaleString()} eggs`}
              />
            ) : null}
            {session.canViewMortality ? (
              <Stat
                label="Mortality rate"
                hue={ink.negative}
                value={`${data.mortalityRate.toFixed(2)}%`}
                note={`${data.todayDead} today · ${data.overallDead} overall`}
                negative={data.todayDead > 0}
              />
            ) : null}
            <Stat label="Feed used this week" hue={ink.straw} value={`${data.feedWeek.toLocaleString()} bags`} note="Last 7 days" />
          </div>

          <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
            {session.canViewEggs ? <EggWeek data={data.eggWeek} perCrate={perCrate} /> : null}
            <section aria-label="Alerts and reminders" className="flex max-h-[360px] flex-col rounded-xl border border-fg/[0.08] bg-card">
              <div className="flex items-baseline justify-between gap-3 border-b border-fg/[0.08] px-5 py-4">
                <h2 className={g.sectionTitle}>Alerts and reminders</h2>
                <span className={`${g.ledger} tabular-nums`}>{alertCount}</span>
              </div>
              <ul tabIndex={0} className="custom-scrollbar flex-1 space-y-1 overflow-y-auto p-2">
                <AlertRows data={data} />
                {alertCount === 0 ? <li className={`px-3 py-10 text-center text-sm ${g.secondary}`}>Nothing needs attention</li> : null}
              </ul>
            </section>
          </div>

          <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
            {data.summary ? <FinancialOverview data={data.summary} currency={currency} /> : null}
            {session.canViewInventory || session.canViewEggs ? (
              <section aria-label="Egg stock" className={`${g.card} p-5`}>
                <div className="flex items-baseline justify-between gap-3">
                  <h2 className={`text-sm ${g.secondary}`}>Egg stock</h2>
                  <button
                    type="button"
                    onClick={onOpenInventory}
                    className={`inline-flex items-center gap-1 rounded text-xs text-fg-2 transition-colors duration-150 hover:text-fg ${g.focus}`}
                  >
                    Inventory <ArrowRight className="h-3 w-3" strokeWidth={1.5} aria-hidden="true" />
                  </button>
                </div>
                <p className="mt-2 text-3xl font-medium leading-none tabular-nums text-fg">{stock.whole} crates</p>
                <p className={`mt-2 ${g.ledger} tabular-nums`}>
                  {stock.loose > 0 ? `+ ${stock.loose} loose · ` : ""}
                  {data.eggStock.toLocaleString()} eggs in stock
                </p>
              </section>
            ) : null}
            {session.canViewFlocks ? (
              <section aria-label="Growth progress" className={`${g.card} p-5`}>
                <h2 className={`text-sm ${g.secondary}`}>Growth progress</h2>
                <p className="mt-2 text-3xl font-medium leading-none tabular-nums text-fg">{progress.toFixed(1)}%</p>
                <div className="mt-4 h-1.5 w-full overflow-hidden rounded-full bg-fg/[0.06]">
                  <div className="h-full rounded-full" style={{ width: `${Math.min(100, progress)}%`, backgroundColor: ink.accent }} />
                </div>
                <p className={`mt-2 ${g.ledger}`}>Average age of active units against their target age</p>
              </section>
            ) : null}
          </div>

          <section aria-label="Active units" className="space-y-3">
            <h2 className={`${g.sectionTitle} px-1`}>Active units</h2>
            <ul className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
              {units.map((unit, i) => (
                <UnitCard key={unit.id} unit={unit} index={i} onOpen={() => onOpenFlock(unit.id)} />
              ))}
            </ul>
          </section>
        </>
      )}
    </div>
  );
}

function UnitCard({ unit, index, onOpen }: { unit: ActiveUnit; index: number; onOpen: () => void }) {
  return (
    <li className={`${g.card} flex flex-col p-5`}>
      <div className="min-w-0">
        <p className="truncate text-base font-medium text-fg">{unit.batchName || `Unit ${index + 1}`}</p>
        <p className={`truncate ${g.ledger}`}>
          {unit.typeLabel} · {unit.breedLabel} · House assigned
        </p>
      </div>
      <dl className="mt-4 grid grid-cols-2 gap-4 border-t border-fg/[0.08] pt-4">
        <div>
          <dt className="text-xs text-fg-2">Quantity ({unit.unit})</dt>
          <dd className="mt-1 text-base font-medium tabular-nums text-fg">{unit.quantity.toLocaleString()}</dd>
        </div>
        <div>
          <dt className="text-xs text-fg-2">Started</dt>
          <dd className="mt-1 font-mono text-sm tabular-nums text-fg">{new Date(unit.started).toLocaleDateString("en-GB")}</dd>
        </div>
      </dl>
      <div className="mt-4">
        <div className="flex justify-between text-xs">
          <span className="text-fg-2">Age {unit.ageLabel}</span>
          <span className="tabular-nums text-fg">{Math.round(unit.progress)}%</span>
        </div>
        <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-fg/[0.06]">
          <div className="h-full rounded-full" style={{ width: `${unit.progress}%`, backgroundColor: ink.bar }} />
        </div>
      </div>
      <button type="button" onClick={onOpen} className={`${g.buttonSecondary} mt-5 w-full`}>
        Open unit
        <ArrowUpRight className="h-4 w-4 text-fg-2" strokeWidth={1.5} />
      </button>
    </li>
  );
}

/** Profit or loss, with revenue, expenses and eggs beside it. */
function FinancialOverview({ data, currency }: { data: MonthSummary; currency: string }) {
  const profit = data.revenue - data.expenses;
  const isProfitable = profit >= 0;
  const title = isProfitable ? "Net profit this month" : "Net loss this month";
  return (
    <section aria-label={title} className="rounded-xl border border-fg/[0.08] bg-card p-5">
      <h2 className="text-sm text-fg-2">{title}</h2>
      <p className={cn("mt-2 truncate text-3xl font-medium leading-none tabular-nums", isProfitable ? "text-fg" : "text-neg")}>
        {formatCurrency(profit, currency)}
      </p>
      <dl className="mt-5 grid grid-cols-3 gap-4 border-t border-fg/[0.08] pt-4">
        {[
          ["Revenue", formatCurrency(data.revenue, currency)],
          ["Expenses", formatCurrency(data.expenses, currency)],
          ["Eggs", data.eggs.toLocaleString()],
        ].map(([label, value]) => (
          <div key={label} className="min-w-0">
            <dt className="text-xs text-fg-2">{label}</dt>
            <dd className="mt-1 truncate text-sm font-medium tabular-nums text-fg">{value}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

// ---------------------------------------------------------------- owner summary

const MONO = "ui-monospace, SFMono-Regular, Menlo, monospace";
const tick = { fill: "var(--fg-3)", fontSize: 12, fontFamily: MONO };
const chartDate = (date: string) =>
  new Date(date).toLocaleDateString("en-US", { month: "short", day: "numeric", timeZone: "UTC" });

const PRIORITY_DOT: Record<PriorityKind, string> = { finance: "bg-neg-solid", stock: "bg-yolk", performance: "bg-fg-3" };

/** The amount in a finance priority, in the farm's currency. */
export function priorityDetail(priority: { detail: string; type: PriorityKind }, currency: string) {
  if (priority.type !== "finance") return priority.detail;
  return priority.detail.replace(/([\d,]+\.\d{2})(?= outstanding$)/, (amount) => formatCurrency(Number(amount.replace(/,/g, "")), currency));
}

function ExecutiveDashboard({ data, currency }: { data: ExecutiveView; currency: string }) {
  const money = (v: number) => formatCurrency(v, currency);
  const priorities =
    data.priorities.length > 0
      ? data.priorities
      : [{ title: "Nothing urgent", detail: "No supplier, stock or performance issues right now", type: "performance" as const }];
  const hasRevenue = data.revenue.some((point) => point.revenue > 0);

  return (
    <div className="space-y-6 pb-12">
      <header className="px-1">
        <h1 className="text-3xl font-semibold leading-tight text-fg">Farm summary</h1>
        <p className="mt-2 text-sm text-fg-2">Profit, feed conversion, debts and head count across the farm</p>
      </header>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-4">
        <Metric title="Net profit, last 7 days" value={money(data.totalProfit)} trend={data.profitTrend} description="Revenue minus operating expenses" />
        <Metric
          title="Feed conversion (FCR)"
          value={data.globalFcr > 0 ? data.globalFcr.toFixed(2) : "–"}
          description="Average across active batches"
        />
        <Metric
          title="Outstanding debt"
          value={money(data.totalDebt)}
          description={`Suppliers ${money(data.supplierDebt)} · customers ${money(data.customerDebt)}`}
        />
        <Metric title="Live animals" value={data.activeLivestock.toLocaleString()} description="Across all houses" />
      </div>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
        <section aria-label="Priorities" className="rounded-xl border border-fg/[0.08] bg-card">
          <h2 className="border-b border-fg/[0.08] px-5 py-4 text-lg font-semibold text-fg">Priorities</h2>
          <div className="space-y-1 p-2">
            {priorities.map((priority) => (
              <div key={priority.title} className="flex items-start gap-3 rounded-lg px-3 py-2">
                <div className={`mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full ${PRIORITY_DOT[priority.type]}`} />
                <div>
                  <p className="text-sm text-fg">{priority.title}</p>
                  <p className="mt-0.5 text-xs text-fg-2">{priorityDetail(priority, currency)}</p>
                </div>
              </div>
            ))}
          </div>
        </section>

        <section aria-label="Daily revenue" className="rounded-xl border border-fg/[0.08] bg-card lg:col-span-2">
          <div className="border-b border-fg/[0.08] px-5 py-4">
            <h2 className="text-lg font-semibold text-fg">Daily revenue</h2>
            <p className="mt-1 text-sm text-fg-2">Against the recent cycle average</p>
          </div>
          <div className="h-[300px] p-5">
            {hasRevenue ? (
              <ResponsiveContainer width="100%" height="100%">
                <ComposedChart data={data.revenue} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
                  <CartesianGrid stroke="color-mix(in srgb, var(--fg) 6%, transparent)" vertical={false} />
                  <XAxis dataKey="date" tickFormatter={chartDate} tick={tick} axisLine={false} tickLine={false} />
                  <YAxis tick={tick} axisLine={false} tickLine={false} width={96} tickFormatter={(v) => money(Number(v))} />
                  <Tooltip
                    cursor={{ fill: "color-mix(in srgb, var(--fg) 4%, transparent)" }}
                    contentStyle={{
                      background: "var(--raised)",
                      border: "1px solid color-mix(in srgb, var(--fg) 8%, transparent)",
                      borderRadius: 8,
                      color: "var(--fg)",
                      fontSize: 12,
                    }}
                    labelFormatter={(label) => chartDate(String(label))}
                    formatter={(value, name) => [money(Number(value ?? 0)), name === "target" ? "Cycle average" : "Revenue"]}
                  />
                  <Bar dataKey="revenue" fill={ink.accent} radius={[4, 4, 0, 0]} maxBarSize={36} isAnimationActive={false} />
                  <Line
                    type="monotone"
                    dataKey="target"
                    stroke={ink.muted}
                    strokeDasharray="4 4"
                    strokeWidth={1.5}
                    dot={false}
                    isAnimationActive={false}
                  />
                </ComposedChart>
              </ResponsiveContainer>
            ) : (
              <p className="flex h-full items-center justify-center text-sm text-fg-2">No sales or orders in the last 7 days</p>
            )}
          </div>
        </section>
      </div>
    </div>
  );
}

function Metric({ title, value, trend, description }: { title: string; value: string; trend?: number; description: string }) {
  return (
    <div className="min-w-0 rounded-xl border border-fg/[0.08] bg-card p-5">
      <p className="truncate text-sm text-fg-2">{title}</p>
      <p className="mt-2 truncate text-2xl font-medium leading-none tabular-nums text-fg">{value}</p>
      {trend !== undefined ? (
        <p className={cn("mt-2 text-xs tabular-nums", trend > 0 ? "text-pos" : "text-neg")}>
          {trend > 0 ? "+" : "−"}
          {Math.abs(trend).toFixed(1)}% revenue vs the previous period
        </p>
      ) : null}
      <p className="mt-2 truncate font-mono text-xs text-fg-3" title={description}>
        {description}
      </p>
    </div>
  );
}

// ---------------------------------------------------------------- other roles

function AccountantDashboard({ data, currency }: { data: DashboardView; currency: string }) {
  return (
    <div className="space-y-6 pb-12">
      <header className="px-1">
        <h1 className={g.title}>Finances</h1>
        <p className={`mt-2 text-sm ${g.secondary}`}>Revenue, expenses and recent sales this month</p>
      </header>
      <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-2">
        {data.summary ? <FinancialOverview data={data.summary} currency={currency} /> : null}
        <section aria-label="Recent sales and orders" className={g.card}>
          <h2 className={`border-b border-fg/[0.08] px-5 py-4 ${g.sectionTitle}`}>Recent sales and orders</h2>
          {data.recentOrders.length === 0 ? (
            <p className={`px-5 py-12 text-center text-sm ${g.secondary}`}>No sales or orders yet</p>
          ) : (
            <ul className="divide-y divide-fg/[0.06]">
              {data.recentOrders.map((order, i) => (
                <li key={i} className="flex items-center justify-between gap-4 px-5 py-3">
                  <div className="min-w-0">
                    <p className="truncate text-sm text-fg">Order · {order.customerName || "Walk-in customer"}</p>
                    <p className={`${g.ledger} tabular-nums`}>
                      {new Date(order.orderDate).toLocaleDateString("en-GB")} · {order.status.toLowerCase()}
                    </p>
                  </div>
                  <p className="shrink-0 text-sm font-medium tabular-nums text-fg">{formatCurrency(order.totalAmount, currency)}</p>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
}

function WorkerDashboard({ data, session, onQuick }: { data: DashboardView; session: Session; onQuick: (page: QuickTarget) => void }) {
  const actions = (
    [
      ["Log feed", "feed", session.canEditFeeding, Wheat],
      ["Log eggs", "eggs", session.canEditEggs, Egg],
      ["Log deaths", "mortality", session.canEditMortality, Skull],
      ["Isolate birds", "quarantine", session.canEditMortality, Syringe],
      ["Record a sale", "sales", session.canEditSales, Banknote],
      ["Add stock", "inventory", session.canEditInventory, ShoppingBag],
      ["Add house", "houses", session.canEditHouses, Home],
      ["Health", "health", session.canEditHealth, HeartPulse],
    ] as const
  ).filter((action) => action[2]);
  const taskCount = data.alerts.length + data.lowFeedItems.length;

  return (
    <div className="space-y-6 pb-12">
      <header className="px-1">
        <h1 className={g.title}>Today&apos;s work</h1>
        <p className={`mt-2 text-sm ${g.secondary}`}>Log what happened on the farm and see what is due</p>
      </header>

      {actions.length > 0 ? (
        <ul className="grid grid-cols-2 gap-2 sm:grid-cols-4 lg:grid-cols-8">
          {actions.map(([label, page, , Icon]) => (
            <li key={label}>
              <button
                type="button"
                onClick={() => onQuick(page)}
                className={`${g.tile} flex h-24 w-full flex-col items-center justify-center gap-2 px-2 text-center transition-colors duration-150 hover:bg-raised ${g.focus}`}
              >
                <Icon className="h-5 w-5 text-fg-2" strokeWidth={1.5} />
                <span className="text-sm text-fg">{label}</span>
              </button>
            </li>
          ))}
        </ul>
      ) : null}

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <section aria-label="Due tasks and alerts" className={g.card}>
          <div className="flex items-baseline justify-between gap-3 border-b border-fg/[0.08] px-5 py-4">
            <h2 className={g.sectionTitle}>Due tasks and alerts</h2>
            <span className={`${g.ledger} tabular-nums`}>{taskCount}</span>
          </div>
          <ul className="space-y-1 p-2">
            {taskCount === 0 ? <li className={`px-3 py-12 text-center text-sm ${g.secondary}`}>Nothing is due</li> : <AlertRows data={data} />}
          </ul>
        </section>

        <section aria-label="Active units" className={g.card}>
          <div className="flex items-baseline justify-between gap-3 border-b border-fg/[0.08] px-5 py-4">
            <h2 className={g.sectionTitle}>Active units</h2>
            <span className={`${g.ledger} tabular-nums`}>{data.activeUnits.length}</span>
          </div>
          <ul tabIndex={0} className="custom-scrollbar max-h-[500px] space-y-2 overflow-y-auto p-4">
            {data.activeUnits.map((unit, i) => (
              <li key={unit.id} className={`${g.tile} flex items-center justify-between gap-4 px-4 py-3`}>
                <div className="min-w-0">
                  <p className="truncate text-sm font-medium text-fg">{unit.batchName || `Unit ${i + 1}`}</p>
                  <p className={`truncate ${g.ledger}`}>
                    House {unit.houseName} · {unit.breedLabel}
                  </p>
                </div>
                <span className="shrink-0 text-base font-medium tabular-nums text-fg">{unit.quantity.toLocaleString()}</span>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </div>
  );
}

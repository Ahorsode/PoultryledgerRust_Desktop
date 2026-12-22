// Ports of poultry-pms src/app/dashboard/{flocks,eggs,feed,sales}/analytics and
// sales/[id]: flock performance, egg, feed and sales analytics.
//
// The web's sales pages read its old `sales` table, which nothing writes any
// more, so they stay empty there; here they read the farm's orders.

import { useEffect, useState, type ElementType, type ReactNode } from "react";
import { Activity, ArrowLeft, Banknote, Bird, ChevronRight, Skull, TrendingUp } from "lucide-react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  PolarAngleAxis,
  RadialBar,
  RadialBarChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import type { BatchReportView } from "../bindings/BatchReportView";
import type { BatchReportsView } from "../bindings/BatchReportsView";
import type { OrderView } from "../bindings/OrderView";
import { Breadcrumbs } from "../components/Breadcrumbs";
import { Button, SearchSelect } from "../components/ui";
import { api, errorMessage } from "../lib/commands";
import { cn, currencySymbol, formatCurrency, formatDate } from "../lib/format";
import { g } from "../lib/graphite";
import { formatCratesAndEggs } from "./Eggs";

/** Reads a page's data once, and says so when it cannot. */
export function Loaded<T>({ read, children }: { read: () => Promise<T>; children: (data: T) => ReactNode }) {
  const [state, setState] = useState<{ data: T } | { error: string } | null>(null);
  useEffect(() => {
    let live = true;
    read()
      .then((data) => live && setState({ data }))
      .catch((err) => live && setState({ error: errorMessage(err) }));
    return () => {
      live = false;
    };
  }, [read]);
  if (!state) return <p className="text-fg-3">Loading…</p>;
  if ("error" in state) return <div className="rounded-lg border border-neg/40 bg-card p-4 text-sm text-neg">{state.error}</div>;
  return children(state.data);
}

function Page({ children }: { children: ReactNode }) {
  return <div className="mx-auto max-w-7xl space-y-6 px-4 py-8">{children}</div>;
}

function Header({ title, subtitle }: { title: string; subtitle: string }) {
  return (
    <header className="px-1">
      <h1 className="text-3xl font-semibold leading-tight text-fg">{title}</h1>
      <p className="mt-2 text-sm text-fg-2">{subtitle}</p>
    </header>
  );
}

function MetricBox({ title, value }: { title: string; value: string }) {
  return (
    <div className="min-w-0 rounded-xl border border-fg/[0.08] bg-card p-5">
      <p className="text-sm text-fg-2">{title}</p>
      <p className="mt-2 truncate text-2xl font-medium leading-none tabular-nums text-fg">{value}</p>
    </div>
  );
}

function ListPanel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="overflow-hidden rounded-xl border border-fg/[0.08] bg-card">
      <h2 className="border-b border-fg/[0.08] px-5 py-4 text-lg font-semibold text-fg">{title}</h2>
      {children}
    </section>
  );
}

const th = "px-5 py-3 text-xs font-semibold text-fg/70";
const td = "px-5 py-4 text-sm font-medium text-fg";

function EmptyRow({ cols, children }: { cols: number; children: ReactNode }) {
  return (
    <tr>
      <td colSpan={cols} className="px-5 py-12 text-center text-sm text-fg-2">
        {children}
      </td>
    </tr>
  );
}

// ---------------------------------------------------------------- eggs

export function EggAnalyticsPage({ eggsPerCrate, onHome, onBack }: { eggsPerCrate: number; onHome: () => void; onBack: () => void }) {
  return (
    <Page>
      <Breadcrumbs onHome={onHome} items={[{ label: "Eggs", onClick: onBack }, { label: "Egg analytics" }]} />
      <Header title="Egg analytics" subtitle="Totals and the latest collections across your layer flocks" />
      <Loaded read={api.eggStats}>
        {(stats) => (
          <>
            <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
              <MetricBox title="Total collected" value={formatCratesAndEggs(stats.totalEggs, eggsPerCrate)} />
              <MetricBox
                title="Avg. daily yield"
                value={formatCratesAndEggs(stats.collections > 0 ? stats.totalEggs / stats.collections : 0, eggsPerCrate)}
              />
              <MetricBox title="Collection events" value={String(stats.collections)} />
            </div>
            <ListPanel title="Historical yield record">
              <table className="w-full text-left">
                <thead>
                  <tr className="border-b border-fg/[0.08]">
                    <th className={th}>Date</th>
                    <th className={th}>Batch</th>
                    <th className={`${th} text-center`}>Cracked</th>
                    <th className={`${th} text-right`}>Quantity</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-fg/10">
                  {stats.recent.length === 0 ? <EmptyRow cols={4}>No eggs logged yet</EmptyRow> : null}
                  {stats.recent.map((log, i) => (
                    <tr key={log.id} className="transition-colors hover:bg-fg/[0.02]">
                      <td className={td}>{formatDate(log.logDate)}</td>
                      <td className={td}>
                        {log.breedLabel}
                        <span className="mt-1 block text-xs text-fg/60">{log.batchName || `Collection ${i + 1}`}</span>
                      </td>
                      <td className={`${td} text-center text-neg`}>{log.cracked}</td>
                      <td className={`${td} text-right text-base`}>{formatCratesAndEggs(log.quantity, eggsPerCrate)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </ListPanel>
          </>
        )}
      </Loaded>
    </Page>
  );
}

// ---------------------------------------------------------------- feed

export function FeedAnalyticsPage({ onHome, onBack }: { onHome: () => void; onBack: () => void }) {
  return (
    <Page>
      <Breadcrumbs onHome={onHome} items={[{ label: "Feed & inventory", onClick: onBack }, { label: "Feed analytics" }]} />
      <Header title="Feed analytics" subtitle="Stock levels and low-stock alerts for feed" />
      <Loaded read={api.feedStats}>
        {({ items, recent }) => (
          <>
            <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
              <MetricBox title="Inventory items" value={String(items.length)} />
              <MetricBox title="Low stock alerts" value={String(items.filter((i) => i.isLow).length)} />
            </div>
            <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
              <ListPanel title="Stock levels">
                <div className="space-y-5 p-5">
                  {items.length === 0 ? <p className="py-8 text-center text-sm text-fg-2">No feed in stock yet</p> : null}
                  {items.map((item) => (
                    <div key={item.id} className="space-y-2">
                      <div className="flex items-center justify-between gap-3">
                        <p className="min-w-0 truncate text-sm font-medium text-fg">{item.itemName}</p>
                        <span className={cn("shrink-0 text-xs font-medium", item.isLow ? "text-neg" : "text-accent")}>
                          {item.stockLevel} {item.unit || "bags"} left
                        </span>
                      </div>
                      <div className="h-1.5 overflow-hidden rounded-full bg-fg/[0.06]">
                        <div className={cn("h-full rounded-full", item.isLow ? "bg-neg-solid" : "bg-bar")} style={{ width: `${item.percent}%` }} />
                      </div>
                    </div>
                  ))}
                </div>
              </ListPanel>
              <ListPanel title="Consumption insights (recent)">
                <div tabIndex={0} className="custom-scrollbar max-h-[400px] divide-y divide-fg/10 overflow-y-auto">
                  {recent.length === 0 ? <p className="px-5 py-12 text-center text-sm text-fg-2">No feeding from stock yet</p> : null}
                  {recent.map((log) => (
                    <div key={log.id} className="flex items-center justify-between px-5 py-3 hover:bg-fg/[0.02]">
                      <div>
                        <p className="text-xs font-medium text-fg">{log.breedLabel}</p>
                        <p className="text-xs font-medium text-fg/60">{log.itemName}</p>
                      </div>
                      <div className="text-right">
                        <p className="text-sm font-medium text-fg">{log.amountConsumed} bags</p>
                        <p className="text-xs text-fg/60">Logged consumption</p>
                      </div>
                    </div>
                  ))}
                </div>
              </ListPanel>
            </div>
          </>
        )}
      </Loaded>
    </Page>
  );
}

// ---------------------------------------------------------------- sales

/** Rows drawn at first and per "Show more"; the totals use every order. */
const ORDERS_AT_ONCE = 50;

export function SalesAnalyticsPage({ currency, onHome, onBack }: { currency: string; onHome: () => void; onBack: () => void }) {
  const [open, setOpen] = useState<OrderView | null>(null);
  const [shown, setShown] = useState(ORDERS_AT_ONCE);
  if (open) return <SaleDetail sale={open} currency={currency} onHome={onHome} onSales={onBack} onBack={() => setOpen(null)} />;
  return (
    <Page>
      <Breadcrumbs onHome={onHome} items={[{ label: "Sales", onClick: onBack }, { label: "Sales analytics" }]} />
      <Header title="Sales analytics" subtitle="Revenue, order value and the latest sales" />
      <Loaded read={api.salesHistory}>
        {(sales) => {
          const revenue = sales.reduce((sum, s) => sum + Number(s.totalAmount), 0);
          return (
            <>
              <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
                <MetricBox title="Total revenue" value={formatCurrency(revenue, currency)} />
                <MetricBox title="Avg. order value" value={formatCurrency(sales.length > 0 ? revenue / sales.length : 0, currency)} />
                <MetricBox title="Total transactions" value={String(sales.length)} />
              </div>
              <ListPanel title="Recent financial flows">
                <table className="w-full text-left">
                  <thead>
                    <tr className="border-b border-fg/[0.08]">
                      <th className={th}>Date</th>
                      <th className={th}>Customer</th>
                      <th className={`${th} text-center`}>Items</th>
                      <th className={`${th} text-right`}>Amount</th>
                      <th className={`${th} text-right`}>View</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-fg/10">
                    {sales.length === 0 ? <EmptyRow cols={5}>No sales recorded yet</EmptyRow> : null}
                    {sales.slice(0, shown).map((sale, i) => (
                      <tr key={sale.id} className="transition-colors hover:bg-fg/[0.02]">
                        <td className={td}>{formatDate(sale.orderDate)}</td>
                        <td className={td}>
                          {sale.customer?.name || "Walk-in Customer"}
                          <span className="block text-xs text-fg/60">Order {i + 1}</span>
                        </td>
                        <td className={`${td} text-center text-fg/70`}>{sale.items.length}</td>
                        <td className={`${td} text-right text-base`}>{formatCurrency(sale.totalAmount, currency)}</td>
                        <td className={`${td} text-right`}>
                          <button
                            type="button"
                            aria-label={`View order ${i + 1}`}
                            onClick={() => setOpen(sale)}
                            className="inline-flex rounded-md border border-fg/10 bg-fg/10 p-2 text-fg/70 transition-colors hover:text-fg"
                          >
                            <ChevronRight className="h-4 w-4" />
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {sales.length > shown ? (
                  <div className="flex items-center justify-between gap-2 border-t border-fg/[0.08] px-5 py-4">
                    <span className="font-mono text-xs tabular-nums text-fg-3">
                      Showing {shown} of {sales.length}
                    </span>
                    <Button variant="outline" onClick={() => setShown(shown + ORDERS_AT_ONCE)}>
                      Show {Math.min(ORDERS_AT_ONCE, sales.length - shown)} more
                    </Button>
                  </div>
                ) : null}
              </ListPanel>
            </>
          );
        }}
      </Loaded>
    </Page>
  );
}

function statusLabel(status: string) {
  const text = (status || "completed").replace(/_/g, " ").toLowerCase();
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function SaleDetail({
  sale,
  currency,
  onHome,
  onSales,
  onBack,
}: {
  sale: OrderView;
  currency: string;
  onHome: () => void;
  onSales: () => void;
  onBack: () => void;
}) {
  const name = sale.customer?.name;
  const cell = "px-5 py-3 text-sm";
  return (
    <Page>
      <Breadcrumbs
        onHome={onHome}
        items={[{ label: "Sales & finance", onClick: onSales }, { label: name ? `${name} order` : "Order details" }]}
      />
      <Header title="Sale details" subtitle={`${name || "Walk-in customer"} · payments`} />
      <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
        <MetricBox title="Total" value={formatCurrency(sale.totalAmount, currency)} />
        <MetricBox title="Items" value={`${sale.items.length} ${sale.items.length === 1 ? "item" : "items"}`} />
        <MetricBox title="Sale date" value={formatDate(sale.orderDate)} />
      </div>
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
        <section aria-label="Items" className={`${g.card} overflow-hidden lg:col-span-2`}>
          <h2 className={`border-b ${g.hairline} px-5 py-4 ${g.sectionTitle}`}>Items</h2>
          <table className="w-full text-left">
            <thead className={`border-b ${g.hairline}`}>
              <tr>
                <th className="px-5 py-3 text-xs font-normal text-fg-3">Description</th>
                <th className="px-5 py-3 text-right text-xs font-normal text-fg-3">Quantity</th>
                <th className="px-5 py-3 text-right text-xs font-normal text-fg-3">Unit price</th>
                <th className="px-5 py-3 text-right text-xs font-normal text-fg-3">Total</th>
              </tr>
            </thead>
            <tbody>
              {sale.items.map((item) => (
                <tr key={item.id} className="border-b border-fg/[0.06] transition-colors duration-150 hover:bg-fg/[0.03]">
                  <td className={`${cell} text-fg`}>{item.description}</td>
                  <td className={`${cell} text-right tabular-nums text-fg`}>{item.quantity}</td>
                  <td className={`${cell} text-right tabular-nums text-fg-2`}>{formatCurrency(item.unitPrice, currency)}</td>
                  <td className={`${cell} text-right font-medium tabular-nums text-fg`}>{formatCurrency(item.totalPrice, currency)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
        <div className="space-y-4">
          <section aria-label="Customer" className={`${g.card} p-5`}>
            <h2 className={g.sectionTitle}>Customer</h2>
            <dl className="mt-4 space-y-4">
              <div>
                <dt className="text-xs text-fg-2">Name</dt>
                <dd className="mt-1 text-sm text-fg">{name || "Walk-in customer"}</dd>
              </div>
              <div>
                <dt className="text-xs text-fg-2">Status</dt>
                <dd className="mt-1 text-sm text-fg">{statusLabel(sale.status)}</dd>
              </div>
            </dl>
          </section>
          <button type="button" onClick={onBack} className={`${g.buttonSecondary} w-full`}>
            <ArrowLeft className="h-4 w-4 text-fg-2" strokeWidth={1.5} />
            Back to sales analytics
          </button>
        </div>
      </div>
    </Page>
  );
}

// ---------------------------------------------------------------- flock performance

const chartTick = { fill: "var(--fg-3)", fontSize: 12 };
const gridStroke = "color-mix(in srgb, var(--fg) 8%, transparent)";
const tooltipBox = "rounded-md border border-fg/10 bg-card p-3 text-xs";

export function FlockPerformancePage({ currency, onHome, onBack }: { currency: string; onHome: () => void; onBack: () => void }) {
  return (
    <Page>
      <Breadcrumbs onHome={onHome} items={[{ label: "Livestock", onClick: onBack }, { label: "Performance reports" }]} />
      <Loaded read={api.batchReports}>{(reports) => <PerformancePanel reports={reports} currency={currency} />}</Loaded>
    </Page>
  );
}

export function PerformancePanel({ reports, currency }: { reports: BatchReportsView; currency: string }) {
  const { batches, canViewFinance } = reports;
  const [selectedId, setSelectedId] = useState(reports.selectedBatchId ?? "");
  const batch = batches.find((b) => b.id === selectedId) ?? batches[0];

  if (!batch) {
    return (
      <div className="rounded-xl border border-fg/10 bg-card p-10 text-center text-sm font-medium text-fg/60">
        No livestock batch data available yet.
      </div>
    );
  }

  const comparison = batches.slice(0, 10).map((b) => ({
    id: b.id,
    name: b.name.length > 16 ? `${b.name.slice(0, 15)}...` : b.name,
    Revenue: b.totalRevenue,
    Expenses: b.totalExpenses,
  }));

  return (
    <div className="space-y-6">
      <div className="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between">
        <div>
          <h1 className="text-4xl font-semibold text-fg">Batch performance</h1>
          <p className="mt-1 text-xs font-medium text-fg/50">
            {batch.houseName} · {batch.type.replaceAll("_", " ")}
          </p>
        </div>
        <div className="w-full lg:w-[360px]">
          <SearchSelect
            label="Flock"
            value={batch.id}
            onChange={setSelectedId}
            searchPlaceholder="Search flocks"
            emptyText="No flock matches"
            options={batches.map((b) => ({ value: b.id, label: b.name, description: b.status }))}
          />
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4">
        <Tile icon={Activity} label="FCR" value={batch.fcr.toFixed(2)} />
        <Tile icon={Skull} label="Mortality" value={`${batch.mortalityRate.toFixed(2)}%`} />
        <Tile icon={Banknote} label="Net profit" value={canViewFinance ? formatCurrency(batch.netProfitability, currency) : "–"} />
        <Tile icon={Bird} label="Current birds" value={batch.currentCount.toLocaleString()} />
      </div>

      <div className="grid grid-cols-1 gap-5 xl:grid-cols-[minmax(0,1.45fr)_minmax(320px,0.55fr)]">
        <ChartPanel title="FCR trend" icon={<TrendingUp className="h-4 w-4 text-fg-3" />} className="h-[360px]">
          {batch.fcrTrend.length > 0 ? (
            <ResponsiveContainer width="100%" height="100%">
              <LineChart data={batch.fcrTrend} margin={{ top: 12, right: 20, left: 0, bottom: 6 }}>
                <CartesianGrid stroke={gridStroke} strokeDasharray="3 3" vertical={false} />
                <XAxis dataKey="label" tick={chartTick} axisLine={false} tickLine={false} />
                <YAxis tick={chartTick} axisLine={false} tickLine={false} width={44} />
                <Tooltip
                  content={({ active, payload, label }) => {
                    const point = payload?.[0]?.payload as BatchReportView["fcrTrend"][number] | undefined;
                    if (!active || !point) return null;
                    return (
                      <div className={tooltipBox}>
                        <p className="font-medium text-fg">{label}</p>
                        <p className="mt-1 text-fg">FCR: {point.fcr.toFixed(2)}</p>
                        <p className="text-fg/60">Feed: {point.feed.toLocaleString()}</p>
                        <p className="text-fg/60">Output: {point.output.toLocaleString()}</p>
                      </div>
                    );
                  }}
                />
                <Line
                  type="monotone"
                  dataKey="fcr"
                  stroke="var(--accent)"
                  strokeWidth={3}
                  dot={{ r: 4, fill: "var(--card)", stroke: "var(--accent)", strokeWidth: 2 }}
                  activeDot={{ r: 6 }}
                  isAnimationActive={false}
                />
              </LineChart>
            </ResponsiveContainer>
          ) : (
            <EmptyChart label="No weekly FCR points yet." />
          )}
        </ChartPanel>

        <MortalityGauge batch={batch} />
      </div>

      <ChartPanel title="Financial comparison" icon={<Banknote className="h-4 w-4 text-fg-2" />} className="h-[390px]">
        {canViewFinance ? (
          <ResponsiveContainer width="100%" height="100%">
            <BarChart data={comparison} margin={{ top: 16, right: 20, left: 10, bottom: 20 }}>
              <CartesianGrid stroke={gridStroke} strokeDasharray="3 3" vertical={false} />
              <XAxis dataKey="name" tick={{ ...chartTick, fontSize: 11 }} axisLine={false} tickLine={false} />
              <YAxis
                tick={chartTick}
                axisLine={false}
                tickLine={false}
                width={80}
                tickFormatter={(value) => `${currencySymbol(currency)}${Number(value).toLocaleString()}`}
              />
              <Tooltip
                cursor={{ fill: "color-mix(in srgb, var(--fg) 4%, transparent)" }}
                content={({ active, payload, label }) =>
                  active && payload?.length ? (
                    <div className={tooltipBox}>
                      <p className="mb-1 font-medium text-fg">{label}</p>
                      {payload.map((item) => (
                        <p key={String(item.dataKey)} style={{ color: item.color }}>
                          {String(item.dataKey)}: {formatCurrency(Number(item.value), currency)}
                        </p>
                      ))}
                    </div>
                  ) : null
                }
              />
              <Legend wrapperStyle={{ fontSize: 12 }} />
              <Bar dataKey="Revenue" fill="#38bdf8" radius={[6, 6, 0, 0]} maxBarSize={80} isAnimationActive={false} />
              <Bar dataKey="Expenses" fill="#f97316" radius={[6, 6, 0, 0]} maxBarSize={80} isAnimationActive={false} />
            </BarChart>
          </ResponsiveContainer>
        ) : (
          <EmptyChart label="Finance permission is required for revenue and expense charts." />
        )}
      </ChartPanel>
    </div>
  );
}

export function mortalityColor(rate: number) {
  if (rate <= 5) return "#22c55e";
  return rate <= 10 ? "#f97316" : "#ef4444";
}

function MortalityGauge({ batch }: { batch: BatchReportView }) {
  const color = mortalityColor(batch.mortalityRate);
  const stable = batch.mortalityRate <= 5;
  return (
    <ChartPanel
      title="Mortality threshold"
      icon={<Skull className="h-4 w-4" style={{ color }} />}
      className="flex h-[360px] flex-col items-center justify-center"
    >
      <div className="relative h-56 w-56">
        <ResponsiveContainer width="100%" height="100%">
          <RadialBarChart
            data={[{ name: "Mortality", value: Math.min(batch.mortalityRate, 100), fill: color }]}
            innerRadius="72%"
            outerRadius="100%"
            startAngle={90}
            endAngle={-270}
          >
            <PolarAngleAxis type="number" domain={[0, 100]} tick={false} />
            <RadialBar dataKey="value" cornerRadius={12} background={{ fill: gridStroke }} isAnimationActive={false} />
          </RadialBarChart>
        </ResponsiveContainer>
        <div className="absolute inset-0 flex flex-col items-center justify-center">
          <span className="text-4xl font-medium text-fg">{batch.mortalityRate.toFixed(1)}%</span>
          <span className="mt-1 text-xs font-medium text-fg/50">{batch.totalDead.toLocaleString()} deaths</span>
        </div>
      </div>
      <p className={cn("mt-4 rounded-md border border-fg/[0.08] bg-fg/[0.04] px-3 py-2 text-xs font-medium", stable ? "text-accent" : "text-yolk")}>
        Threshold {stable ? "stable" : "exceeded"}
      </p>
    </ChartPanel>
  );
}

function ChartPanel({ title, icon, className, children }: { title: string; icon: ReactNode; className: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="rounded-xl border border-fg/10 bg-card">
      <h2 className="flex items-center gap-2 border-b border-fg/10 px-5 py-4 text-base font-semibold text-fg">
        {icon}
        {title}
      </h2>
      <div className={cn("p-4", className)}>{children}</div>
    </section>
  );
}

function Tile({ icon: Icon, label, value }: { icon: ElementType; label: string; value: string }) {
  return (
    <div className="rounded-lg border border-fg/10 bg-card p-4">
      <div className="flex items-center justify-between gap-3">
        <div className="flex h-10 w-10 items-center justify-center rounded-md border border-fg/[0.08] bg-fg/[0.04] text-fg-2">
          <Icon className="h-5 w-5" />
        </div>
        <span className="text-right text-xs font-medium text-fg/40">{label}</span>
      </div>
      <p className="mt-4 truncate text-2xl font-medium text-fg">{value}</p>
    </div>
  );
}

function EmptyChart({ label }: { label: string }) {
  return (
    <div className="flex h-full items-center justify-center rounded-md border border-dashed border-fg/10 bg-fg/[0.02] text-sm font-medium text-fg/50">
      {label}
    </div>
  );
}

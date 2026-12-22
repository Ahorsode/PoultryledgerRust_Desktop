// Port of poultry-pms src/app/dashboard/flocks/[id]/FlockCharts.tsx: the
// finance, egg, mortality and sales panels.

import type { ReactNode } from "react";
import { Bar, BarChart, CartesianGrid, Cell, ComposedChart, Legend, Line, LineChart, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import type { BatchFinance } from "../bindings/BatchFinance";
import type { EggPoint } from "../bindings/EggPoint";
import type { FinanceSummaryPoint } from "../bindings/FinanceSummaryPoint";
import type { MortalityPoint } from "../bindings/MortalityPoint";
import type { SalesPoint } from "../bindings/SalesPoint";
import { cn, formatCompactMoney, formatCurrency } from "../lib/format";
import { Panel, PanelHeader, tone } from "./flock-ui";

const MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
const tick = { fill: "var(--fg-3)", fontSize: 11, fontFamily: MONO };
const gridStroke = "color-mix(in srgb, var(--fg) 6%, transparent)";
const cursorFill = { fill: "color-mix(in srgb, var(--fg) 3%, transparent)" };
const cursorLine = { stroke: "color-mix(in srgb, var(--fg) 12%, transparent)" };
const ACCENT = "var(--accent)";
const NEGATIVE = "var(--neg-solid)";
const compact = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 });
const fullNumber = new Intl.NumberFormat("en-US");

export function ChartCard({ title, right, children }: { title: string; right?: ReactNode; children: ReactNode }) {
  return (
    <Panel label={title}>
      <PanelHeader title={title} right={right} />
      <div className="p-5">{children}</div>
    </Panel>
  );
}

function HeaderMeta({ children, className }: { children: ReactNode; className?: string }) {
  return <span className={cn("text-xs", tone.muted, className)}>{children}</span>;
}

function ChartEmpty({ label }: { label: string }) {
  return (
    <div className="flex h-60 items-center justify-center rounded-lg border border-dashed border-fg/[0.08] px-6 text-center">
      <p className={cn("text-[13px]", tone.text2)}>{label}</p>
    </div>
  );
}

function TooltipBox({ label, rows }: { label: ReactNode; rows: { key: string; name: string; value: string; color?: string }[] }) {
  return (
    <div className="rounded-lg border border-fg/[0.08] bg-raised px-3 py-2 text-xs">
      <p className={cn("mb-1 font-medium", tone.text)}>{label}</p>
      {rows.map((row) => (
        <p key={row.key} className={cn("flex items-center gap-2", tone.text2)}>
          {row.color ? <span className="h-2 w-2 shrink-0 rounded-sm" style={{ backgroundColor: row.color }} /> : null}
          {row.name}
          <span className={cn("ml-auto pl-4 tabular-nums", tone.text)}>{row.value}</span>
        </p>
      ))}
    </div>
  );
}

/** "12 crates and 5 eggs" / "1 crate". */
export function eggTotalLabel(total: number, eggsPerCrate = 30) {
  const epc = eggsPerCrate > 0 ? eggsPerCrate : 30;
  const crates = Math.floor(total / epc);
  const rem = total % epc;
  const word = crates === 1 ? "crate" : "crates";
  return rem > 0 ? `${fullNumber.format(crates)} ${word} and ${rem} eggs` : `${fullNumber.format(crates)} ${word}`;
}

export function EggTrendPanel({ data, eggsPerCrate = 30 }: { data: EggPoint[]; eggsPerCrate?: number }) {
  const total = data.reduce((s, d) => s + d.eggs, 0);
  return (
    <ChartCard title="Egg production" right={<HeaderMeta className="tabular-nums">{eggTotalLabel(total, eggsPerCrate)}</HeaderMeta>}>
      {data.length > 0 ? (
        <div className="h-[260px] w-full">
          <ResponsiveContainer width="100%" height="100%">
            <LineChart data={data} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
              <CartesianGrid stroke={gridStroke} vertical={false} />
              <XAxis dataKey="label" tick={tick} axisLine={false} tickLine={false} tickMargin={8} minTickGap={16} />
              <YAxis
                tick={tick}
                axisLine={false}
                tickLine={false}
                width={44}
                // A laying flock moves within a narrow band; start near the lowest day so the trend reads.
                domain={[(min: number) => Math.max(0, Math.floor((min * 0.9) / 10) * 10), "auto"]}
                tickFormatter={(v) => compact.format(Number(v))}
              />
              <Tooltip
                cursor={cursorLine}
                content={({ active, payload, label }) =>
                  active && payload?.[0] ? (
                    <TooltipBox
                      label={label}
                      rows={[{ key: "eggs", name: "Collected", value: `${fullNumber.format(Number(payload[0].value))} eggs`, color: ACCENT }]}
                    />
                  ) : null
                }
              />
              <Line
                type="monotone"
                dataKey="eggs"
                stroke={ACCENT}
                strokeWidth={2}
                dot={false}
                activeDot={{ r: 4, fill: ACCENT, stroke: "var(--card)", strokeWidth: 2 }}
                isAnimationActive={false}
              />
            </LineChart>
          </ResponsiveContainer>
        </div>
      ) : (
        <ChartEmpty label="No egg production logged yet" />
      )}
    </ChartCard>
  );
}

export function MortalityTrendPanel({ data }: { data: MortalityPoint[] }) {
  return (
    <ChartCard
      title="Mortality"
      right={
        <span className="flex items-center gap-3 text-xs">
          <span className={cn("flex items-center gap-1.5", tone.text2)}>
            <span className="h-2 w-2 rounded-sm" style={{ backgroundColor: NEGATIVE }} /> Deaths
          </span>
          <span className={cn("flex items-center gap-1.5", tone.text2)}>
            <span className="h-px w-3 bg-fg-2" /> Cumulative %
          </span>
        </span>
      }
    >
      {data.length > 0 ? (
        <div className="h-[260px] w-full">
          <ResponsiveContainer width="100%" height="100%">
            <ComposedChart data={data} margin={{ top: 8, right: 0, left: 0, bottom: 0 }}>
              <CartesianGrid stroke={gridStroke} vertical={false} />
              <XAxis dataKey="label" tick={tick} axisLine={false} tickLine={false} tickMargin={8} minTickGap={16} />
              <YAxis yAxisId="left" tick={tick} axisLine={false} tickLine={false} width={32} allowDecimals={false} />
              <YAxis yAxisId="right" orientation="right" tick={tick} axisLine={false} tickLine={false} width={44} tickFormatter={(v) => `${v}%`} />
              <Tooltip
                cursor={cursorFill}
                content={({ active, payload, label }) =>
                  active && payload?.length ? (
                    <TooltipBox
                      label={label}
                      rows={payload.map((item) => ({
                        key: String(item.dataKey),
                        name: String(item.name),
                        value: item.dataKey === "rate" ? `${Number(item.value).toFixed(2)}%` : fullNumber.format(Number(item.value)),
                        color: item.dataKey === "rate" ? "var(--fg-2)" : NEGATIVE,
                      }))}
                    />
                  ) : null
                }
              />
              <Bar yAxisId="left" dataKey="deaths" name="Deaths" fill={NEGATIVE} fillOpacity={0.85} radius={[3, 3, 0, 0]} maxBarSize={16} isAnimationActive={false} />
              <Line
                yAxisId="right"
                type="monotone"
                dataKey="rate"
                name="Cumulative %"
                stroke="var(--fg-2)"
                strokeWidth={1.5}
                dot={false}
                activeDot={{ r: 3, fill: "var(--fg-2)", stroke: "var(--card)", strokeWidth: 2 }}
                isAnimationActive={false}
              />
            </ComposedChart>
          </ResponsiveContainer>
        </div>
      ) : (
        <ChartEmpty label="No deaths recorded" />
      )}
    </ChartCard>
  );
}

// ---------------------------------------------------------------- money

function MoneyTooltip({
  active,
  payload,
  label,
  currency,
}: {
  active?: boolean;
  payload?: ReadonlyArray<{ dataKey?: unknown; name?: unknown; value?: unknown; color?: string }>;
  label?: ReactNode;
  currency: string;
}) {
  if (!active || !payload?.length) return null;
  return (
    <TooltipBox
      label={label}
      rows={payload.map((item) => ({
        key: String(item.dataKey),
        name: String(item.name),
        value: formatCurrency(Number(item.value || 0), currency),
        color: item.color,
      }))}
    />
  );
}

/**
 * Fixed category order, matching the finance summary's keys. Revenue leads in
 * the accent; the cost types are graded neutrals.
 */
const LIFETIME_CATEGORIES = [
  { key: "initial", shortLabel: "Initial", fill: "var(--fg-2)", name: "Initial (batch only)" },
  { key: "consumption", shortLabel: "Feed & med", fill: "#7c7c82", name: "Feed & med (by usage)" },
  { key: "operating", shortLabel: "Operating", fill: "#606066", name: "Operating" },
  { key: "general", shortLabel: "General", fill: "#48484d", name: "General share" },
  { key: "revenue", shortLabel: "Revenue", fill: ACCENT, name: "Revenue" },
] as const;

const categoryFill = (key: string) => LIFETIME_CATEGORIES.find((c) => c.key === key)?.fill ?? "#7c7c82";
const summaryAmount = (summary: FinanceSummaryPoint[], key: string) => summary.find((r) => r.key === key)?.amount ?? 0;

/** The lifetime bars, and whether they need a log scale to stay readable. */
export function lifetimeBars(summary: FinanceSummaryPoint[]) {
  const bars = LIFETIME_CATEGORIES.map((category) => {
    const amount = summaryAmount(summary, category.key);
    return {
      key: category.key,
      label: category.shortLabel,
      fill: category.fill,
      name: category.name,
      amount,
      // A log scale cannot plot 0; null keeps the slot on the axis.
      chartAmount: amount > 0 ? amount : null,
    };
  });
  const positive = bars.map((b) => b.amount).filter((a) => a > 0);
  const logScale = positive.length >= 2 && Math.max(...positive) / Math.min(...positive) >= 25;
  return { bars, positive, logScale };
}

/** Totals per category; also the legend for both finance charts. */
function CategoryTotals({ summary, currency }: { summary: FinanceSummaryPoint[]; currency: string }) {
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-4 sm:grid-cols-3 lg:grid-cols-5">
      {LIFETIME_CATEGORIES.map((category) => {
        const amount = summaryAmount(summary, category.key);
        return (
          <div key={category.key} className={cn("min-w-0", amount <= 0 && "opacity-50")}>
            <dt className={cn("flex items-center gap-2 text-xs", tone.text2)}>
              <span className="h-2 w-2 shrink-0 rounded-sm" style={{ backgroundColor: category.fill }} />
              {category.key === "general" ? "General share" : category.shortLabel}
            </dt>
            <dd className={cn("mt-1 truncate text-sm tabular-nums", category.key === "revenue" ? tone.accent : tone.text)}>
              {formatCurrency(amount, currency)}
            </dd>
          </div>
        );
      })}
    </dl>
  );
}

function SubLabel({ children }: { children: ReactNode }) {
  return <p className={cn("text-[13px]", tone.text2)}>{children}</p>;
}

/** `finance` is null for those who may not see it. */
export function FinanceTrendPanel({ finance, currency }: { finance: BatchFinance | null; currency: string }) {
  const summary = finance?.financeSummary ?? [];
  const monthly = finance?.financeMonthly ?? [];
  const netProfit = summary.reduce((sum, row) => (row.key === "revenue" ? sum + row.amount : sum - row.amount), 0);
  const { bars, positive, logScale } = lifetimeBars(summary);
  const money = (v: number) => formatCompactMoney(v, currency);

  return (
    <ChartCard title="Revenue and expenses" right={<HeaderMeta className="hidden sm:block">Lifetime and by month</HeaderMeta>}>
      {!finance ? (
        <ChartEmpty label="You need finance access to see revenue and expenses" />
      ) : (
        <div className="space-y-8">
          <CategoryTotals summary={summary} currency={currency} />

          <div>
            <div className="mb-4 flex flex-wrap items-baseline justify-between gap-2">
              <SubLabel>Lifetime cost structure</SubLabel>
              {logScale ? <HeaderMeta>Log scale, so smaller costs stay visible</HeaderMeta> : null}
            </div>
            <div className="h-[280px] w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={bars} margin={{ top: 8, right: 4, left: 0, bottom: 0 }}>
                  <CartesianGrid stroke={gridStroke} vertical={false} />
                  <XAxis dataKey="label" tick={tick} axisLine={false} tickLine={false} interval={0} tickMargin={8} />
                  <YAxis
                    scale={logScale ? "log" : "auto"}
                    domain={logScale ? [Math.max(1, Math.min(...positive) * 0.5), "auto"] : [0, "auto"]}
                    tick={tick}
                    axisLine={false}
                    tickLine={false}
                    width={56}
                    tickFormatter={money}
                    allowDataOverflow
                  />
                  <Tooltip
                    content={({ active, payload, label }) => {
                      if (!active || !payload?.[0]) return null;
                      const row = payload[0].payload as (typeof bars)[number];
                      return (
                        <TooltipBox
                          label={label}
                          rows={[{ key: row.key, name: row.name, value: formatCurrency(row.amount, currency), color: row.fill }]}
                        />
                      );
                    }}
                    cursor={cursorFill}
                  />
                  <Bar
                    dataKey={logScale ? "chartAmount" : "amount"}
                    radius={[4, 4, 0, 0]}
                    maxBarSize={40}
                    minPointSize={4}
                    isAnimationActive={false}
                  >
                    {bars.map((row) => (
                      <Cell key={row.key} fill={row.fill} fillOpacity={row.amount > 0 ? 1 : 0.3} />
                    ))}
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            </div>
          </div>

          <div className={cn("flex flex-wrap items-baseline justify-between gap-2 border-t pt-5", tone.hairline)}>
            <SubLabel>Net position</SubLabel>
            <span className={cn("text-xl tabular-nums", netProfit >= 0 ? tone.accent : tone.negative)}>
              {formatCurrency(netProfit, currency)}
            </span>
          </div>

          {monthly.length > 0 ? (
            <div>
              <div className="mb-4">
                <SubLabel>Monthly activity</SubLabel>
              </div>
              <div className="h-[280px] w-full">
                <ResponsiveContainer width="100%" height="100%">
                  <BarChart data={monthly} margin={{ top: 8, right: 4, left: 0, bottom: 0 }} barGap={4}>
                    <CartesianGrid stroke={gridStroke} vertical={false} />
                    <XAxis dataKey="label" tick={tick} axisLine={false} tickLine={false} tickMargin={8} />
                    <YAxis tick={tick} axisLine={false} tickLine={false} width={56} tickFormatter={money} />
                    <Tooltip
                      content={({ active, payload, label }) => (
                        <MoneyTooltip active={active} payload={payload} label={label} currency={currency} />
                      )}
                      cursor={cursorFill}
                    />
                    <Legend
                      iconType="square"
                      iconSize={8}
                      wrapperStyle={{ fontSize: 12, paddingTop: 12 }}
                      formatter={(value) => <span style={{ color: "var(--fg-2)" }}>{value}</span>}
                    />
                    <Bar dataKey="revenue" fill={ACCENT} name="Revenue" radius={[4, 4, 0, 0]} maxBarSize={20} isAnimationActive={false} />
                    <Bar dataKey="initial" stackId="monthlyExp" fill={categoryFill("initial")} name="Initial" maxBarSize={20} isAnimationActive={false} />
                    <Bar dataKey="operating" stackId="monthlyExp" fill={categoryFill("operating")} name="Operating" maxBarSize={20} isAnimationActive={false} />
                    <Bar dataKey="consumption" stackId="monthlyExp" fill={categoryFill("consumption")} name="Feed & med (by usage)" maxBarSize={20} isAnimationActive={false} />
                    <Bar dataKey="general" stackId="monthlyExp" fill={categoryFill("general")} name="General share" radius={[4, 4, 0, 0]} maxBarSize={20} isAnimationActive={false} />
                  </BarChart>
                </ResponsiveContainer>
              </div>
            </div>
          ) : null}
        </div>
      )}
    </ChartCard>
  );
}

export function SalesTrendPanel({ data, currency }: { data: SalesPoint[]; currency: string }) {
  const total = data.reduce((s, d) => s + d.revenue, 0);
  return (
    <ChartCard title="Sales" right={<HeaderMeta className="tabular-nums">{formatCurrency(total, currency)}</HeaderMeta>}>
      {data.length > 0 ? (
        <div className="h-[260px] w-full">
          <ResponsiveContainer width="100%" height="100%">
            <LineChart data={data} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
              <CartesianGrid stroke={gridStroke} vertical={false} />
              <XAxis dataKey="label" tick={tick} axisLine={false} tickLine={false} tickMargin={8} minTickGap={16} />
              <YAxis tick={tick} axisLine={false} tickLine={false} width={56} tickFormatter={(v) => formatCompactMoney(v, currency)} />
              <Tooltip
                content={({ active, payload, label }) => <MoneyTooltip active={active} payload={payload} label={label} currency={currency} />}
                cursor={cursorLine}
              />
              <Line
                type="monotone"
                dataKey="revenue"
                name="Revenue"
                stroke={ACCENT}
                strokeWidth={2}
                dot={false}
                activeDot={{ r: 4, fill: ACCENT, stroke: "var(--card)", strokeWidth: 2 }}
                isAnimationActive={false}
              />
            </LineChart>
          </ResponsiveContainer>
        </div>
      ) : (
        <ChartEmpty label="No sales recorded for this batch yet" />
      )}
    </ChartCard>
  );
}

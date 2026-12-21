// Port of poultry-pms src/app/dashboard/flocks/[id]/FlockCharts.tsx: the egg
// and mortality panels. The finance and sales panels come with P4.

import type { ReactNode } from "react";
import { Bar, CartesianGrid, ComposedChart, Line, LineChart, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import type { EggPoint } from "../bindings/EggPoint";
import type { MortalityPoint } from "../bindings/MortalityPoint";
import { cn } from "../lib/format";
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

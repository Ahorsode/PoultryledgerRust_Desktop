// Port of poultry-pms src/app/dashboard/reports (page.tsx, ReportsClient.tsx).
// "Download PDF" saves what the web's /api/reports/pdf address returns; the
// web's page has no button for it.

import { useCallback, useEffect, useRef, useState, type ElementType, type ReactNode } from "react";
import { Activity, Calendar, Download, Egg, FileText, Heart, ShieldAlert, TrendingDown, TrendingUp, User, Wheat } from "lucide-react";
import type { FarmReportView } from "../bindings/FarmReportView";
import type { FlockView } from "../bindings/FlockView";
import type { MoneyDay } from "../bindings/MoneyDay";
import { Button, Input } from "../components/ui";
import { useToast } from "../components/toast";
import { api, errorMessage } from "../lib/commands";
import { buildFarmReportPdf, farmReportFileName } from "../lib/farm-report-pdf";
import { cn, dateInputValue, formatCurrency } from "../lib/format";
import { formatCratesAndEggs } from "./Eggs";
import { ReportMaker } from "./ReportMaker";

/** The day `days` before today, for a date input. */
export function daysAgo(days: number, now = new Date()) {
  const start = new Date(now);
  start.setDate(start.getDate() - days);
  return dateInputValue(start.toISOString());
}

export default function ReportsPage({
  flocks,
  eggsPerCrate,
  currency,
  onOpenFlock,
}: {
  flocks: FlockView[];
  eggsPerCrate: number;
  currency: string;
  onOpenFlock: (id: string) => void;
}) {
  const toast = useToast();
  const money = (v: number) => formatCurrency(v, currency);
  const [report, setReport] = useState<FarmReportView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [startDate, setStartDate] = useState(() => daysAgo(30));
  const [endDate, setEndDate] = useState(() => daysAgo(0));
  /** The dates the figures on screen are for. */
  const [shown, setShown] = useState({ start: startDate, end: endDate });

  const fetchReport = useCallback(async (start: string, end: string) => {
    setLoading(true);
    try {
      setReport(await api.farmReport(start, end));
      setShown({ start, end });
      setError(null);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  const first = useRef(shown);
  useEffect(() => {
    void fetchReport(first.current.start, first.current.end);
  }, [fetchReport]);

  const apply = (start: string) => {
    const end = daysAgo(0);
    setStartDate(start);
    setEndDate(end);
    void fetchReport(start, end);
  };
  const thisMonth = () => {
    const now = new Date();
    apply(dateInputValue(new Date(now.getFullYear(), now.getMonth(), 1).toISOString()));
  };

  const downloadPdf = async () => {
    if (!report || saving) return;
    setSaving(true);
    try {
      const file = await buildFarmReportPdf(report, shown.start, shown.end, currency);
      const path = await api.downloadSave(farmReportFileName(shown.start, shown.end), file);
      toast.success(`Report downloaded: ${path}`);
    } catch (err) {
      toast.error(errorMessage(err) || "Could not create the PDF. Please try again.");
    } finally {
      setSaving(false);
    }
  };

  const options = flocks.map((f) => ({ id: f.id, batchName: f.batchName }));

  return (
    <div className="mx-auto max-w-7xl space-y-7 px-4 py-8">
      <div className="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between">
        <div>
          <h1 className="text-3xl font-semibold leading-tight text-fg">Reports</h1>
          <p className="mt-2 text-sm text-fg-2">Farm-wide figures and batch report exports</p>
        </div>
        <ReportMaker flocks={options} currency={currency} />
      </div>

      <section aria-label="Batch reports" className="overflow-hidden rounded-lg border border-fg/[0.08] bg-card">
        <div className="border-b border-fg/10 bg-emerald-500/[0.06] px-6 py-5">
          <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
            <FileText className="h-4 w-4 text-fg-3" />
            Batch reports
          </h2>
          <p className="mt-1 max-w-2xl text-xs font-medium leading-relaxed text-fg/60">
            Click a batch name to open livestock management. Use Make a report to download PDF or Word for that unit.
          </p>
        </div>
        <div className="divide-y divide-fg/5">
          {flocks.length === 0 ? (
            <div className="px-6 py-10 text-center text-xs font-medium text-fg/40">
              No livestock batches yet. Create a batch first, then generate reports here.
            </div>
          ) : (
            flocks.map((batch) => (
              <div key={batch.id} className="flex flex-wrap items-center justify-between gap-3 px-6 py-4">
                <div className="min-w-0">
                  <button type="button" onClick={() => onOpenFlock(batch.id)} className="truncate text-sm font-medium text-fg hover:underline">
                    {batch.batchName || "Unnamed batch"}
                  </button>
                  <p className="mt-0.5 text-xs font-medium text-fg/45">
                    {batch.currentCount.toLocaleString()} birds · {(batch.status || "active").toUpperCase()}
                    {batch.houseName ? ` · ${batch.houseName}` : ""}
                  </p>
                </div>
                <ReportMaker flocks={options} presetId={batch.id} currency={currency} />
              </div>
            ))
          )}
        </div>
      </section>

      <section aria-label="Farm analytics period" className="rounded-lg border border-fg/10 bg-card p-5">
        <div className="mb-4 flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
          <div>
            <p className="text-xs font-medium text-fg/45">Farm analytics period</p>
            <p className="text-sm font-medium text-fg">Farm summary for the dates you pick</p>
          </div>
          <div className="flex flex-wrap gap-2">
            <PresetChip label="7 days" onClick={() => apply(daysAgo(7))} disabled={loading} />
            <PresetChip label="30 days" onClick={() => apply(daysAgo(30))} disabled={loading} />
            <PresetChip label="This month" onClick={thisMonth} disabled={loading} />
          </div>
        </div>
        <div className="flex flex-col gap-3 lg:flex-row lg:items-end lg:justify-end">
          <DateField label="From" value={startDate} onChange={setStartDate} />
          <DateField label="To" value={endDate} onChange={setEndDate} />
          <Button
            variant="primary"
            onClick={() => fetchReport(startDate, endDate)}
            isLoading={loading}
            loadingText="Updating..."
            className="h-11 px-5"
          >
            Update view
          </Button>
          <Button onClick={downloadPdf} disabled={!report || loading} isLoading={saving} loadingText="Preparing" className="h-11 px-5">
            <Download className="h-4 w-4" strokeWidth={1.75} />
            Download PDF
          </Button>
        </div>
      </section>

      {error ? <div className="rounded-lg border border-neg/40 bg-card p-4 text-sm text-neg">{error}</div> : null}
      {report ? <Figures report={report} eggsPerCrate={eggsPerCrate} money={money} /> : null}
    </div>
  );
}

function Figures({ report, eggsPerCrate, money }: { report: FarmReportView; eggsPerCrate: number; money: (v: number) => string }) {
  const { kpis } = report;
  return (
    <>
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <MetricCard
          title="Net income"
          value={money(kpis.netIncome)}
          sub="Consolidated ledger"
          icon={kpis.netIncome >= 0 ? TrendingUp : TrendingDown}
          negative={kpis.netIncome < 0}
        />
        <MetricCard title="Revenue" value={money(kpis.totalRevenue)} sub="Period total" icon={TrendingUp} />
        <MetricCard title="Expenses" value={money(kpis.totalExpense)} sub="Period total" icon={TrendingDown} />
        <MetricCard title="Feed conversion" value={kpis.averageFcr.toFixed(2)} sub="Average FCR" icon={Wheat} />
        <MetricCard
          title="Eggs collected"
          value={formatCratesAndEggs(kpis.totalEggsCollected, eggsPerCrate)}
          sub={`${kpis.totalEggsCollected.toLocaleString()} eggs`}
          icon={Egg}
        />
        <MetricCard
          title="Mortality rate"
          value={`${kpis.mortalityRate.toFixed(2)}%`}
          sub={`${kpis.totalMortality} deaths`}
          icon={Heart}
          negative={kpis.mortalityRate >= 5}
        />
      </div>

      <div className="grid grid-cols-1 gap-7 lg:grid-cols-3">
        <Panel title="Revenue vs expenses" icon={Activity} className="lg:col-span-2">
          <div className="mb-4 flex gap-4 text-xs font-medium">
            <span className="flex items-center gap-1.5 text-fg">
              <span className="h-2 w-2 rounded-full bg-accent" /> Revenue
            </span>
            <span className="flex items-center gap-1.5 text-neg">
              <span className="h-2 w-2 rounded-full bg-[#fb7185]" /> Expenses
            </span>
          </div>
          <TrendChart trends={report.dailyTrends} />
        </Panel>

        <Panel title="Category split" icon={FileText}>
          <div tabIndex={0} className="custom-scrollbar max-h-56 space-y-3 overflow-y-auto pr-1">
            {report.revenueByCategory.length === 0 && report.expenseByCategory.length === 0 ? (
              <p className="py-8 text-center text-xs font-medium text-fg/35">No category data.</p>
            ) : (
              <>
                {report.revenueByCategory.map((c) => (
                  <SplitRow key={`rev-${c.category}`} label={c.category} value={money(c.amount)} className="text-accent" />
                ))}
                {report.expenseByCategory.map((c) => (
                  <SplitRow key={`exp-${c.category}`} label={c.category} value={money(c.amount)} className="text-neg" />
                ))}
              </>
            )}
          </div>
        </Panel>
      </div>

      <Panel title="Operational audit trail" icon={ShieldAlert} badge={`${report.auditTimeline.length} entries`}>
        <div tabIndex={0} className="custom-scrollbar max-h-[360px] overflow-auto">
          {report.auditTimeline.length === 0 ? (
            <p className="py-10 text-center text-xs font-medium text-fg/35">No audit activity in this period.</p>
          ) : (
            <table className="w-full min-w-[720px] text-left">
              <thead>
                <tr className="border-b border-fg/10 text-xs font-medium text-fg/45">
                  <th className="px-4 py-3">When</th>
                  <th className="px-4 py-3">Action</th>
                  <th className="px-4 py-3">Description</th>
                  <th className="px-4 py-3 text-right">User</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-fg/5">
                {report.auditTimeline.map((log) => (
                  <tr key={log.id} className="hover:bg-fg/[0.03]">
                    <td className="px-4 py-3 font-mono text-xs text-fg/70">
                      {new Date(log.createdAt).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}
                    </td>
                    <td className="px-4 py-3">
                      <span className="rounded border border-fg/10 bg-fg/[0.04] px-2 py-0.5 text-xs font-medium text-fg">
                        {log.actionType?.replace(/_/g, " ") || "System"}
                      </span>
                    </td>
                    <td className="max-w-md px-4 py-3 text-xs text-fg/65">{log.description}</td>
                    <td className="px-4 py-3 text-right text-xs font-medium text-fg/50">
                      <span className="inline-flex items-center justify-end gap-1.5">
                        <User className="h-3.5 w-3.5" />
                        {log.userName}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </Panel>
    </>
  );
}

function TrendChart({ trends }: { trends: MoneyDay[] }) {
  if (trends.length < 2) {
    return (
      <div className="flex h-48 items-center justify-center text-xs font-medium text-fg/40">
        Not enough data to plot trends for this period.
      </div>
    );
  }
  const maxVal = Math.max(...trends.map((t) => Math.max(t.revenue, t.expense, 100)));
  const [width, height, padding] = [600, 180, 20];
  const points = (pick: (t: MoneyDay) => number) =>
    trends
      .map((t, i) => {
        const x = padding + (i / (trends.length - 1)) * (width - padding * 2);
        const y = height - padding - (pick(t) / maxVal) * (height - padding * 2);
        return `${x},${y}`;
      })
      .join(" ");
  const label = (day: string) => new Date(day).toLocaleDateString(undefined, { month: "short", day: "numeric" });
  const line = { fill: "none", strokeWidth: 3, strokeLinecap: "round", strokeLinejoin: "round" } as const;
  return (
    <div className="w-full overflow-hidden">
      <svg viewBox={`0 0 ${width} ${height}`} className="h-auto w-full" role="img" aria-label="Revenue and expenses per day">
        <line x1={padding} y1={height - padding} x2={width - padding} y2={height - padding} stroke="color-mix(in srgb, var(--fg) 8%, transparent)" />
        <polyline {...line} stroke="var(--accent)" points={points((t) => t.revenue)} />
        <polyline {...line} stroke="#fb7185" points={points((t) => t.expense)} />
      </svg>
      <div className="mt-2 flex justify-between px-2 text-xs font-medium text-fg/40">
        <span>{label(trends[0].date)}</span>
        <span>{label(trends[trends.length - 1].date)}</span>
      </div>
    </div>
  );
}

function PresetChip({ label, onClick, disabled }: { label: string; onClick: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className="min-h-10 rounded-lg border border-fg/[0.14] px-3.5 text-sm font-medium text-fg-2 transition-colors duration-150 hover:border-fg/25 hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60 disabled:opacity-50"
    >
      {label}
    </button>
  );
}

function DateField({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  return (
    <Input
      label={label}
      type="date"
      leading={<Calendar className="h-4 w-4" strokeWidth={1.75} />}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    />
  );
}

function MetricCard({
  title,
  value,
  sub,
  icon: Icon,
  negative,
}: {
  title: string;
  value: string;
  sub: string;
  icon: ElementType;
  negative?: boolean;
}) {
  return (
    <div className="rounded-lg border border-fg/[0.08] bg-fg/[0.04] p-4">
      <div className={cn("mb-2 flex items-center gap-2 text-xs font-medium", negative ? "text-neg" : "text-fg/50")}>
        <Icon className="h-3.5 w-3.5" />
        {title}
      </div>
      <p className="text-2xl font-medium text-fg">{value}</p>
      <p className="mt-1 text-xs font-medium text-fg/40">{sub}</p>
    </div>
  );
}

function Panel({
  title,
  icon: Icon,
  children,
  badge,
  className,
}: {
  title: string;
  icon: ElementType;
  children: ReactNode;
  badge?: string;
  className?: string;
}) {
  return (
    <section aria-label={title} className={cn("overflow-hidden rounded-lg border border-fg/10 bg-card", className)}>
      <div className="flex items-center justify-between border-b border-fg/10 bg-fg/[0.04] px-5 py-4">
        <h3 className="flex items-center gap-2 text-sm font-medium text-fg">
          <Icon className="h-4 w-4 text-fg-3" />
          {title}
        </h3>
        {badge ? (
          <span className="rounded-full border border-fg/10 bg-fg/[0.04] px-2.5 py-1 text-xs font-medium text-fg/45">{badge}</span>
        ) : null}
      </div>
      <div className="p-5">{children}</div>
    </section>
  );
}

function SplitRow({ label, value, className }: { label: string; value: string; className: string }) {
  return (
    <div className="flex items-center justify-between gap-3 text-xs">
      <span className="min-w-0 truncate font-medium text-fg/70">{label}</span>
      <span className={cn("shrink-0 font-medium", className)}>{value}</span>
    </div>
  );
}

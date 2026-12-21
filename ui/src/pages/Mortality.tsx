// Port of poultry-pms src/app/dashboard/mortality/page.tsx. The web's
// "Isolation" column always reads "None" (deaths never carry a room), so it is
// left out.

import { Activity, AlertTriangle, Eye, History } from "lucide-react";
import type { FlockView } from "../bindings/FlockView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import type { MortalityLogView } from "../bindings/MortalityLogView";
import type { MortalityReason } from "../bindings/MortalityReason";
import { formatCount, formatShortDate } from "../lib/format";
import { QuickMortalityLogger } from "./QuickMortalityLogger";

export default function MortalityPage({
  flocks,
  logs,
  catalog,
  reasons,
  canEdit,
  onChanged,
  onOpenFlock,
}: {
  flocks: FlockView[];
  logs: MortalityLogView[];
  catalog: LivestockCatalog;
  reasons: MortalityReason[];
  canEdit: boolean;
  onChanged: () => void;
  /** "Explore": the unit's Manage page. */
  onOpenFlock: (id: string) => void;
}) {
  const total = logs.reduce((sum, log) => sum + log.count, 0);

  return (
    <div className="mx-auto max-w-7xl space-y-6 px-3 py-7">
      <div className="rounded-xl border border-fg/[0.08] bg-page p-6">
        <h1 className="text-3xl font-semibold leading-tight text-fg">Mortality</h1>
        <p className="mt-2 text-sm text-fg-2">Deaths logged across your units, newest first</p>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="rounded-xl border border-fg/[0.08] bg-card p-6">
          <p className="mb-1 text-xs font-medium text-neg">Total deaths (history)</p>
          <p className="text-4xl font-medium text-fg">
            {formatCount(total)} <span className="text-xs font-normal text-neg">livestock</span>
          </p>
          <p className="mt-3 text-xs font-medium text-neg">Across all active &amp; archived batches</p>
        </div>
        <div className="rounded-xl border border-fg/[0.08] bg-card p-6">
          <div className="mb-2 flex items-center gap-2">
            <AlertTriangle className="h-5 w-5 text-fg-3" />
            <p className="text-xs font-medium text-fg-2">Health tip</p>
          </div>
          <p className="text-sm font-medium leading-relaxed text-fg-3">
            Consistent mortality logging helps identify early signs of disease. If mortality exceeds 1% in 24 hours, contact a
            veterinarian immediately.
          </p>
        </div>
      </div>

      {canEdit && (
        <div className="rounded-xl border border-fg/[0.08] bg-card p-6">
          <QuickMortalityLogger
            flocks={flocks.filter((f) => f.status === "active")}
            catalog={catalog}
            reasons={reasons}
            rooms={[]}
            kind="DEAD"
            onChanged={onChanged}
          />
        </div>
      )}

      <div className="overflow-hidden rounded-xl border border-fg/[0.08] bg-card">
        <div className="flex items-center gap-2 border-b border-fg/[0.08] bg-fg/[0.04] px-6 py-4">
          <History className="h-4 w-4 text-neg" />
          <h2 className="text-sm font-medium text-neg">Historical mortality record</h2>
        </div>
        {logs.length > 0 ? (
          <div className="overflow-x-auto">
            <table className="min-w-full divide-y divide-fg/[0.06]">
              <thead>
                <tr className="text-left text-xs font-semibold text-fg-3">
                  <th scope="col" className="px-5 py-3">Date</th>
                  <th scope="col" className="px-5 py-3">Batch</th>
                  <th scope="col" className="px-5 py-3">Count</th>
                  <th scope="col" className="px-5 py-3">Reason</th>
                  <th scope="col" className="px-5 py-3 text-right">Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-fg/[0.06]">
                {logs.map((log, index) => (
                  <tr key={log.id} className="transition-colors hover:bg-fg/[0.03]">
                    <td className="whitespace-nowrap px-5 py-3 text-sm font-medium text-fg-2">{formatShortDate(log.logDate)}</td>
                    <td className="whitespace-nowrap px-5 py-3 text-sm font-medium text-fg">
                      {log.batchName || `Livestock ${index + 1}`} ({log.typeLabel})
                    </td>
                    <td className="whitespace-nowrap px-5 py-3 text-lg font-medium text-neg">{formatCount(log.count)}</td>
                    <td className="px-5 py-3 text-sm font-medium">
                      <span className="block text-fg">
                        {log.category} › {log.subCategory}
                      </span>
                      {log.reason ? <span className="mt-1 block text-xs text-fg-3">{log.reason}</span> : null}
                    </td>
                    <td className="px-5 py-3 text-right">
                      <button
                        type="button"
                        onClick={() => onOpenFlock(log.batchId)}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-fg/[0.08] bg-fg/[0.04] px-3 py-1.5 text-xs font-medium text-fg transition-colors hover:bg-fg/[0.04]"
                      >
                        <Eye className="h-3 w-3" /> Explore
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <div className="py-24 text-center">
            <Activity className="mx-auto mb-3 h-12 w-12 text-fg-2" />
            <p className="font-medium text-fg-3">No deaths recorded</p>
          </div>
        )}
      </div>
    </div>
  );
}

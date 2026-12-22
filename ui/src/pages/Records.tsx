// Ports of poultry-pms src/app/dashboard/settings/trash and admin/logs: the
// deleted records, and who changed what.
//
// The trash has no "Sales" tab: that is the web's old `sales` table, which
// nothing fills any more. In the audit log's Deletions tab the web's Restore
// always fails (it expects an older format than the app saves), so here the
// button takes the record out of the trash, and shows only while it is there.

import { useState, type ReactNode } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Calendar,
  CheckCircle2,
  ClipboardList,
  Egg,
  Eye,
  History,
  Package,
  PawPrint,
  RotateCcw,
  Search,
  Trash2,
  Wallet,
  Wheat,
  XCircle,
} from "lucide-react";
import type { DeleteLogView } from "../bindings/DeleteLogView";
import type { EditLogView } from "../bindings/EditLogView";
import type { RestoreKind } from "../bindings/RestoreKind";
import type { TrashItem } from "../bindings/TrashItem";
import type { TrashKind } from "../bindings/TrashKind";
import { PageState } from "../components/Card";
import { Button, Dialog, FormActions, Input } from "../components/ui";
import { useToast } from "../components/toast";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
import { useLoad } from "../lib/use-load";
import { WorkerStamp } from "./flock-ui";

const KINDS: { key: TrashKind; label: string; one: string; empty: string; untitled: string; icon: typeof Egg }[] = [
  { key: "batches", label: "Batches", one: "Batch", empty: "batches", untitled: "Unnamed batch", icon: PawPrint },
  { key: "eggProduction", label: "Egg logs", one: "Egg log", empty: "egg logs", untitled: "Recovered egg log", icon: Egg },
  { key: "feedingLogs", label: "Feed logs", one: "Feed log", empty: "feed logs", untitled: "Recovered feed log", icon: Wheat },
  { key: "mortality", label: "Mortality", one: "Record", empty: "mortality records", untitled: "Recovered mortality record", icon: XCircle },
  { key: "expenses", label: "Expenses", one: "Expense", empty: "expenses", untitled: "Expense", icon: Wallet },
  { key: "orders", label: "Orders", one: "Order", empty: "orders", untitled: "No customer", icon: ClipboardList },
  { key: "inventory", label: "Inventory", one: "Item", empty: "inventory items", untitled: "Unnamed item", icon: Package },
];
const kindOf = (key: TrashKind) => KINDS.find((k) => k.key === key)!;

const day = (value: string) => new Date(value).toLocaleDateString("en-GB", { day: "2-digit", month: "short", year: "numeric" });
export const canRestore = (kind: TrashKind): kind is RestoreKind => kind !== "mortality";

/** Restores one record at a time, says so, and reads the page again. */
function useRestore(reload: () => Promise<void>, onChanged: () => void) {
  const toast = useToast();
  const [busy, setBusy] = useState<string | null>(null);
  const restore = async (kind: TrashKind, id: string) => {
    if (busy || !canRestore(kind)) return;
    setBusy(id);
    try {
      await api.trashRestore(kind, id);
      toast.success(`${kindOf(kind).one} restored successfully`);
      await reload();
      onChanged();
    } catch (err) {
      toast.error(errorMessage(err) || "That could not be restored. Try again.");
    } finally {
      setBusy(null);
    }
  };
  return { busy, restore };
}

function RestoreButton({ busy, disabled, onClick, label }: { busy: boolean; disabled: boolean; onClick: () => void; label: string }) {
  return (
    <Button onClick={onClick} disabled={disabled} isLoading={busy} loadingText="Restoring..." className="h-9 px-3 text-xs" aria-label={`Restore ${label}`}>
      <RotateCcw className="h-3.5 w-3.5" />
      Restore
    </Button>
  );
}

function TrashRow({ item, currency, busy, onRestore }: { item: TrashItem; currency: string; busy: string | null; onRestore: () => void }) {
  const title = item.title ?? (item.kind === "expenses" ? item.details[0] : kindOf(item.kind).untitled);
  const status = item.kind === "orders" ? item.status : null;
  const date = item.date ? `${item.kind === "batches" ? "Arrived " : ""}${day(item.date)}` : null;
  return (
    <li className="lazy-row flex items-center justify-between gap-4 rounded-lg border border-fg/10 bg-fg/5 px-4 py-3">
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-medium text-fg">{title}</p>
        <p className="text-xs text-fg/50">{[...item.details, status, date].filter(Boolean).join(" • ")}</p>
      </div>
      {item.status && item.kind !== "orders" ? (
        <span className={cn("rounded-full bg-fg/[0.04] px-2 py-0.5 text-xs font-medium", item.status === "DEAD" ? "text-neg" : item.status === "SICK" ? "text-yolk" : "text-fg")}>
          {item.status}
        </span>
      ) : null}
      {item.amount !== null ? <span className="text-sm font-medium text-fg/80">{formatCurrency(item.amount, currency)}</span> : null}
      {canRestore(item.kind) ? (
        <RestoreButton busy={busy === item.id} disabled={busy !== null} onClick={onRestore} label={title} />
      ) : (
        // As on the web: deaths should not be undone quietly.
        <span className="text-xs text-fg/60">Audit only</span>
      )}
    </li>
  );
}

export function TrashPage({ currency, onBack, onChanged }: { currency: string; onBack: () => void; onChanged: () => void }) {
  const { data, error, reload } = useLoad(api.trashList);
  const { busy, restore } = useRestore(reload, onChanged);
  const [tab, setTab] = useState<TrashKind>("batches");
  const [search, setSearch] = useState("");
  const items = data ?? [];
  const shown = items.filter(
    (i) => i.kind === tab && [i.title, ...i.details].some((text) => (text ?? "").toLowerCase().includes(search.toLowerCase())),
  );

  return (
    <div className="space-y-6 p-8">
      <button type="button" onClick={onBack} className="inline-flex items-center gap-2 text-sm font-medium text-fg/60 transition-colors hover:text-fg">
        <ArrowLeft className="h-4 w-4" />
        Back to settings
      </button>
      <div className="flex items-start justify-between">
        <div>
          <div className="mb-1 flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl border border-fg/[0.08] bg-fg/[0.04]">
              <Trash2 className="h-5 w-5 text-neg" />
            </div>
            <h1 className="text-3xl font-semibold leading-tight text-fg">Deleted records</h1>
          </div>
          <p className="text-sm text-fg-2">Restore records that were deleted. The data is kept until you restore it.</p>
        </div>
        {items.length > 0 ? (
          <p className="flex items-center gap-2 rounded-full border border-fg/[0.08] bg-fg/[0.04] px-3 py-1.5 text-xs font-medium text-neg">
            <AlertTriangle className="h-4 w-4" />
            {items.length} record{items.length === 1 ? "" : "s"} in trash
          </p>
        ) : null}
      </div>

      <div className="max-w-sm">
        <Input
          label="Search deleted records"
          type="search"
          placeholder="Search"
          leading={<Search className="h-4 w-4" strokeWidth={1.75} />}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </div>

      <div className="flex flex-wrap gap-2">
        {KINDS.map(({ key, label, icon: Icon }) => {
          const count = items.filter((i) => i.kind === key).length;
          const active = tab === key;
          return (
            <button
              key={key}
              type="button"
              aria-pressed={active}
              onClick={() => {
                setTab(key);
                setSearch("");
              }}
              className={cn(
                "flex min-h-10 items-center gap-2 rounded-lg border px-3.5 text-sm transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60",
                active ? "border-accent bg-accent font-semibold text-accent-fg" : "border-fg/[0.14] text-fg-2 hover:border-fg/25 hover:text-fg",
              )}
            >
              <Icon className="h-4 w-4" strokeWidth={1.75} />
              {label}
              {count > 0 ? (
                <span className={cn("rounded-full px-1.5 py-0.5 text-xs font-medium tabular-nums", active ? "bg-accent-fg/15" : "bg-fg/[0.06]")}>{count}</span>
              ) : null}
            </button>
          );
        })}
      </div>

      <div className="min-h-[300px] rounded-2xl border border-fg/[0.08] bg-card p-5">
        {!data ? (
          <PageState error={error} />
        ) : shown.length === 0 ? (
          <div className="flex flex-col items-center gap-3 py-16 text-center">
            <CheckCircle2 className="h-8 w-8 text-fg-3" />
            <p className="text-sm font-medium text-fg/60">No deleted {kindOf(tab).empty} found</p>
            <p className="text-xs text-fg/60">Records you delete will appear here for recovery</p>
          </div>
        ) : (
          <ul className="space-y-2.5">
            {shown.map((item) => (
              <TrashRow key={item.id} item={item} currency={currency} busy={busy} onRestore={() => restore(item.kind, item.id)} />
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- audit log

type AuditTab = "edits" | "deletes" | "recovery";
const when = (value: string) => new Date(value).toLocaleString();
const th = "px-6 py-3 text-xs font-semibold text-fg/50";
const tag = "w-fit rounded border border-fg/5 bg-fg/10 px-2 py-0.5 text-xs font-medium text-fg/70";

const readAudit = async () => {
  const [audit, trash] = await Promise.all([api.audit(), api.trashList()]);
  return { ...audit, trash };
};

export function AuditPage({ currency, onChanged }: { currency: string; onChanged: () => void }) {
  const { data, error, reload } = useLoad(readAudit);
  const { busy, restore } = useRestore(reload, onChanged);
  const [tab, setTab] = useState<AuditTab>("edits");
  const [asking, setAsking] = useState<{ kind: TrashKind; id: string } | null>(null);
  const [details, setDetails] = useState<DeleteLogView | null>(null);
  const trashCount = data?.trash.length ?? 0;

  return (
    <div className="mx-auto max-w-[1400px] space-y-6 p-8">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h1 className="text-3xl font-semibold leading-tight text-fg">Audit log</h1>
          <p className="mt-2 text-sm text-fg-2">Who changed what, and records you can restore</p>
        </div>
        <div role="tablist" aria-label="Audit log" className="flex rounded-xl border border-fg/10 bg-fg/5 p-1">
          {(
            [
              ["edits", "Edits"],
              ["deletes", "Deletions"],
              ["recovery", "Recovery"],
            ] as const
          ).map(([key, label]) => (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={tab === key}
              onClick={() => setTab(key)}
              className={cn(
                "flex items-center gap-1.5 rounded-lg px-6 py-2 text-xs font-medium transition-colors",
                tab === key ? "bg-accent font-semibold text-accent-fg shadow-sm" : "text-fg/60 hover:text-fg",
              )}
            >
              {label}
              {key === "recovery" && trashCount > 0 ? (
                <span className="rounded-full bg-neg-solid px-1.5 text-white">{trashCount > 9 ? "9+" : trashCount}</span>
              ) : null}
            </button>
          ))}
        </div>
      </div>

      {!data ? (
        <PageState error={error} />
      ) : tab === "edits" ? (
        <Section title="Resource modifications" icon={<History className="h-5 w-5 text-fg-3" />} note="Last 100 edits">
          <EditTable logs={data.edits} />
        </Section>
      ) : tab === "deletes" ? (
        <Section title="Recovery vault" icon={<Trash2 className="h-5 w-5 text-neg" />} note="Deleted records">
          <table className="w-full text-left">
            <thead>
              <tr className="bg-fg/5">
                <th className={th}>Deleted at</th>
                <th className={th}>By whom</th>
                <th className={th}>Entity & reason</th>
                <th className={th}>Data summary</th>
                <th className={`${th} text-right`}>Action</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-fg/5">
              {data.deletions.length === 0 ? <EmptyRow cols={5}>No deletion logs found.</EmptyRow> : null}
              {data.deletions.map((log) => (
                <tr key={log.id} className="transition-colors hover:bg-fg/5">
                  <td className="px-6 py-4 text-xs font-medium text-fg/90">{when(log.deletedAt)}</td>
                  <td className="px-6 py-4">
                    <WorkerStamp user={log.user} />
                  </td>
                  <td className="px-6 py-4">
                    <p className={`${tag} text-neg`}>{log.tableName}</p>
                    {log.reason ? <p className="mt-1 max-w-[220px] truncate text-xs text-fg/60" title={log.reason}>“{log.reason}”</p> : null}
                  </td>
                  <td className="px-6 py-4">
                    <div className="flex items-center gap-2">
                      <p className="max-w-[240px] truncate font-mono text-xs text-fg/60">{summary(log)}</p>
                      <button type="button" aria-label="View details" title="View details" onClick={() => setDetails(log)} className="text-fg/40 transition-colors hover:text-fg">
                        <Eye className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </td>
                  <td className="px-6 py-4 text-right">
                    {log.restore && log.recordId ? (
                      <RestoreButton
                        busy={busy === log.recordId}
                        disabled={busy !== null}
                        onClick={() => setAsking({ kind: log.restore!, id: log.recordId! })}
                        label={summary(log)}
                      />
                    ) : (
                      <span className="text-xs text-fg/50">Not in the trash</span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </Section>
      ) : (
        <Section title="Soft-deleted records" icon={<RotateCcw className="h-5 w-5 text-fg-3" />} note={`${trashCount} record${trashCount === 1 ? "" : "s"} recoverable`}>
          <div className="space-y-4 p-4">
            {trashCount === 0 ? (
              <p className="py-16 text-center text-sm text-fg/60">All records are active — nothing in the recovery queue.</p>
            ) : (
              KINDS.map(({ key, label }) => {
                const items = data.trash.filter((i) => i.kind === key);
                return items.length === 0 ? null : (
                  <div key={key}>
                    <p className="mb-2 text-xs font-medium text-fg">
                      {label} ({items.length})
                    </p>
                    <ul className="space-y-1.5">
                      {items.map((item) => (
                        <TrashRow key={item.id} item={item} currency={currency} busy={busy} onRestore={() => setAsking({ kind: item.kind, id: item.id })} />
                      ))}
                    </ul>
                  </div>
                );
              })
            )}
          </div>
        </Section>
      )}

      <Dialog
        isOpen={asking !== null}
        onOpenChange={(open) => !open && setAsking(null)}
        title={asking ? `Restore this ${kindOf(asking.kind).one.toLowerCase()}?` : ""}
        description="It will reappear in its original module."
      >
        <FormActions>
          <Button variant="outline" onClick={() => setAsking(null)}>
            Cancel
          </Button>
          <Button
            variant="accent"
            onClick={() => {
              if (asking) void restore(asking.kind, asking.id);
              setAsking(null);
            }}
          >
            Restore record
          </Button>
        </FormActions>
      </Dialog>

      <Dialog
        isOpen={details !== null}
        onOpenChange={(open) => !open && setDetails(null)}
        size="2xl"
        title="Deleted record details"
        description={details ? `Entity: ${details.tableName} | Deleted: ${when(details.deletedAt)}` : undefined}
      >
        <table className="w-full text-left text-xs text-fg/90">
          <tbody>
            {details?.fields.map((field) => (
              <tr key={field.name} className="border-b border-fg/5 last:border-0">
                <td className="px-3 py-2 font-medium text-fg/50">{fieldLabel(field.name)}</td>
                <td className="break-all px-3 py-2 font-mono">{field.value ?? <span className="text-fg/60">none</span>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Dialog>
    </div>
  );
}

/** "currentCount" and "current_count" both read "CURRENT COUNT". */
export function fieldLabel(name: string) {
  return name
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .replace(/_/g, " ")
    .toUpperCase();
}

/** The field that best names a deleted record. */
export function summary(log: Pick<DeleteLogView, "fields" | "tableName">) {
  for (const name of ["batchName", "itemName", "description", "eggsCollected", "amountConsumed", "name"]) {
    const value = log.fields.find((f) => f.name === name)?.value;
    if (value) return name === "eggsCollected" ? `${value} eggs` : name === "amountConsumed" ? `${value} bags` : value;
  }
  return log.tableName;
}

function Section({ title, icon, note, children }: { title: string; icon: ReactNode; note: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="overflow-hidden rounded-xl border border-fg/10 bg-card">
      <div className="flex items-center justify-between border-b border-fg/5 px-5 py-4">
        <h2 className="flex items-center gap-2 text-base font-semibold text-fg">
          {icon}
          {title}
        </h2>
        <p className="text-xs font-medium text-fg/40">{note}</p>
      </div>
      {children}
    </section>
  );
}

function EmptyRow({ cols, children }: { cols: number; children: ReactNode }) {
  return (
    <tr>
      <td colSpan={cols} className="px-6 py-20 text-center text-sm text-fg/60">
        {children}
      </td>
    </tr>
  );
}

function EditTable({ logs }: { logs: EditLogView[] }) {
  return (
    <table className="w-full text-left">
      <thead>
        <tr className="bg-fg/5">
          <th className={th}>Timestamp</th>
          <th className={th}>Worker</th>
          <th className={th}>Table / entity</th>
          <th className={th}>Changes</th>
        </tr>
      </thead>
      <tbody className="divide-y divide-fg/5">
        {logs.length === 0 ? <EmptyRow cols={4}>No modification logs found.</EmptyRow> : null}
        {logs.map((log, i) => (
          <tr key={log.id} className="transition-colors hover:bg-fg/5">
            <td className="px-6 py-4 text-xs font-medium text-fg/90">
              <span className="flex items-center gap-2">
                <Calendar className="h-3.5 w-3.5 text-fg/30" />
                {when(log.createdAt)}
              </span>
            </td>
            <td className="px-6 py-4">
              <WorkerStamp user={log.user} />
            </td>
            <td className="px-6 py-4">
              <p className={tag}>{log.tableName}</p>
              <p className="mt-1 font-mono text-xs font-medium text-fg">Change {i + 1}</p>
            </td>
            <td className="px-6 py-4">
              <p className="text-xs font-medium text-fg/40">
                Attribute: <span className="text-fg">{log.attributeName}</span>
              </p>
              <p className="mt-1 flex items-center gap-2 text-[11px]">
                <span className="max-w-[180px] truncate text-neg line-through">{log.oldValue || "none"}</span>
                <ArrowRight className="h-3 w-3 text-fg/20" />
                <span className="max-w-[180px] truncate font-medium text-fg">{log.newValue}</span>
              </p>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

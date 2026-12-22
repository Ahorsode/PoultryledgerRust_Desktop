// Port of poultry-pms src/app/dashboard/flocks (page, LivestockTable,
// FlockActions, flock-ui).

import { useMemo, useState } from "react";
import { BarChart3, Bird, Pencil, Plus, ShoppingCart, Skull, Trash2 } from "lucide-react";
import type { FlockView } from "../bindings/FlockView";
import type { HouseView } from "../bindings/HouseView";
import type { IsolationRoomView } from "../bindings/IsolationRoomView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import type { MortalityReason } from "../bindings/MortalityReason";
import { api, asCommandError } from "../lib/commands";
import { cn, formatCount, formatShortDate } from "../lib/format";
import { Button, DeleteConfirmationDialog, Dialog, FormActions, FormSection, Input, QUICK_ICON, quickButtonClass } from "../components/ui";
import { useToast } from "../components/toast";
import { FlockCostDialog, type NewFlock } from "./FlockCostDialog";
import { FlockForm } from "./FlockForm";
import { HealthEventForm } from "./HealthEventForm";
import { flockButtonClass } from "./flock-ui";

type SpeciesFilter = "ALL" | "POULTRY" | "CATTLE" | "PIG" | "SHEEP" | "OTHER";
type LifecycleFilter = "ACTIVE" | "INACTIVE" | "ALL";

const SPECIES_FILTERS: { key: SpeciesFilter; label: string; noun: string }[] = [
  { key: "ALL", label: "All species", noun: "livestock" },
  { key: "POULTRY", label: "Poultry", noun: "poultry" },
  { key: "CATTLE", label: "Cattle", noun: "cattle" },
  { key: "PIG", label: "Pigs", noun: "pig" },
  { key: "SHEEP", label: "Sheep and goats", noun: "sheep or goat" },
  { key: "OTHER", label: "Other", noun: "other" },
];

const panel = "rounded-xl border border-fg/[0.08] bg-card";

function segmentClass(active: boolean) {
  return cn(
    "inline-flex h-8 shrink-0 items-center gap-2 rounded-lg px-3 text-[13px] transition-colors",
    active ? "bg-accent font-semibold text-accent-fg shadow-sm" : "text-fg-2 hover:bg-fg/[0.04] hover:text-fg",
  );
}

function Segment({ active, onClick, label, count }: { active: boolean; onClick: () => void; label: string; count?: number }) {
  return (
    <button type="button" aria-pressed={active} onClick={onClick} className={segmentClass(active)}>
      {label}
      {count != null ? (
        <span className={cn("font-mono text-xs tabular-nums", active ? "text-accent-fg/80" : "text-fg-3")}>{count}</span>
      ) : null}
    </button>
  );
}

function matchesSpecies(type: string, filter: SpeciesFilter) {
  if (filter === "ALL") return true;
  if (!type) return false;
  if (filter === "POULTRY") return type.startsWith("POULTRY");
  if (filter === "CATTLE") return type === "CATTLE";
  if (filter === "PIG") return type === "PIG";
  if (filter === "SHEEP") return type === "SHEEP_GOAT";
  return type === "OTHER";
}

function HeadCount({ f }: { f: FlockView }) {
  const total = Math.max(f.alive + f.isolationCount + f.dead, 1);
  const pct = (n: number) => `${(Math.max(n, 0) / total) * 100}%`;
  const iso = Math.max(f.isolationCount, 0);
  return (
    <div className="min-w-0">
      <div className="flex items-baseline justify-between gap-3">
        <span className="text-base">
          <span className="font-mono font-semibold tabular-nums text-fg">{formatCount(f.alive)}</span>{" "}
          <span className="text-sm font-medium text-fg-3">{f.isActive ? "alive" : "final"}</span>
        </span>
        <span className="text-sm font-medium text-fg-3">
          of <span className="font-mono tabular-nums">{formatCount(f.start)}</span>
        </span>
      </div>
      <div
        role="img"
        aria-label={`${formatCount(f.alive)} alive, ${formatCount(iso)} in isolation, ${formatCount(f.dead)} dead`}
        className="mt-2 flex h-1.5 w-full gap-px overflow-hidden rounded-full bg-fg/[0.06]"
      >
        {f.alive > 0 ? <span className="h-full bg-accent" style={{ width: pct(f.alive) }} /> : null}
        {iso > 0 ? <span className="h-full bg-yolk" style={{ width: pct(iso) }} /> : null}
        {f.dead > 0 ? <span className="h-full bg-neg-solid/80" style={{ width: pct(f.dead) }} /> : null}
      </div>
      {iso > 0 || f.dead > 0 ? (
        <p className="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-sm font-medium text-fg-2">
          {iso > 0 ? (
            <span className="inline-flex items-center gap-1.5">
              <span className="h-1.5 w-1.5 rounded-full bg-yolk" />
              <span className="font-mono tabular-nums">{formatCount(iso)}</span> isolated
            </span>
          ) : null}
          {f.dead > 0 ? (
            <span className="inline-flex items-center gap-1.5">
              <span className="h-1.5 w-1.5 rounded-full bg-neg-solid" />
              <span className="font-mono tabular-nums">{formatCount(f.dead)}</span> dead
            </span>
          ) : null}
        </p>
      ) : null}
    </div>
  );
}

function StatusText({ f }: { f: FlockView }) {
  return (
    <span className="inline-flex items-center gap-2 text-[15px] font-semibold text-fg-2">
      <span className={cn("h-1.5 w-1.5 shrink-0 rounded-full", f.isActive ? "bg-accent" : "bg-fg-3")} />
      {f.statusLabel}
    </span>
  );
}

function WorkerStamp({ f }: { f: FlockView }) {
  const p = f.recordedBy;
  if (!p) return null;
  return (
    <div className="flex items-center gap-2" title={`${p.fullName} · ${p.role}`}>
      <span className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-raised text-xs font-semibold text-fg-2">
        {p.initials}
      </span>
    </div>
  );
}

/** "Add a house" from inside the flock form (RegisterBatchForm's house step). */
function QuickHouseForm({ onSaved, onCancel, first }: { onSaved: (id: string) => void; onCancel?: () => void; first?: boolean }) {
  const toast = useToast();
  const [name, setName] = useState("");
  const [capacity, setCapacity] = useState("");
  const [saving, setSaving] = useState(false);

  async function save(e: React.FormEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (saving) return;
    if (!name || !capacity) {
      toast.error("Enter the house name and how many it holds");
      return;
    }
    setSaving(true);
    try {
      const { id } = await api.houseSave({ id: null, name, capacity: parseInt(capacity, 10) || 0 });
      toast.success("House added. Now add your flock.");
      onSaved(id);
    } catch (err) {
      toast.error(asCommandError(err).message || "The house could not be added");
    } finally {
      setSaving(false);
    }
  }

  const fields = (
    <>
      <Input label="House name" placeholder="e.g. House A, Pen 1" value={name} onChange={(e) => setName(e.target.value)} disabled={saving} />
      <Input
        label="How many it holds"
        type="number"
        min="1"
        unit="birds"
        placeholder="e.g. 500"
        value={capacity}
        onChange={(e) => setCapacity(e.target.value)}
        disabled={saving}
      />
    </>
  );

  return (
    <form onSubmit={save} noValidate className="space-y-5">
      {first ? (
        <FormSection title="Add your first house" hint="Every flock lives in a house. Add one now, then add the flock.">
          {fields}
        </FormSection>
      ) : (
        fields
      )}
      <FormActions>
        {onCancel ? (
          <Button variant="outline" onClick={onCancel} disabled={saving}>
            Cancel
          </Button>
        ) : null}
        <Button type="submit" variant="accent" isLoading={saving} loadingText="Saving house">
          {first ? "Save house and continue" : "Add house"}
        </Button>
      </FormActions>
    </form>
  );
}

export default function FlocksPage({
  flocks,
  houses,
  catalog,
  reasons,
  rooms,
  canEdit,
  canManageHouses,
  currency,
  onChanged,
  onOpen,
  onSell,
  onOpenReports,
  openAddOnLoad = false,
}: {
  flocks: FlockView[];
  houses: HouseView[];
  catalog: LivestockCatalog;
  reasons: MortalityReason[];
  rooms: IsolationRoomView[];
  canEdit: boolean;
  canManageHouses: boolean;
  currency: string;
  onChanged: () => void;
  /** Opens the unit's Manage page. */
  onOpen: (id: string) => void;
  /** Opens Sales with the form on this flock. */
  onSell: (id: string) => void;
  onOpenReports: () => void;
  /** The dashboard's "Register unit". */
  openAddOnLoad?: boolean;
}) {
  const [speciesFilter, setSpeciesFilter] = useState<SpeciesFilter>("ALL");
  const [lifecycleFilter, setLifecycleFilter] = useState<LifecycleFilter>("ACTIVE");
  const [adding, setAdding] = useState(openAddOnLoad && canEdit);
  const [costing, setCosting] = useState<NewFlock | null>(null);
  const [addingHouse, setAddingHouse] = useState(false);
  const [formKey, setFormKey] = useState(0);
  const [editing, setEditing] = useState<FlockView | null>(null);
  const [losing, setLosing] = useState<FlockView | null>(null);
  const [deleting, setDeleting] = useState<FlockView | null>(null);
  const [isDeleting, setIsDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  const counts = useMemo(() => {
    const active = flocks.filter((f) => f.isActive).length;
    return { active, inactive: flocks.length - active, all: flocks.length };
  }, [flocks]);

  const filtered = flocks.filter((f) => {
    if (lifecycleFilter === "ACTIVE" && !f.isActive) return false;
    if (lifecycleFilter === "INACTIVE" && f.isActive) return false;
    return matchesSpecies(f.type, speciesFilter);
  });
  const speciesNoun = SPECIES_FILTERS.find((r) => r.key === speciesFilter)?.noun ?? "livestock";

  async function confirmDelete(reason: string) {
    if (!deleting || isDeleting) return;
    setIsDeleting(true);
    setDeleteError(null);
    try {
      await api.flockDelete(deleting.id, reason);
      setDeleting(null);
      onChanged();
    } catch (err) {
      setDeleteError(asCommandError(err).message || "Failed to delete batch");
    } finally {
      setIsDeleting(false);
    }
  }

  // Double-clicking a unit opens its Manage page, unless the click was on a
  // button, link or one of the row's pop-ups.
  const openOnDoubleClick = (id: string) => (e: React.MouseEvent<HTMLElement>) => {
    const target = e.target as HTMLElement;
    if (!e.currentTarget.contains(target)) return;
    if (target.closest('button, a, input, select, textarea, [role="dialog"]')) return;
    onOpen(id);
  };

  const rowActions = (f: FlockView) => (
    <>
      <button type="button" onClick={() => onOpen(f.id)} className={flockButtonClass("secondary", "sm", "mr-1 h-10")}>
        Manage
      </button>
      {canEdit ? (
        <>
          <button
            type="button"
            aria-label="Log mortality"
            title="Log mortality"
            onClick={() => setLosing(f)}
            className={quickButtonClass("mortality")}
          >
            <Skull {...QUICK_ICON} />
          </button>
          <button type="button" aria-label="Quick sell" title="Quick sell" onClick={() => onSell(f.id)} className={quickButtonClass("sell")}>
            <ShoppingCart {...QUICK_ICON} />
          </button>
          <button type="button" aria-label="Edit unit" title="Edit unit" onClick={() => setEditing(f)} className={quickButtonClass("edit")}>
            <Pencil {...QUICK_ICON} />
          </button>
          <button
            type="button"
            aria-label="Delete unit"
            title="Delete unit"
            onClick={() => { setDeleteError(null); setDeleting(f); }}
            className={quickButtonClass("delete")}
          >
            <Trash2 {...QUICK_ICON} />
          </button>
        </>
      ) : null}
    </>
  );

  return (
    <div className="mx-auto max-w-7xl space-y-6 px-4 py-8">
      <header className="flex flex-col gap-4 md:flex-row md:items-end md:justify-between">
        <div className="min-w-0">
          <h1 className="text-[32px] font-semibold leading-tight text-fg">Livestock</h1>
          <p className="mt-1 text-sm text-fg-2">Every batch and herd on the farm, from arrival to sale</p>
        </div>
        <div className="flex items-center gap-2">
          <Button onClick={onOpenReports}>
            <BarChart3 className="h-4 w-4 text-fg-2" strokeWidth={1.5} />
            Batch reports
          </Button>
          {canEdit && (
            <Button variant="primary" onClick={() => { setFormKey((k) => k + 1); setAdding(true); }}>
              <Plus className="h-4 w-4" strokeWidth={1.5} />
              Add unit
            </Button>
          )}
        </div>
      </header>

      <div className="space-y-4">
        <div className="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
          <div role="group" aria-label="Lifecycle" className={cn("flex w-fit gap-1 p-1", panel)}>
            <Segment active={lifecycleFilter === "ACTIVE"} onClick={() => setLifecycleFilter("ACTIVE")} label="Active" count={counts.active} />
            <Segment active={lifecycleFilter === "INACTIVE"} onClick={() => setLifecycleFilter("INACTIVE")} label="Inactive" count={counts.inactive} />
            <Segment active={lifecycleFilter === "ALL"} onClick={() => setLifecycleFilter("ALL")} label="All units" count={counts.all} />
          </div>
          <div role="group" aria-label="Species" className={cn("flex w-fit flex-wrap gap-1 p-1", panel)}>
            {SPECIES_FILTERS.map((row) => (
              <Segment key={row.key} active={speciesFilter === row.key} onClick={() => setSpeciesFilter(row.key)} label={row.label} />
            ))}
          </div>
        </div>

        {filtered.length > 0 ? (
          <div className={cn(panel, "overflow-x-auto")}>
            <table className="min-w-full">
              <thead>
                <tr className="border-b border-fg/[0.08] text-left text-sm text-fg-3">
                  <th scope="col" className="h-11 px-4 font-semibold">Unit</th>
                  <th scope="col" className="h-11 px-4 font-semibold">Type and breed</th>
                  <th scope="col" className="h-11 px-4 font-semibold">Head count</th>
                  <th scope="col" className="h-11 px-4 font-semibold">Arrived</th>
                  <th scope="col" className="h-11 px-4 font-semibold">Status</th>
                  <th scope="col" className="h-11 px-4 text-right font-semibold">
                    <span className="sr-only">Actions</span>
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-fg/[0.06]">
                {filtered.map((f, index) => (
                  <tr
                    key={f.id}
                    onDoubleClick={openOnDoubleClick(f.id)}
                    title="Double-click to manage"
                    className="cursor-pointer select-none transition-colors hover:bg-fg/[0.04]"
                  >
                    <td className="max-w-[220px] px-4 py-4 align-top">
                      <p className="truncate text-base font-semibold text-fg">{f.batchName || `Unit ${index + 1}`}</p>
                      <p className="mt-0.5 truncate text-sm font-medium text-fg-3">{f.houseName || "No house assigned"}</p>
                    </td>
                    <td className="whitespace-nowrap px-4 py-4 align-top">
                      <p className="text-base font-semibold text-fg">{f.typeLabel}</p>
                      <p className="mt-0.5 text-sm font-medium text-fg-3">{f.breedLabel}</p>
                    </td>
                    <td className="w-56 min-w-48 px-4 py-4 align-top">
                      <HeadCount f={f} />
                    </td>
                    <td className="whitespace-nowrap px-4 py-4 align-top font-mono text-[15px] font-semibold tabular-nums text-fg-2">
                      {formatShortDate(f.arrivalDate)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-4 align-top">
                      <StatusText f={f} />
                    </td>
                    <td className="whitespace-nowrap px-4 py-3 align-top">
                      <div className="flex items-center justify-end gap-2">
                        <WorkerStamp f={f} />
                        {rowActions(f)}
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <div className={cn(panel, "px-6 py-16 text-center")}>
            <Bird className="mx-auto h-6 w-6 text-fg-3" strokeWidth={1.5} />
            <p className="mt-4 text-[15px] font-medium text-fg">
              {lifecycleFilter === "INACTIVE"
                ? "No inactive or closed units"
                : lifecycleFilter === "ACTIVE"
                  ? "No active units"
                  : `No ${speciesNoun} units`}
            </p>
            <p className="mx-auto mt-1 max-w-sm text-[13px] text-fg-2">
              {lifecycleFilter === "INACTIVE"
                ? "Mark a batch as Completed (decommissioned) in Edit to move it here"
                : "Add a unit to start tracking its head count, feed and performance"}
            </p>
          </div>
        )}
      </div>

      <Dialog isOpen={adding} onOpenChange={setAdding} title="Add a flock">
        {houses.length === 0 ? (
          canManageHouses ? (
            <QuickHouseForm first onSaved={() => onChanged()} />
          ) : (
            <p className="text-sm text-fg-2">Ask the farm owner or a manager to add a house first.</p>
          )
        ) : (
          <FlockForm
            key={formKey}
            mode="create"
            houses={houses}
            catalog={catalog}
            onDone={() => { setAdding(false); onChanged(); }}
            onCreated={setCosting}
            onCreateHouse={canManageHouses ? () => setAddingHouse(true) : undefined}
          />
        )}
      </Dialog>

      {costing ? (
        <FlockCostDialog
          key={costing.id}
          flock={costing}
          currency={currency}
          onClose={() => setCosting(null)}
          onSaved={() => { setCosting(null); onChanged(); }}
        />
      ) : null}

      <Dialog
        isOpen={addingHouse}
        onOpenChange={setAddingHouse}
        title="Add a house"
        description="A place on your farm where this flock will live."
      >
        <QuickHouseForm onSaved={() => { setAddingHouse(false); onChanged(); }} onCancel={() => setAddingHouse(false)} />
      </Dialog>

      <Dialog isOpen={Boolean(editing)} onOpenChange={(open) => !open && setEditing(null)} title="Edit unit">
        {editing ? (
          <FlockForm
            key={editing.id}
            mode="edit"
            batch={editing}
            houses={houses}
            catalog={catalog}
            onDone={() => { setEditing(null); onChanged(); }}
          />
        ) : null}
      </Dialog>

      <Dialog isOpen={Boolean(losing)} onOpenChange={(open) => !open && setLosing(null)} title="Log mortality" description={losing?.batchName}>
        {losing ? (
          <HealthEventForm
            batch={losing}
            catalog={catalog}
            reasons={reasons}
            rooms={rooms}
            onRoomAdded={onChanged}
            onDone={() => { setLosing(null); onChanged(); }}
          />
        ) : null}
      </Dialog>

      <DeleteConfirmationDialog
        isOpen={Boolean(deleting)}
        onClose={() => setDeleting(null)}
        onConfirm={confirmDelete}
        itemName={deleting?.batchName || "Selected livestock unit"}
        isLoading={isDeleting}
        serverError={deleteError}
      />
    </div>
  );
}

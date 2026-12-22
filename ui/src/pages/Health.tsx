// Port of poultry-pms src/app/dashboard/health (page.tsx and
// HealthScheduleManager.tsx): plan vaccines and medicines for active flocks,
// several at once, and track each schedule's status.

import { useDeferredValue, useEffect, useMemo, useState } from "react";
import { CalendarClock, CheckCircle2, Circle, Boxes, ListPlus, Loader2, Pill, Syringe, Trash2, XCircle } from "lucide-react";
import type { FlockView } from "../bindings/FlockView";
import type { HealthData } from "../bindings/HealthData";
import type { HealthItemView } from "../bindings/HealthItemView";
import type { HealthScheduleInput } from "../bindings/HealthScheduleInput";
import type { ScheduleView } from "../bindings/ScheduleView";
import { api, errorMessage } from "../lib/commands";
import { cn, formatDate } from "../lib/format";
import {
  Button,
  FormActions,
  FormError,
  FormNote,
  FormRow,
  FormSection,
  Input,
  QUICK_ICON,
  Segmented,
  Select,
  fieldStyles,
  quickButtonClass,
} from "../components/ui";

type ScheduleType = "VACCINATION" | "MEDICATION";
type UsageType = "ONE_TIME" | "QUANTITY";

const CUSTOM = "__custom__";

const STATUS_OPTIONS = [
  { label: "Pending", value: "PENDING" },
  { label: "Done", value: "COMPLETED" },
  { label: "Cancelled", value: "CANCELLED" },
];

const UNIT_OPTIONS = ["dose", "doses", "ml", "L", "bottle", "vial", "sachet", "tablet", "capsule", "g", "kg", "bag", "unit"].map(
  (u) => ({ label: u, value: u }),
);

// A row the user has staged but not saved yet.
type DraftEntry = HealthScheduleInput & { _key: string; batchLabel: string };

/** The web uses the UTC date here (`toISOString`). */
function todayInputValue() {
  return new Date().toISOString().split("T")[0];
}

function normalizeUsage(value?: string | null): UsageType {
  return value === "ONE_TIME" || value === "QUANTITY" ? value : "QUANTITY";
}

export function pendingCount(data: HealthData): number {
  const { vaccinations, medications } = data.schedules;
  return vaccinations.filter((v) => v.status === "PENDING").length + medications.filter((m) => m.status === "PENDING").length;
}

export default function HealthPage({
  data,
  flocks,
  canEdit,
  onChanged,
}: {
  data: HealthData;
  flocks: FlockView[];
  canEdit: boolean;
  onChanged: () => void;
}) {
  return (
    <div className="mx-auto max-w-7xl space-y-6 p-5">
      <div className="flex flex-col items-start justify-between gap-4 rounded-xl border border-fg/[0.08] bg-page p-6 sm:flex-row sm:items-center">
        <div>
          <h1 className="text-3xl font-semibold leading-tight text-fg">Vaccination and medication</h1>
          <p className="mt-2 text-sm text-fg-2">Plan and track vaccine and medication schedules across your active batches</p>
        </div>
        <div className="rounded-xl border border-fg/[0.08] bg-card px-5 py-3 text-center">
          <p className="text-xs font-medium text-fg">Pending</p>
          <p className="text-3xl font-medium text-fg">{pendingCount(data)}</p>
        </div>
      </div>
      <HealthScheduleManager
        vaccinations={data.schedules.vaccinations}
        medications={data.schedules.medications}
        activeBatches={flocks.filter((b) => b.status === "active")}
        vaccineInventory={data.inventory.vaccine}
        medicineInventory={data.inventory.medicine}
        canEdit={canEdit}
        onChanged={onChanged}
      />
    </div>
  );
}

export function HealthScheduleManager({
  vaccinations,
  medications,
  activeBatches,
  vaccineInventory,
  medicineInventory,
  canEdit,
  onChanged,
}: {
  vaccinations: ScheduleView[];
  medications: ScheduleView[];
  activeBatches: FlockView[];
  vaccineInventory: HealthItemView[];
  medicineInventory: HealthItemView[];
  canEdit: boolean;
  onChanged: () => void;
}) {
  const [isPending, setIsPending] = useState(false);
  const [isSavingItem, setIsSavingItem] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);
  const [pendingInventorySelection, setPendingInventorySelection] = useState<string | null>(null);

  const [type, setType] = useState<ScheduleType>("VACCINATION");
  const [batchId, setBatchId] = useState("");
  const [namePreset, setNamePreset] = useState("");
  const [customName, setCustomName] = useState("");
  const [newUsageType, setNewUsageType] = useState<UsageType>("ONE_TIME");
  const [quantity, setQuantity] = useState("");
  const [unit, setUnit] = useState("dose");
  const [scheduledDate, setScheduledDate] = useState(todayInputValue());
  const [status, setStatus] = useState("PENDING");
  const [notes, setNotes] = useState("");
  const [drafts, setDrafts] = useState<DraftEntry[]>([]);

  const isVaccine = type === "VACCINATION";
  const inventory = isVaccine ? vaccineInventory : medicineInventory;
  const inventoryNameSet = useMemo(() => new Set(inventory.map((i) => i.itemName.toLowerCase())), [inventory]);

  const batchOptions = useMemo(
    () => [
      { label: "Select a batch…", value: "" },
      ...activeBatches.map((b, i) => ({
        label: `${b.batchName || `Unit ${i + 1}`}${b.typeLabel ? ` · ${b.typeLabel}` : ""}`,
        value: b.id,
      })),
    ],
    [activeBatches],
  );

  const nameOptions = useMemo(
    () => [
      { label: "Select from inventory…", value: "" },
      ...inventory.map((m) => ({
        label: Number(m.stockLevel) > 0 ? `${m.itemName} — ${Number(m.stockLevel)} ${m.unit} in stock` : `${m.itemName} — out of stock`,
        value: m.itemName,
      })),
      { label: "+ Add new (type your own)", value: CUSTOM },
    ],
    [inventory],
  );

  const isAddingNew = namePreset === CUSTOM;
  const resolvedName = isAddingNew ? customName.trim() : namePreset;
  const selectedItem = isAddingNew ? undefined : inventory.find((i) => i.itemName === namePreset);
  const isNewItem = isAddingNew && !!resolvedName && !inventoryNameSet.has(resolvedName.toLowerCase());
  const effectiveUsageType: UsageType = isAddingNew ? newUsageType : normalizeUsage(selectedItem?.usageType);
  const showQuantity = effectiveUsageType === "QUANTITY";
  const batchLabel = batchOptions.find((o) => o.value === batchId)?.label ?? "Unknown batch";

  const quantityOk = !showQuantity || Number(quantity) > 0;
  const currentEntryValid = !!batchId && !!resolvedName && !!scheduledDate && quantityOk;
  const totalToSave = drafts.length + (currentEntryValid ? 1 : 0);
  const canSave = canEdit && totalToSave > 0 && !isPending && !isSavingItem;
  const canSaveToInventory = canEdit && isAddingNew && !!resolvedName && isNewItem && quantityOk && !isPending && !isSavingItem;

  useEffect(() => {
    if (!pendingInventorySelection) return;
    const match = inventory.find((item) => item.itemName.toLowerCase() === pendingInventorySelection.toLowerCase());
    if (!match) return;
    setNamePreset(match.itemName);
    setCustomName("");
    setPendingInventorySelection(null);
  }, [inventory, pendingInventorySelection]);

  function switchType(next: ScheduleType) {
    setType(next);
    setNamePreset("");
    setCustomName("");
    setNewUsageType("ONE_TIME");
    setQuantity("");
    setUnit("dose");
  }

  function handleNameChange(value: string) {
    setNamePreset(value);
    setQuantity("");
    if (value === CUSTOM) {
      setNewUsageType("ONE_TIME");
      setUnit("dose");
      return;
    }
    const match = inventory.find((i) => i.itemName === value);
    if (match?.unit) setUnit(match.unit);
  }

  function clearItemFields() {
    setNamePreset("");
    setCustomName("");
    setNewUsageType("ONE_TIME");
    setQuantity("");
    setUnit("dose");
    setNotes("");
  }

  function buildCurrentEntry(): DraftEntry | null {
    if (!currentEntryValid) return null;
    return {
      _key: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      type,
      batchId,
      batchLabel,
      name: resolvedName,
      isNewItem,
      scheduledDate,
      status,
      usageType: effectiveUsageType,
      quantity: showQuantity ? String(Number(quantity)) : "1",
      unit: showQuantity ? unit || selectedItem?.unit || "unit" : selectedItem?.unit || "dose",
      notes: notes.trim() || null,
    };
  }

  function handleAddToList() {
    setError(null);
    setSuccessMsg(null);
    const entry = buildCurrentEntry();
    if (!entry) {
      setError("Fill in the batch, name, date and quantity first.");
      return;
    }
    setDrafts((prev) => [...prev, entry]);
    clearItemFields();
  }

  async function handleSaveToInventory() {
    if (!canSaveToInventory) return;
    setError(null);
    setSuccessMsg(null);
    setIsSavingItem(true);
    try {
      const result = await api.healthItemRegister({
        type,
        name: resolvedName,
        usageType: effectiveUsageType,
        quantity: showQuantity ? String(Number(quantity)) : null,
        unit: unit || selectedItem?.unit || "dose",
      });
      setSuccessMsg(result.message || `"${resolvedName}" saved to inventory.`);
      setPendingInventorySelection(result.itemName || resolvedName);
      onChanged();
    } catch (err) {
      setError(errorMessage(err) || "Failed to add item to inventory");
    } finally {
      setIsSavingItem(false);
    }
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!canSave) return;
    setError(null);
    setSuccessMsg(null);
    const all = [...drafts];
    const current = buildCurrentEntry();
    if (current) all.push(current);
    if (all.length === 0) {
      setError("Add at least one vaccine or medication.");
      return;
    }
    const payload: HealthScheduleInput[] = all.map(({ _key, batchLabel: _label, ...d }) => d);
    setIsPending(true);
    try {
      await api.healthSchedulesCreate(payload);
      setDrafts([]);
      setBatchId("");
      clearItemFields();
      setScheduledDate(todayInputValue());
      setStatus("PENDING");
      onChanged();
    } catch (err) {
      setError(errorMessage(err) || "Failed to save schedules");
    } finally {
      setIsPending(false);
    }
  }

  async function run(action: () => Promise<unknown>, fallback: string) {
    setError(null);
    setIsPending(true);
    try {
      await action();
      onChanged();
    } catch (err) {
      setError(errorMessage(err) || fallback);
    } finally {
      setIsPending(false);
    }
  }

  const handleStatusChange = (kind: ScheduleType, id: string, next: string) =>
    run(() => api.healthScheduleStatus(kind, id, next), "Failed to update status");
  const handleDelete = (kind: ScheduleType, id: string) => run(() => api.healthScheduleDelete(kind, id), "Failed to delete schedule");

  return (
    <div className="space-y-6">
      {canEdit ? (
        <div className="rounded-lg border border-fg/[0.08] bg-card p-5">
          <h3 className="mb-5 text-lg font-semibold leading-6 text-fg">New health schedule</h3>
          <form onSubmit={handleSubmit} className="space-y-6">
            <Segmented
              label="What are you scheduling"
              value={type}
              onChange={switchType}
              options={[
                { value: "VACCINATION", label: "Vaccine", icon: <Syringe className="h-4 w-4" strokeWidth={1.75} /> },
                { value: "MEDICATION", label: "Medicine", icon: <Pill className="h-4 w-4" strokeWidth={1.75} /> },
              ]}
            />

            <FormSection title={isVaccine ? "Which vaccine, for which flock" : "Which medicine, for which flock"}>
              <FormRow>
                <Select label="Flock" options={batchOptions} value={batchId} onChange={(e) => setBatchId(e.target.value)} />
                <Select
                  label={isVaccine ? "Vaccine" : "Medicine"}
                  options={nameOptions}
                  value={namePreset}
                  onChange={(e) => handleNameChange(e.target.value)}
                  hint={
                    !isAddingNew && selectedItem
                      ? showQuantity
                        ? `Measured in ${selectedItem.unit} each time it is used.`
                        : "Used once, with no amount to measure."
                      : inventory.length > 0
                        ? "These come from your stock."
                        : `No ${isVaccine ? "vaccine" : "medicine"} in stock yet. Choose "Add new".`
                  }
                />
              </FormRow>

              {isAddingNew && (
                <>
                  <Input
                    label={isVaccine ? "Name of the new vaccine" : "Name of the new medicine"}
                    placeholder={isVaccine ? "e.g. Newcastle Lasota" : "e.g. Florfenicol"}
                    value={customName}
                    onChange={(e) => setCustomName(e.target.value)}
                    autoFocus
                  />
                  <Segmented
                    label="How is it used"
                    hint="Set once for this new item."
                    value={newUsageType}
                    onChange={setNewUsageType}
                    options={[
                      { value: "ONE_TIME", label: "Used once" },
                      { value: "QUANTITY", label: "Measured amount" },
                    ]}
                  />
                </>
              )}

              {isAddingNew && resolvedName && (
                <div className="space-y-1.5">
                  <Button
                    variant="outline"
                    onClick={handleSaveToInventory}
                    disabled={!canSaveToInventory}
                    isLoading={isSavingItem}
                    loadingText="Saving"
                    className="w-full sm:w-auto"
                  >
                    <Boxes className="h-4 w-4 shrink-0 text-fg-2" strokeWidth={1.75} />
                    <span className="truncate">Save “{resolvedName}” to stock</span>
                  </Button>
                  <p className={fieldStyles.hint}>
                    Save it to stock and pick it from the list, or choose a flock and add the schedule to save both together.
                  </p>
                </div>
              )}
            </FormSection>

            {showQuantity && (
              <FormSection title="How much">
                <FormRow>
                  <Input
                    label="Amount"
                    type="number"
                    min="0"
                    step="any"
                    placeholder="e.g. 250"
                    value={quantity}
                    onChange={(e) => {
                      const v = e.target.value;
                      if (v === "" || Number(v) >= 0) setQuantity(v);
                    }}
                  />
                  {isAddingNew ? (
                    <Select label="Measured in" options={UNIT_OPTIONS} value={unit} onChange={(e) => setUnit(e.target.value)} />
                  ) : (
                    <Input label="Measured in" value={selectedItem?.unit || unit} disabled />
                  )}
                </FormRow>
              </FormSection>
            )}

            <FormSection title="When">
              <FormRow>
                <Input label="Date" type="date" value={scheduledDate} onChange={(e) => setScheduledDate(e.target.value)} />
                <Segmented label="Status" value={status} onChange={setStatus} options={STATUS_OPTIONS} />
              </FormRow>
              <Input
                label="Notes"
                optional
                placeholder="e.g. In drinking water, 1 ml per bird"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
              />
            </FormSection>

            {drafts.length > 0 && (
              <FormSection title="Ready to save" aside={<span className="tabular-nums">{drafts.length}</span>}>
                <ul className="divide-y divide-fg/[0.06] rounded-xl border border-fg/[0.08] bg-tile">
                  {drafts.map((d) => (
                    <li key={d._key} className="flex min-h-12 items-center gap-2.5 py-1 pl-3.5 pr-1 text-sm">
                      {d.type === "VACCINATION" ? (
                        <Syringe className="h-4 w-4 shrink-0 text-fg-3" strokeWidth={1.5} />
                      ) : (
                        <Pill className="h-4 w-4 shrink-0 text-fg-3" strokeWidth={1.5} />
                      )}
                      <span className="min-w-0 flex-1">
                        <span className="block truncate font-medium text-fg">
                          {d.name}
                          {d.isNewItem ? <span className="font-normal text-fg-3"> (new)</span> : null}
                        </span>
                        <span className="block truncate text-[13px] text-fg-3">
                          {d.batchLabel} · {d.usageType === "QUANTITY" ? `${d.quantity} ${d.unit}` : "Used once"}
                        </span>
                      </span>
                      <button
                        type="button"
                        onClick={() => setDrafts((prev) => prev.filter((x) => x._key !== d._key))}
                        className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg text-fg-3 transition-colors duration-150 hover:bg-neg-solid/10 hover:text-neg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
                        aria-label={`Remove ${d.name}`}
                      >
                        <Trash2 className="h-4 w-4" strokeWidth={1.5} />
                      </button>
                    </li>
                  ))}
                </ul>
              </FormSection>
            )}

            <FormError>{error}</FormError>
            {successMsg ? <FormNote tone="success">{successMsg}</FormNote> : null}

            <FormActions>
              <Button variant="outline" onClick={handleAddToList} disabled={!currentEntryValid || isPending}>
                <ListPlus className="h-4 w-4 text-fg-2" strokeWidth={1.75} /> Add another
              </Button>
              <Button type="submit" variant="accent" isLoading={isPending} loadingText="Saving" disabled={!canSave}>
                {totalToSave > 1 ? `Save ${totalToSave} schedules` : "Add schedule"}
              </Button>
            </FormActions>
          </form>
        </div>
      ) : (
        <div className="rounded-lg border border-dashed border-fg/[0.08] bg-card/50 p-5 text-center text-sm text-fg-3">
          You have read-only access to health schedules.
        </div>
      )}

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <ScheduleList
          title="Vaccination schedule"
          icon={<Syringe className="h-4 w-4 text-fg-3" />}
          accent="amber"
          type="VACCINATION"
          records={vaccinations}
          canEdit={canEdit}
          isPending={isPending}
          onStatusChange={handleStatusChange}
          onDelete={handleDelete}
        />
        <ScheduleList
          title="Medication schedule"
          icon={<Pill className="h-4 w-4 text-fg-2" />}
          accent="sky"
          type="MEDICATION"
          records={medications}
          canEdit={canEdit}
          isPending={isPending}
          onStatusChange={handleStatusChange}
          onDelete={handleDelete}
        />
      </div>
    </div>
  );
}

export function usageLabel(rec: Pick<ScheduleView, "quantity" | "usageType" | "unit">): string | null {
  const qty = rec.quantity != null ? Number(rec.quantity) : null;
  if (rec.usageType === "QUANTITY" && qty && qty > 0) return `${qty} ${rec.unit || "units"}`;
  if (rec.usageType === "ONE_TIME") return "One-time";
  return null;
}

function ScheduleList({
  title,
  icon,
  accent,
  type,
  records,
  canEdit,
  isPending,
  onStatusChange,
  onDelete,
}: {
  title: string;
  icon: React.ReactNode;
  accent: "amber" | "sky";
  type: ScheduleType;
  records: ScheduleView[];
  canEdit: boolean;
  isPending: boolean;
  onStatusChange: (t: ScheduleType, id: string, status: string) => void;
  onDelete: (t: ScheduleType, id: string) => void;
}) {
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  // The first screenful at once, the rest right after: a farm can have thousands.
  const drawn = useDeferredValue(records.length, 40);

  return (
    <section className="overflow-hidden rounded-xl border border-fg/[0.08] bg-card" aria-label={title}>
      <div className={cn("flex items-center gap-2 border-b border-fg/[0.08] px-5 py-4", accent === "amber" ? "bg-fg/[0.04]" : "bg-fg/[0.06]")}>
        {icon}
        <h3 className="text-sm font-medium text-fg">{title}</h3>
        <span className="ml-auto text-xs font-medium text-fg/40">{records.length}</span>
      </div>

      {records.length === 0 ? (
        <div className="py-16 text-center text-sm text-fg/50">
          No {accent === "amber" ? "vaccinations" : "medications"} scheduled yet.
        </div>
      ) : (
        <div className="divide-y divide-fg/[0.06]">
          {records.slice(0, drawn).map((rec) => {
            const date = new Date(rec.scheduledDate);
            const isPast = date < today;
            const isDone = rec.status === "COMPLETED";
            const isCancelled = rec.status === "CANCELLED";
            const usage = usageLabel(rec);
            return (
              <div key={rec.id} className="lazy-row flex items-center gap-3 px-5 py-3 transition-colors hover:bg-fg/[0.03]">
                {isDone ? (
                  <CheckCircle2 className="h-4 w-4 flex-shrink-0 text-fg-3" />
                ) : isCancelled ? (
                  <XCircle className="h-4 w-4 flex-shrink-0 text-fg-3" />
                ) : (
                  <Circle className={cn("h-4 w-4 flex-shrink-0", isPast ? "text-neg" : accent === "amber" ? "text-yolk" : "text-fg-2")} />
                )}
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <p className={cn("truncate text-sm font-medium", isCancelled ? "text-fg-3 line-through" : "text-fg")}>{rec.name || "—"}</p>
                    {usage && (
                      <span className="flex-shrink-0 rounded border border-fg/10 bg-fg/10 px-1.5 py-0.5 text-xs font-medium text-fg/60">
                        {usage}
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 flex items-center gap-2 text-xs text-fg/60">
                    <span className="truncate font-medium">{rec.batchName || "Unknown batch"}</span>
                    <span className="text-fg/20">·</span>
                    <span className="flex items-center gap-1">
                      <CalendarClock className="h-3 w-3" />
                      {formatDate(date)}
                    </span>
                    {isPast && !isDone && !isCancelled && <span className="font-medium text-neg">· Overdue</span>}
                  </div>
                  {rec.notes && <p className="mt-1 truncate text-xs text-fg/40">{rec.notes}</p>}
                </div>
                {canEdit ? (
                  <div className="flex flex-shrink-0 items-center gap-2">
                    <select
                      value={rec.status}
                      disabled={isPending}
                      onChange={(e) => onStatusChange(type, rec.id, e.target.value)}
                      aria-label="Status"
                      className="h-10 cursor-pointer rounded-lg border border-fg/[0.14] bg-page px-2.5 text-sm text-fg focus:outline-none focus-visible:ring-2 focus-visible:ring-accent/60 disabled:opacity-50"
                    >
                      {STATUS_OPTIONS.map((o) => (
                        <option key={o.value} value={o.value} className="bg-card">
                          {o.label}
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      disabled={isPending}
                      onClick={() => onDelete(type, rec.id)}
                      className={quickButtonClass("delete")}
                      aria-label="Delete schedule"
                      title="Delete"
                    >
                      {isPending ? <Loader2 className="h-5 w-5 animate-spin" /> : <Trash2 {...QUICK_ICON} />}
                    </button>
                  </div>
                ) : (
                  <span
                    className={cn(
                      "flex-shrink-0 rounded border px-2 py-1 text-xs font-medium",
                      isDone
                        ? "border-fg/[0.08] bg-fg/[0.04] text-fg"
                        : isCancelled
                          ? "border-fg/[0.08] bg-gray-500/10 text-fg-3"
                          : "border-fg/[0.08] bg-fg/[0.04] text-yolk",
                    )}
                  >
                    {rec.status}
                  </span>
                )}
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}

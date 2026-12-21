// Port of poultry-pms src/app/dashboard/flocks/[id]/FlockHealthSchedule.tsx:
// the flock page's own vaccine and medicine schedule, with no flock picker.

import { useEffect, useMemo, useState } from "react";
import { Boxes, CheckCircle2, Circle, ListPlus, Loader2, Pill, Plus, Syringe, Trash2, XCircle } from "lucide-react";
import type { ElementType, FormEvent } from "react";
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
  FormSection,
  Input,
  QUICK_ICON,
  Segmented,
  Select,
  fieldStyles,
  quickButtonClass,
} from "../components/ui";
import { Panel, PanelHeader, iconButtonClass, tone } from "./flock-ui";
import { usageLabel } from "./Health";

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

type DraftEntry = HealthScheduleInput & { _key: string };

function todayInputValue() {
  return new Date().toISOString().split("T")[0];
}

function normalizeUsage(value?: string | null): UsageType {
  return value === "ONE_TIME" || value === "QUANTITY" ? value : "QUANTITY";
}

export function FlockHealthSchedule({
  batchId,
  vaccinations,
  medications,
  vaccineInventory,
  medicineInventory,
  canEdit,
  onChanged,
}: {
  batchId: string;
  vaccinations: ScheduleView[];
  medications: ScheduleView[];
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
  const [showForm, setShowForm] = useState(false);

  const [type, setType] = useState<ScheduleType>("VACCINATION");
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

  const nameOptions = useMemo(
    () => [
      { label: "Select from inventory", value: "" },
      ...inventory.map((m) => ({
        label: Number(m.stockLevel) > 0 ? `${m.itemName} — ${Number(m.stockLevel)} ${m.unit} in stock` : `${m.itemName} — out of stock`,
        value: m.itemName,
      })),
      { label: "Add new (type your own)", value: CUSTOM },
    ],
    [inventory],
  );

  const isAddingNew = namePreset === CUSTOM;
  const resolvedName = isAddingNew ? customName.trim() : namePreset;
  const selectedItem = isAddingNew ? undefined : inventory.find((i) => i.itemName === namePreset);
  const isNewItem = isAddingNew && !!resolvedName && !inventoryNameSet.has(resolvedName.toLowerCase());
  const effectiveUsageType: UsageType = isAddingNew ? newUsageType : normalizeUsage(selectedItem?.usageType);
  const showQuantity = effectiveUsageType === "QUANTITY";
  const quantityOk = !showQuantity || Number(quantity) > 0;
  const currentEntryValid = !!resolvedName && !!scheduledDate && quantityOk;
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
    const entry = buildCurrentEntry();
    if (!entry) {
      setError("Fill in the name, date and quantity first");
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
      setSuccessMsg(result.message || `"${resolvedName}" saved to inventory`);
      setPendingInventorySelection(result.itemName || resolvedName);
      onChanged();
    } catch (err) {
      setError(errorMessage(err) || "Failed to add item to inventory");
    } finally {
      setIsSavingItem(false);
    }
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!canSave) return;
    setError(null);
    setSuccessMsg(null);
    const all = [...drafts];
    const current = buildCurrentEntry();
    if (current) all.push(current);
    if (all.length === 0) {
      setError("Add at least one vaccine or medication");
      return;
    }
    const payload: HealthScheduleInput[] = all.map(({ _key, ...d }) => d);
    setIsPending(true);
    try {
      await api.healthSchedulesCreate(payload);
      setDrafts([]);
      clearItemFields();
      setScheduledDate(todayInputValue());
      setStatus("PENDING");
      setShowForm(false);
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
    <Panel label="Health schedule">
      <PanelHeader
        title="Health schedule"
        right={
          canEdit ? (
            <button
              type="button"
              onClick={() => setShowForm((v) => !v)}
              disabled={isPending}
              aria-expanded={showForm}
              className={iconButtonClass("default", "border border-fg/[0.08] bg-raised")}
              aria-label="Add health schedule"
            >
              <Plus className="h-4 w-4" strokeWidth={1.5} />
            </button>
          ) : null
        }
      />

      <div className="space-y-4 p-4">
        {showForm && canEdit ? (
          <form onSubmit={handleSubmit} className="space-y-6 rounded-xl border border-fg/[0.08] bg-tile p-4">
            <Segmented
              label="What are you scheduling"
              value={type}
              onChange={switchType}
              options={[
                { value: "VACCINATION", label: "Vaccine", icon: <Syringe className="h-4 w-4" strokeWidth={1.75} /> },
                { value: "MEDICATION", label: "Medicine", icon: <Pill className="h-4 w-4" strokeWidth={1.75} /> },
              ]}
            />

            <FormSection title={isVaccine ? "Which vaccine" : "Which medicine"}>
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

              {isAddingNew ? (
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
                    value={newUsageType}
                    onChange={setNewUsageType}
                    options={[
                      { value: "ONE_TIME", label: "Used once" },
                      { value: "QUANTITY", label: "Measured amount" },
                    ]}
                  />
                </>
              ) : null}

              {isAddingNew && resolvedName ? (
                <div className="space-y-1.5">
                  <Button
                    variant="outline"
                    onClick={handleSaveToInventory}
                    disabled={!canSaveToInventory}
                    isLoading={isSavingItem}
                    loadingText="Saving"
                    className="w-full"
                  >
                    <Boxes className="h-4 w-4 shrink-0 text-fg-2" strokeWidth={1.75} />
                    <span className="truncate">Save “{resolvedName}” to stock</span>
                  </Button>
                  <p className={fieldStyles.hint}>
                    Save it to stock and pick it from the list, or just add the schedule and both are saved together.
                  </p>
                </div>
              ) : null}
            </FormSection>

            {showQuantity ? (
              <FormSection title="How much">
                <div className="grid grid-cols-2 gap-4">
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
                </div>
              </FormSection>
            ) : null}

            <FormSection title="When">
              <Input label="Date" type="date" value={scheduledDate} onChange={(e) => setScheduledDate(e.target.value)} />
              <Segmented label="Status" value={status} onChange={setStatus} options={STATUS_OPTIONS} />
              <Input
                label="Notes"
                optional
                placeholder="e.g. In drinking water, 1 ml per bird"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
              />
            </FormSection>

            {drafts.length > 0 ? (
              <FormSection title="Ready to save" aside={<span className="tabular-nums">{drafts.length}</span>}>
                <ul className="divide-y divide-fg/[0.06] rounded-xl border border-fg/[0.08] bg-card">
                  {drafts.map((d) => (
                    <li key={d._key} className="flex min-h-12 items-center gap-2.5 py-1 pl-3.5 pr-1 text-sm">
                      {d.type === "VACCINATION" ? (
                        <Syringe className={cn("h-4 w-4 shrink-0", tone.muted)} strokeWidth={1.5} />
                      ) : (
                        <Pill className={cn("h-4 w-4 shrink-0", tone.muted)} strokeWidth={1.5} />
                      )}
                      <span className={cn("min-w-0 truncate font-medium", tone.text)}>{d.name}</span>
                      <span className={cn("shrink-0 text-[13px] tabular-nums", tone.muted)}>
                        {d.usageType === "QUANTITY" ? `${d.quantity} ${d.unit}` : "Used once"}
                      </span>
                      <button
                        type="button"
                        onClick={() => setDrafts((prev) => prev.filter((x) => x._key !== d._key))}
                        className={iconButtonClass("danger", "ml-auto h-10 w-10")}
                        aria-label={`Remove ${d.name}`}
                      >
                        <Trash2 className="h-4 w-4" strokeWidth={1.5} />
                      </button>
                    </li>
                  ))}
                </ul>
              </FormSection>
            ) : null}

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
        ) : null}

        <ScheduleGroup
          title="Vaccinations"
          icon={Syringe}
          type="VACCINATION"
          records={vaccinations}
          canEdit={canEdit}
          isPending={isPending}
          onStatusChange={handleStatusChange}
          onDelete={handleDelete}
        />
        <ScheduleGroup
          title="Medications"
          icon={Pill}
          type="MEDICATION"
          records={medications}
          canEdit={canEdit}
          isPending={isPending}
          onStatusChange={handleStatusChange}
          onDelete={handleDelete}
        />
      </div>
    </Panel>
  );
}

function ScheduleGroup({
  title,
  icon: Icon,
  type,
  records,
  canEdit,
  isPending,
  onStatusChange,
  onDelete,
}: {
  title: string;
  icon: ElementType;
  type: ScheduleType;
  records: ScheduleView[];
  canEdit: boolean;
  isPending: boolean;
  onStatusChange: (t: ScheduleType, id: string, status: string) => void;
  onDelete: (t: ScheduleType, id: string) => void;
}) {
  const today = new Date();
  today.setHours(0, 0, 0, 0);

  return (
    <section aria-label={title} className="rounded-lg border border-fg/[0.08]">
      <div className="flex h-10 items-center gap-2 border-b border-fg/[0.08] px-3">
        <Icon className={cn("h-4 w-4", tone.muted)} strokeWidth={1.5} />
        <h3 className={cn("text-[13px] font-medium", tone.text)}>{title}</h3>
        <span className={cn("ml-auto font-mono text-xs tabular-nums", tone.muted)}>{records.length}</span>
      </div>

      {records.length === 0 ? (
        <p className={cn("py-6 text-center text-[13px]", tone.text2)}>Nothing scheduled</p>
      ) : (
        <ul className="divide-y divide-fg/[0.06]">
          {records.map((rec) => {
            const name = rec.name || "—";
            const date = new Date(rec.scheduledDate);
            const isPast = date < today;
            const isDone = rec.status === "COMPLETED";
            const isCancelled = rec.status === "CANCELLED";
            const isOverdue = isPast && !isDone && !isCancelled;
            const usage = usageLabel(rec);
            const statusText = STATUS_OPTIONS.find((o) => o.value === rec.status)?.label ?? rec.status;

            return (
              <li key={rec.id} className="flex items-center gap-3 px-3 py-2">
                {isDone ? (
                  <CheckCircle2 className={cn("h-4 w-4 shrink-0", tone.accent)} strokeWidth={1.5} />
                ) : isCancelled ? (
                  <XCircle className={cn("h-4 w-4 shrink-0", tone.muted)} strokeWidth={1.5} />
                ) : (
                  <Circle className={cn("h-4 w-4 shrink-0", isOverdue ? "text-neg" : tone.muted)} strokeWidth={1.5} />
                )}
                <div className="min-w-0 flex-1">
                  <p className={cn("truncate text-[13px]", isCancelled ? "text-fg-3 line-through" : tone.text)}>{name}</p>
                  <p className={cn("mt-0.5 flex flex-wrap items-center gap-x-2 text-xs", tone.muted)}>
                    <span className="font-mono tabular-nums">{formatDate(rec.scheduledDate)}</span>
                    {usage ? <span>· {usage}</span> : null}
                    {isOverdue ? <span className="text-neg">· Overdue</span> : null}
                  </p>
                </div>

                {canEdit ? (
                  <div className="flex shrink-0 items-center gap-1">
                    <select
                      value={rec.status}
                      disabled={isPending}
                      onChange={(e) => onStatusChange(type, rec.id, e.target.value)}
                      aria-label={`Status of ${name}`}
                      className={cn(
                        "h-10 cursor-pointer rounded-lg border border-fg/[0.14] bg-page px-2.5 text-sm text-fg disabled:opacity-50",
                        tone.focus,
                      )}
                    >
                      {STATUS_OPTIONS.map((o) => (
                        <option key={o.value} value={o.value} className="bg-raised">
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
                      {isPending ? <Loader2 className="h-5 w-5 animate-spin" strokeWidth={1.5} /> : <Trash2 {...QUICK_ICON} />}
                    </button>
                  </div>
                ) : (
                  <span className={cn("shrink-0 text-xs", isDone ? tone.accent : tone.text2)}>{statusText}</span>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

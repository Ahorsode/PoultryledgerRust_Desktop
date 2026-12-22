// Ports of RegisterBatchForm (add) and FlockForm mode="edit" from poultry-pms.
// Validation lives in Rust; errors come back with the field they belong to.

import { useMemo, useState } from "react";
import type { FlockView } from "../bindings/FlockView";
import type { HouseView } from "../bindings/HouseView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import { api, asCommandError } from "../lib/commands";
import { dateInputValue } from "../lib/format";
import { Button, FormActions, FormRow, FormSection, Input, Segmented, Select } from "../components/ui";
import { useToast } from "../components/toast";
import type { NewFlock } from "./FlockCostDialog";

type Values = {
  houseId: string;
  batchName: string;
  type: string;
  breedType: string;
  initialCount: string;
  arrivalDate: string;
  status: string;
  growthTargetOverride: string;
};

export function FlockForm({
  mode,
  batch,
  houses,
  catalog,
  onDone,
  onCreated,
  onCreateHouse,
}: {
  mode: "create" | "edit";
  batch?: FlockView;
  houses: HouseView[];
  catalog: LivestockCatalog;
  onDone: () => void;
  /** After a flock is added: the page goes on to ask what it cost. */
  onCreated?: (flock: NewFlock) => void;
  /** Opens the "Add a house" form (only offered when adding a flock). */
  onCreateHouse?: () => void;
}) {
  const toast = useToast();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<{ field: string | null; message: string } | null>(null);
  const [v, setV] = useState<Values>(() => ({
    houseId: batch?.houseId ?? (mode === "edit" ? houses[0]?.id ?? "" : ""),
    batchName: batch?.batchName ?? "",
    type: batch?.type ?? "POULTRY_BROILER",
    breedType: batch?.breedType || "ross_308",
    initialCount: batch ? String(batch.initialCount) : "",
    // Most flocks are added the day they arrive.
    arrivalDate: dateInputValue(batch?.arrivalDate),
    status: batch?.status ?? "active",
    growthTargetOverride: batch?.growthTargetOverride ?? "",
  }));

  const category = useMemo(() => catalog.categories.find((c) => c.value === v.type), [catalog, v.type]);
  const breedOptions = category?.breeds ?? [];

  const set = (patch: Partial<Values>) => {
    setError(null);
    setV((cur) => {
      const next = { ...cur, ...patch };
      // Keep the breed valid for the chosen kind (first option, or none for Other).
      if (patch.type !== undefined) {
        const breeds = catalog.categories.find((c) => c.value === next.type)?.breeds ?? [];
        if (!breeds.some((b) => b.value === next.breedType)) next.breedType = breeds[0]?.value ?? "";
      }
      return next;
    });
  };

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      const count = Number(v.initialCount);
      if (mode === "create") {
        const { id } = await api.flockCreate({
          houseId: v.houseId,
          batchName: v.batchName,
          type: v.type,
          breedType: v.breedType,
          initialCount: Number.isFinite(count) ? count : 0,
          arrivalDate: v.arrivalDate,
        });
        onCreated?.({ id, name: v.batchName, quantity: Number.isFinite(count) ? count : 0 });
      } else if (batch) {
        await api.flockUpdate({
          id: batch.id,
          houseId: v.houseId,
          batchName: v.batchName,
          type: v.type,
          breedType: v.breedType,
          growthTargetOverride: v.growthTargetOverride,
          initialCount: Number(v.initialCount) || 0,
          arrivalDate: v.arrivalDate,
          status: v.status,
        });
        toast.success("Flock updated");
      }
      onDone();
    } catch (err) {
      const ce = asCommandError(err);
      if (ce.field) setError({ field: ce.field, message: ce.message });
      else toast.error(ce.message || "That could not be saved. Try again.");
    } finally {
      setSaving(false);
    }
  }

  const err = (...fields: string[]) => (error?.field && fields.includes(error.field) ? error.message : null);
  const houseOptions = houses.map((h) => ({ label: h.name, value: h.id }));

  return (
    <form onSubmit={submit} noValidate className="space-y-6">
      <fieldset disabled={saving} className="min-w-0 space-y-6">
        <FormSection title="Flock details">
          <Input
            label="Flock name"
            placeholder="e.g. Broilers March"
            required
            value={v.batchName}
            onChange={(e) => set({ batchName: e.target.value })}
            error={err("batchName")}
          />
          <FormRow>
            <Select
              label="Kind of livestock"
              options={catalog.categories.map((c) => ({ label: c.label, value: c.value }))}
              value={v.type}
              onChange={(e) => set({ type: e.target.value })}
              error={err("type")}
            />
            <Select
              label="Breed"
              required
              options={breedOptions.length ? breedOptions : [{ label: "No breeds for this kind", value: "" }]}
              value={v.breedType}
              onChange={(e) => set({ breedType: e.target.value })}
              error={err("breed", "breedType")}
            />
          </FormRow>
          <Select
            label="House"
            required
            options={
              mode === "create"
                ? [{ label: "Select a house", value: "" }, ...houseOptions, { label: "+ Add a new house", value: "NEW_HOUSE" }]
                : houseOptions
            }
            value={v.houseId}
            onChange={(e) => {
              if (e.target.value === "NEW_HOUSE") {
                onCreateHouse?.();
                return;
              }
              set({ houseId: e.target.value });
            }}
            error={err("houseId")}
          />
        </FormSection>

        <FormSection title="How many and when">
          <FormRow>
            <Input
              label="Number at arrival"
              type="number"
              min="1"
              unit={category?.unit ?? "units"}
              placeholder="e.g. 1000"
              required
              value={v.initialCount}
              onChange={(e) => set({ initialCount: e.target.value })}
              error={err("initialQuantity")}
            />
            <Input
              label="Arrival date"
              type="date"
              required
              value={v.arrivalDate}
              onChange={(e) => set({ arrivalDate: e.target.value })}
              error={err("hatchDate", "arrivalDate")}
            />
          </FormRow>
        </FormSection>

        {mode === "edit" && (
          <FormSection title="Status">
            <Segmented
              label="Is this flock still on the farm?"
              value={v.status}
              onChange={(status) => set({ status })}
              options={catalog.statuses}
            />
            <Select
              label="Compare growth against"
              hint="Leave on the default to use the breed's own target."
              options={catalog.growthTargets}
              value={v.growthTargetOverride}
              onChange={(e) => set({ growthTargetOverride: e.target.value })}
            />
          </FormSection>
        )}
      </fieldset>

      <FormActions>
        {mode === "edit" ? (
          <Button variant="outline" onClick={onDone} disabled={saving}>
            Cancel
          </Button>
        ) : null}
        <Button type="submit" variant="accent" isLoading={saving} loadingText={mode === "create" ? "Adding flock" : "Saving"}>
          {mode === "create" ? "Add flock and continue" : "Save changes"}
        </Button>
      </FormActions>
    </form>
  );
}

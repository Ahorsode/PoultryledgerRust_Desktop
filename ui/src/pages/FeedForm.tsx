// Ports of poultry-pms src/app/dashboard/feed/FeedForm.tsx (record or edit a
// feeding) and feed/InventoryForm.tsx (add a stock item). On the web, "Add
// feed stock" goes to /dashboard/inventory; until that screen is ported here
// it opens the feed folder's own InventoryForm instead.

import { useState } from "react";
import type { FeedingLogView } from "../bindings/FeedingLogView";
import type { FlockView } from "../bindings/FlockView";
import type { FormulationView } from "../bindings/FormulationView";
import type { StockItemView } from "../bindings/StockItemView";
import { api, errorMessage } from "../lib/commands";
import { cn, dateInputValue } from "../lib/format";
import { Button, FormActions, FormError, FormRow, FormSection, Input, Segmented, Select } from "../components/ui";
import { useToast } from "../components/toast";

const QUICK_AMOUNTS = [
  { value: 0.25, label: "¼ bag" },
  { value: 0.5, label: "½ bag" },
  { value: 0.75, label: "¾ bag" },
  { value: 1, label: "1 bag" },
];

/** `parseFeedSource`. */
export function parseFeedSource(source: string): { feedTypeId: string | null; formulationId: string | null } {
  if (source.startsWith("inv_")) return { feedTypeId: source.slice(4), formulationId: null };
  if (source.startsWith("form_")) return { feedTypeId: null, formulationId: source.slice(5) };
  return { feedTypeId: null, formulationId: null };
}

/** `feedSourceFromLog`. */
function feedSourceFromLog(log: FeedingLogView): string {
  if (log.feedTypeId) return `inv_${log.feedTypeId}`;
  if (log.formulationId) return `form_${log.formulationId}`;
  return "";
}

export function FeedForm({
  batches,
  inventory,
  formulations,
  log,
  selectedFormulationId,
  onClose,
  onSaved,
  onCreateMix,
  onAddStock,
}: {
  batches: FlockView[];
  inventory: StockItemView[];
  formulations: FormulationView[];
  log?: FeedingLogView;
  selectedFormulationId?: string;
  onClose: () => void;
  onSaved: () => void;
  onCreateMix: () => void;
  onAddStock: () => void;
}) {
  const isEdit = Boolean(log);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const feedOptions = [
    ...inventory.map((i) => ({ label: `${i.itemName} · From your feed stock`, value: `inv_${i.id}` })),
    ...formulations.map((f) => ({ label: `${f.name} · Your own feed mix`, value: `form_${f.id}` })),
  ];
  const [form, setForm] = useState({
    batchId: log?.batchId || batches[0]?.id || "",
    feedSource: selectedFormulationId ? `form_${selectedFormulationId}` : log ? feedSourceFromLog(log) : feedOptions[0]?.value || "",
    amountConsumed: log?.amountConsumed ?? "",
    logDate: dateInputValue(log?.logDate),
  });

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (isLoading) return;
    setError(null);
    const { feedTypeId, formulationId } = parseFeedSource(form.feedSource);
    const input = {
      batchId: form.batchId,
      feedTypeId,
      formulationId,
      amountConsumed: String(form.amountConsumed),
      logDate: form.logDate,
    };
    setIsLoading(true);
    try {
      if (log) await api.feedingUpdate(log.id, input);
      else await api.feedingCreate(input);
      onClose();
      onSaved();
    } catch (err) {
      setError(errorMessage(err) || (isEdit ? "The feeding could not be updated. Try again." : "The feeding could not be saved. Try again."));
    } finally {
      setIsLoading(false);
    }
  }

  if (feedOptions.length === 0) {
    return (
      <div className="space-y-5 py-2">
        <div className="space-y-1.5 text-center">
          <p className="text-base font-semibold text-fg">No feed to record yet</p>
          <p className="text-sm leading-6 text-fg-2">
            Add a feed item to your stock, or create a feed mix, and you can record feedings here.
          </p>
        </div>
        <FormActions>
          <Button
            variant="outline"
            onClick={() => {
              onClose();
              onCreateMix();
            }}
          >
            Create feed mix
          </Button>
          <Button
            variant="accent"
            onClick={() => {
              onClose();
              onAddStock();
            }}
          >
            Add feed stock
          </Button>
        </FormActions>
      </div>
    );
  }

  if (batches.length === 0) {
    return (
      <div className="space-y-5 py-2">
        <div className="space-y-1.5 text-center">
          <p className="text-base font-semibold text-fg">No active flocks</p>
          <p className="text-sm leading-6 text-fg-2">Add a flock, or make one active, before recording a feeding.</p>
        </div>
        <FormActions>
          <Button variant="outline" onClick={onClose}>
            Close
          </Button>
        </FormActions>
      </div>
    );
  }

  return (
    <form onSubmit={submit} className="space-y-6">
      <FormError>{error}</FormError>

      <FormSection title="What was fed">
        <Select
          label="Flock"
          value={form.batchId}
          onChange={(e) => setForm({ ...form, batchId: e.target.value })}
          options={batches.map((b, index) => ({
            label: `${b.batchName || `Unit ${index + 1}`} · ${b.breedLabel}`,
            value: b.id,
          }))}
          disabled={isEdit}
          required
        />
        <Select
          label="Feed"
          value={form.feedSource}
          onChange={(e) => setForm({ ...form, feedSource: e.target.value })}
          options={feedOptions}
          disabled={isEdit}
          required
        />
      </FormSection>

      <FormSection title="How much">
        <div className="space-y-2">
          <Input
            label="Bags used"
            type="number"
            min="0"
            step="0.01"
            unit="bags"
            placeholder="e.g. 2.5"
            value={form.amountConsumed}
            onChange={(e) => {
              if (Number(e.target.value) < 0) return;
              setForm({ ...form, amountConsumed: e.target.value });
            }}
            required
          />
          <div className="grid grid-cols-4 gap-2" role="group" aria-label="Quick amounts">
            {QUICK_AMOUNTS.map((quick) => {
              const selected = form.amountConsumed !== "" && Number(form.amountConsumed) === quick.value;
              return (
                <button
                  key={quick.value}
                  type="button"
                  aria-pressed={selected}
                  onClick={() => setForm({ ...form, amountConsumed: String(quick.value) })}
                  className={cn(
                    "min-h-11 rounded-lg border px-1 text-sm font-medium transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60",
                    selected
                      ? "border-accent bg-accent font-semibold text-accent-fg"
                      : "border-fg/[0.14] bg-page text-fg-2 hover:border-fg/25 hover:text-fg",
                  )}
                >
                  {quick.label}
                </button>
              );
            })}
          </div>
        </div>
      </FormSection>

      <FormSection title="When">
        <Input
          label="Date fed"
          type="date"
          value={form.logDate}
          onChange={(e) => setForm({ ...form, logDate: e.target.value })}
          disabled={isEdit}
          hint={isEdit ? "The date of a saved feeding cannot be changed." : undefined}
          required
        />
      </FormSection>

      <FormActions>
        <Button variant="outline" onClick={onClose} disabled={isLoading}>
          Cancel
        </Button>
        <Button type="submit" variant="accent" isLoading={isLoading} loadingText="Saving">
          {isEdit ? "Save changes" : "Save feeding"}
        </Button>
      </FormActions>
    </form>
  );
}

const CATEGORY_OPTIONS = [
  { label: "Feed", value: "feed" },
  { label: "Medicine", value: "medicine" },
  { label: "Equipment", value: "equipment" },
  { label: "Other", value: "other" },
];

/** Port of feed/InventoryForm.tsx (create mode). */
export function StockItemForm({ onClose, onSaved }: { onClose: () => void; onSaved: () => void }) {
  const toast = useToast();
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState({ itemName: "", stockLevel: "0", unit: "bags", category: "FEED" });
  // Saved categories can be in capitals ("FEED"); match them to the buttons without changing what is saved.
  const selected = CATEGORY_OPTIONS.find((o) => o.value === form.category.toLowerCase())?.value ?? "";

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (isLoading) return;
    setIsLoading(true);
    setError(null);
    try {
      await api.inventoryCreate(form);
      toast.success("Item added to stock");
      onClose();
      onSaved();
    } catch (err) {
      setError(errorMessage(err) || "The item could not be saved. Try again.");
    } finally {
      setIsLoading(false);
    }
  }

  return (
    <form onSubmit={submit} className="space-y-6">
      <FormError>{error}</FormError>
      <Input
        label="Item name"
        placeholder="e.g. Layer mash"
        value={form.itemName}
        onChange={(e) => setForm({ ...form, itemName: e.target.value })}
        required
      />
      <Segmented label="Type of item" value={selected} onChange={(category) => setForm({ ...form, category })} options={CATEGORY_OPTIONS} />
      <FormRow>
        <Input
          label="In stock now"
          type="number"
          min="0"
          step="0.01"
          value={form.stockLevel}
          onChange={(e) => {
            if (Number(e.target.value) < 0) return;
            setForm({ ...form, stockLevel: e.target.value });
          }}
          required
        />
        <Input
          label="Counted in"
          placeholder="e.g. bags"
          value={form.unit}
          onChange={(e) => setForm({ ...form, unit: e.target.value })}
          required
        />
      </FormRow>
      <FormActions>
        <Button variant="outline" onClick={onClose} disabled={isLoading}>
          Cancel
        </Button>
        <Button type="submit" variant="accent" isLoading={isLoading} loadingText="Saving">
          Add item
        </Button>
      </FormActions>
    </form>
  );
}

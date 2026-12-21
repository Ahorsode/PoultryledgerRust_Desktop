// Port of poultry-pms src/app/dashboard/feed (page.tsx, FeedView.tsx,
// FeedFormulationForm.tsx, FeedingHistoryPanel.tsx, FeedActions.tsx).

import { useMemo, useState } from "react";
import { Beaker, Database, Edit2, Package, Plus, Trash2, Utensils, X } from "lucide-react";
import type { FeedData } from "../bindings/FeedData";
import type { FeedingLogView } from "../bindings/FeedingLogView";
import type { FlockView } from "../bindings/FlockView";
import type { FormulationView } from "../bindings/FormulationView";
import type { StockItemView } from "../bindings/StockItemView";
import { api, errorMessage } from "../lib/commands";
import { formatShortDate } from "../lib/format";
import {
  Button,
  DeleteConfirmationDialog,
  Dialog,
  FormActions,
  FormRow,
  FormSection,
  FormSummary,
  FormSummaryRow,
  Input,
  QUICK_ICON,
  Select,
  quickButtonClass,
} from "../components/ui";
import { useToast } from "../components/toast";
import { FeedForm, StockItemForm } from "./FeedForm";

const number = (value: string | number) => Number(value || 0).toLocaleString();

/** The page's today / last 7 days totals of bags fed. */
export function feedingTotals(logs: FeedingLogView[], now = new Date()) {
  const today = now.toDateString();
  const weekAgo = new Date(now);
  weekAgo.setDate(weekAgo.getDate() - 7);
  let todayTotal = 0;
  let weekTotal = 0;
  for (const log of logs) {
    const date = new Date(log.logDate);
    const amount = Number(log.amountConsumed || 0);
    if (date.toDateString() === today) todayTotal += amount;
    if (date >= weekAgo) weekTotal += amount;
  }
  return { todayTotal, weekTotal };
}

/** Items a feed mix may be made from: feed, and nothing egg-related. */
export function mixableItems(stock: StockItemView[]) {
  return stock.filter((i) => {
    const name = (i.itemName || "").toLowerCase();
    const cat = (i.category || "").toUpperCase();
    return cat === "FEED" && !name.includes("egg") && !cat.includes("EGG") && !i.eggCategoryId;
  });
}

export default function FeedPage({
  data,
  flocks,
  canEdit,
  canAddStock,
  onChanged,
}: {
  data: FeedData;
  flocks: FlockView[];
  canEdit: boolean;
  canAddStock: boolean;
  onChanged: () => void;
}) {
  const { formulations, efficiency, logs } = data;
  const batches = flocks.filter((b) => b.status === "active");
  const feedInventory = data.stock.filter((i) => i.isFeed);
  const [showForm, setShowForm] = useState(false);
  const [showLogForm, setShowLogForm] = useState(false);
  const [selectedFormulation, setSelectedFormulation] = useState<string | undefined>(undefined);
  const [addingStock, setAddingStock] = useState(false);

  const closeLog = () => {
    setShowLogForm(false);
    setSelectedFormulation(undefined);
  };

  return (
    <div className="space-y-7 p-5">
      <header className="flex flex-col items-start justify-between gap-3 md:flex-row md:items-center">
        <div>
          <h1 className="text-3xl font-semibold leading-tight text-fg">Feed</h1>
          <p className="mt-2 text-sm text-fg-2">Feed formulations, stock and daily feeding</p>
        </div>
        {canEdit && (
          <div className="flex items-center gap-3">
            <Button
              onClick={() => {
                setSelectedFormulation(undefined);
                setShowLogForm(true);
              }}
              className="gap-2 border border-fg/[0.08] bg-fg/[0.04] text-fg hover:bg-fg/[0.04]"
            >
              <Utensils className="h-4 w-4" />
              Log feeding
            </Button>
            <Button variant="primary" onClick={() => setShowForm(!showForm)} className="gap-2">
              {showForm ? <Package className="h-4 w-4" /> : <Plus className="h-4 w-4" />}
              {showForm ? "View formulations" : "Create formulation"}
            </Button>
          </div>
        )}
      </header>

      <Dialog isOpen={showLogForm} onOpenChange={(open) => !open && closeLog()} title="Log feeding">
        {showLogForm && (
          <FeedForm
            batches={batches}
            inventory={feedInventory}
            formulations={formulations}
            selectedFormulationId={selectedFormulation}
            onClose={closeLog}
            onSaved={onChanged}
            onCreateMix={() => setShowForm(true)}
            onAddStock={() => setAddingStock(true)}
          />
        )}
      </Dialog>

      <Dialog isOpen={addingStock} onOpenChange={setAddingStock} title="Add inventory item">
        {addingStock &&
          (canAddStock ? (
            <StockItemForm onClose={() => setAddingStock(false)} onSaved={onChanged} />
          ) : (
            <p className="text-sm text-fg-2">Unauthorized: Missing Edit Inventory Permission</p>
          ))}
      </Dialog>

      {showForm ? (
        <FeedFormulationForm
          inventoryItems={mixableItems(data.stock)}
          feedTypes={data.feedTypes}
          onSuccess={() => {
            setShowForm(false);
            onChanged();
          }}
          onClose={() => setShowForm(false)}
          onAddStock={() => setAddingStock(true)}
        />
      ) : (
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-3">
          <div className="space-y-5 lg:col-span-2">
            <section className="overflow-hidden rounded-lg border border-fg/10 bg-card">
              <h2 className="px-5 pb-2 pt-5 text-lg font-semibold text-fg">Feed conversion (FCR)</h2>
              <div className="grid grid-cols-1 gap-3 p-5 pt-3 md:grid-cols-2">
                {efficiency.length > 0 ? (
                  efficiency.map((eff) => (
                    <div key={eff.id} className="rounded-md border border-fg/10 bg-fg/10 p-3">
                      <div className="mb-2 flex items-start justify-between">
                        <span className="font-medium text-fg">{eff.name}</span>
                        <span className="rounded bg-fg/[0.04] px-2 py-1 text-xs font-medium text-fg">Active</span>
                      </div>
                      <div className="flex items-baseline gap-2">
                        <span className="text-3xl font-medium">{eff.fcr}</span>
                        <span className="text-xs font-medium text-fg">FCR</span>
                      </div>
                      <div className="mt-3 flex justify-between text-sm font-medium text-fg">
                        <span>Feed: {eff.totalFeed} bags</span>
                        <span>Weight: {eff.currentWeight}kg</span>
                      </div>
                    </div>
                  ))
                ) : (
                  <div className="col-span-2 rounded-lg border-2 border-dashed border-emerald-800 p-7 text-center text-fg">
                    No efficiency data available. Log weights and feedings.
                  </div>
                )}
              </div>
            </section>

            <div className="grid grid-cols-1 gap-5 md:grid-cols-2">
              <section className="h-full rounded-lg border border-fg/10 bg-card p-5">
                <div className="mb-3 flex items-center gap-3">
                  <div className="rounded-md bg-fg/[0.04] p-2 text-fg">
                    <Database className="h-6 w-6" />
                  </div>
                  <h3 className="text-lg font-medium text-fg">Active formulations</h3>
                </div>
                <div className="space-y-2">
                  {formulations.slice(0, 3).map((f) => (
                    <div
                      key={f.id}
                      className="flex items-center justify-between rounded-md border border-transparent p-2 transition-colors hover:border-fg/10 hover:bg-fg/5"
                    >
                      <div>
                        <p className="text-base font-medium text-fg">{f.name}</p>
                        <div className="flex items-center gap-2">
                          <p className="text-sm text-fg-2">{f.type.charAt(0) + f.type.slice(1).toLowerCase()}</p>
                          <span className="rounded border border-fg/[0.08] bg-fg/[0.04] px-2 py-0.5 text-xs font-medium text-fg">
                            {number(f.stockLevel)} bags left
                          </span>
                        </div>
                      </div>
                      {canEdit && (
                        <button
                          type="button"
                          onClick={() => {
                            setSelectedFormulation(f.id);
                            setShowLogForm(true);
                          }}
                          className="h-auto rounded-md px-2 py-1 text-xs text-fg hover:bg-fg/[0.04]"
                        >
                          Log feed
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              </section>

              <section className="h-full rounded-lg border border-fg/10 bg-card p-5">
                <div className="mb-3 flex items-center gap-3">
                  <div className="rounded-md bg-fg/[0.04] p-2 text-fg">
                    <Beaker className="h-6 w-6" />
                  </div>
                  <h3 className="text-lg font-medium text-fg">Inventory check</h3>
                </div>
                <div className="space-y-2">
                  {feedInventory.slice(0, 4).map((item) => (
                    <div key={item.id} className="flex items-center justify-between rounded-md border border-fg/10 bg-fg/5 p-2">
                      <span className="text-lg font-medium text-fg">{item.itemName}</span>
                      <span
                        className={`rounded-md border border-fg/[0.08] bg-fg/[0.04] px-3 py-1.5 text-sm font-medium ${item.isLowStock ? "text-neg" : "text-accent"}`}
                      >
                        {number(item.stockLevel)} {item.unit}
                      </span>
                    </div>
                  ))}
                </div>
              </section>
            </div>
          </div>

          <section className="h-full rounded-lg border border-fg/10 bg-card">
            <h2 className="px-5 pb-2 pt-5 text-xl font-semibold text-fg">Ingredient usage</h2>
            <div className="space-y-3 p-5 pt-3">
              {formulations.map((f) => (
                <IngredientUsage key={f.id} formulation={f} />
              ))}
            </div>
          </section>
        </div>
      )}

      {!showForm && (
        <FeedingHistoryPanel
          logs={logs}
          batches={batches}
          inventory={feedInventory}
          formulations={formulations}
          canEdit={canEdit}
          onChanged={onChanged}
        />
      )}
    </div>
  );
}

function IngredientUsage({ formulation: f }: { formulation: FormulationView }) {
  const total = f.ingredients.reduce((sum, i) => sum + Number(i.quantity || 0), 0) || 1;
  return (
    <div className="rounded-lg border border-fg/10 bg-fg/5 p-3">
      <h4 className="mb-3 text-sm font-medium text-fg">{f.name}</h4>
      <div className="space-y-2">
        {f.ingredients.map((ing) => {
          const quantity = Number(ing.quantity || 0);
          const share = Math.min(100, (quantity / total) * 100);
          return (
            <div key={ing.id} className="space-y-1">
              <div className="flex justify-between text-sm font-medium text-fg/70">
                <span>{ing.itemName}</span>
                <span className="text-fg">{quantity} bags</span>
              </div>
              <div className="h-1.5 overflow-hidden rounded-full bg-raised">
                <div className="h-full rounded-full bg-emerald-500" style={{ width: `${share}%` }} />
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

type IngredientRow = { inventoryId: string; bags: string };

export function FeedFormulationForm({
  inventoryItems,
  feedTypes,
  onSuccess,
  onClose,
  onAddStock,
}: {
  inventoryItems: StockItemView[];
  feedTypes: Array<{ label: string; value: string }>;
  onSuccess: () => void;
  onClose: () => void;
  onAddStock: () => void;
}) {
  const toast = useToast();
  const [name, setName] = useState("");
  const [type, setType] = useState("STARTER");
  const [ingredients, setIngredients] = useState<IngredientRow[]>([]);
  const [isSubmitting, setIsSubmitting] = useState(false);

  if (inventoryItems.length === 0) {
    return (
      <div className="mx-auto max-w-md space-y-5 rounded-2xl border border-fg/[0.08] bg-card p-5">
        <div className="space-y-1.5 text-center">
          <p className="text-base font-semibold text-fg">No feed in stock yet</p>
          <p className="text-sm leading-6 text-fg-2">
            A feed mix is made from feed items in your stock. Add those first, then come back to mix them.
          </p>
        </div>
        <FormActions>
          <Button variant="outline" onClick={onClose}>
            Cancel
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

  const stockOf = (id: string) => Number(inventoryItems.find((i) => i.id === id)?.stockLevel || 0);

  const addIngredient = () => {
    const used = ingredients.map((i) => i.inventoryId);
    const available = inventoryItems.filter((item) => !used.includes(item.id));
    if (available.length === 0) {
      toast.error("Every feed item in stock is already in this mix.");
      return;
    }
    setIngredients([...ingredients, { inventoryId: available[0].id, bags: "" }]);
  };

  const updateIngredient = (index: number, field: keyof IngredientRow, value: string) => {
    const next = [...ingredients];
    if (field === "bags" && value !== "") {
      const stock = stockOf(next[index].inventoryId);
      if (Number(value) > stock) {
        toast.error(`You only have ${stock} bags in stock`);
        value = String(stock);
      }
    }
    next[index] = { ...next[index], [field]: value };
    setIngredients(next);
  };

  const totalBags = ingredients.reduce((sum, i) => sum + Number(i.bags || 0), 0);
  const availableFor = (index: number) => {
    const others = ingredients.filter((_, i) => i !== index).map((i) => i.inventoryId);
    return inventoryItems.filter((item) => !others.includes(item.id));
  };

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (isSubmitting) return;
    setIsSubmitting(true);
    try {
      await api.formulationCreate({ name, type, ingredients });
      toast.success("Feed mix saved");
      onSuccess();
    } catch (err) {
      toast.error(errorMessage(err) || "The feed mix could not be saved");
    } finally {
      setIsSubmitting(false);
    }
  }

  return (
    <div className="mx-auto max-w-2xl rounded-2xl border border-fg/[0.08] bg-card">
      <div className="flex items-center justify-between gap-3 border-b border-fg/[0.08] py-3 pl-5 pr-3">
        <h2 className="text-lg font-semibold leading-6 text-fg">New feed mix</h2>
        <button
          type="button"
          aria-label="Close"
          onClick={onClose}
          className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-fg-2 transition-colors duration-150 hover:bg-fg/[0.06] hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
        >
          <X className="h-5 w-5" strokeWidth={1.75} />
        </button>
      </div>

      <form onSubmit={submit} noValidate className="space-y-6 p-5">
        <FormSection title="About the mix">
          <FormRow>
            <Input
              label="Mix name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Broiler starter mix"
              required
            />
            <Select label="Feed stage" value={type} onChange={(e) => setType(e.target.value)} options={feedTypes} />
          </FormRow>
        </FormSection>

        <FormSection title="Ingredients" hint="Pick feed items from your stock and how many bags of each go in.">
          {ingredients.length === 0 ? (
            <p className="rounded-xl border border-dashed border-fg/[0.14] px-4 py-6 text-center text-sm text-fg-3">
              No ingredients yet
            </p>
          ) : (
            <ul className="space-y-3">
              {ingredients.map((ing, idx) => {
                const stock = stockOf(ing.inventoryId);
                return (
                  <li key={idx} className="rounded-xl border border-fg/[0.08] bg-tile p-3">
                    <div className="grid grid-cols-[minmax(0,1fr)_10rem_auto] items-end gap-3">
                      <Select
                        label={`Ingredient ${idx + 1}`}
                        value={ing.inventoryId}
                        onChange={(e) => updateIngredient(idx, "inventoryId", e.target.value)}
                        options={availableFor(idx).map((item) => ({ value: item.id, label: item.itemName }))}
                      />
                      <Input
                        label="Bags"
                        hint={`${stock} in stock`}
                        type="number"
                        min="0"
                        max={stock}
                        unit="bags"
                        value={ing.bags}
                        onChange={(e) => updateIngredient(idx, "bags", e.target.value)}
                        placeholder="0"
                      />
                      <button
                        type="button"
                        aria-label={`Remove ingredient ${idx + 1}`}
                        onClick={() => setIngredients(ingredients.filter((_, i) => i !== idx))}
                        disabled={isSubmitting}
                        className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg border border-neg/30 bg-neg/10 text-neg transition-colors duration-150 hover:bg-neg/20 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60 disabled:opacity-50"
                      >
                        <Trash2 className="h-5 w-5" strokeWidth={1.75} />
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}

          <Button
            variant="outline"
            onClick={addIngredient}
            disabled={isSubmitting || ingredients.length >= inventoryItems.length}
            className="w-full"
          >
            <Plus className="h-4 w-4" strokeWidth={1.75} />
            Add ingredient
          </Button>

          <FormSummary>
            <FormSummaryRow label="Total mix" value={`${totalBags.toLocaleString()} bags`} strong />
          </FormSummary>
        </FormSection>

        <FormActions>
          <Button variant="outline" onClick={onClose} disabled={isSubmitting}>
            Cancel
          </Button>
          <Button type="submit" variant="accent" isLoading={isSubmitting} loadingText="Saving mix">
            Save feed mix
          </Button>
        </FormActions>
      </form>
    </div>
  );
}

function FeedingHistoryPanel({
  logs,
  batches,
  inventory,
  formulations,
  canEdit,
  onChanged,
}: {
  logs: FeedingLogView[];
  batches: FlockView[];
  inventory: StockItemView[];
  formulations: FormulationView[];
  canEdit: boolean;
  onChanged: () => void;
}) {
  const { todayTotal, weekTotal } = useMemo(() => feedingTotals(logs), [logs]);
  return (
    <section className="overflow-hidden rounded-lg border border-fg/10 bg-card">
      <div className="flex flex-col gap-3 border-b border-fg/10 p-5 md:flex-row md:items-center md:justify-between">
        <h2 className="text-lg font-semibold text-fg">Feeding history</h2>
        <div className="flex gap-4 text-sm">
          <div>
            <p className="text-xs font-medium text-fg/50">Today</p>
            <p className="font-medium text-fg">{todayTotal.toLocaleString()} bags</p>
          </div>
          <div>
            <p className="text-xs font-medium text-fg/50">This week</p>
            <p className="font-medium text-fg">{weekTotal.toLocaleString()} bags</p>
          </div>
        </div>
      </div>
      {logs.length === 0 ? (
        <div className="py-16 text-center">
          <Utensils className="mx-auto mb-3 h-10 w-10 text-fg/20" />
          <p className="font-medium text-fg/50">No feeding logs recorded yet.</p>
          <p className="mt-1 text-sm text-fg/60">Use log feeding to record your first entry.</p>
        </div>
      ) : (
        <div className="overflow-x-auto">
          <table className="min-w-full divide-y divide-fg/10">
            <thead className="bg-fg/5">
              <tr>
                <th className="h-11 px-5 text-left text-sm font-semibold text-fg-3">Date</th>
                <th className="h-11 px-5 text-left text-sm font-semibold text-fg-3">Batch</th>
                <th className="h-11 px-5 text-left text-sm font-semibold text-fg-3">Feed</th>
                <th className="h-11 px-5 text-left text-sm font-semibold text-fg-3">Amount</th>
                <th className="h-11 px-5 text-left text-sm font-semibold text-fg-3">Logged by</th>
                {canEdit && (
                  <th className="h-11 px-5 text-right text-sm font-semibold text-fg-3">
                    <span className="sr-only">Actions</span>
                  </th>
                )}
              </tr>
            </thead>
            <tbody className="divide-y divide-fg/10">
              {logs.map((log, index) => (
                <tr key={log.id} className="transition-colors hover:bg-fg/[0.03]">
                  <td className="whitespace-nowrap px-5 py-4 font-mono text-[15px] font-semibold tabular-nums text-fg-2">
                    {formatShortDate(log.logDate)}
                  </td>
                  <td className="px-5 py-4 text-base font-semibold text-fg">
                    {log.batchName || `Unit ${index + 1}`}
                    {log.breedLabel ? <span className="mt-0.5 block text-sm font-medium text-fg-3">{log.breedLabel}</span> : null}
                  </td>
                  <td className="px-5 py-4 text-[15px] font-medium text-fg">{log.feedLabel}</td>
                  <td className="whitespace-nowrap px-5 py-4 text-base font-semibold text-fg">{number(log.amountConsumed)} bags</td>
                  <td className="px-5 py-4 text-[15px] font-medium text-fg-2">{log.loggedBy}</td>
                  {canEdit && (
                    <td className="whitespace-nowrap px-5 py-3 text-right">
                      <FeedLogActions
                        log={log}
                        batches={batches}
                        inventory={inventory}
                        formulations={formulations}
                        onChanged={onChanged}
                      />
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

function FeedLogActions({
  log,
  batches,
  inventory,
  formulations,
  onChanged,
}: {
  log: FeedingLogView;
  batches: FlockView[];
  inventory: StockItemView[];
  formulations: FormulationView[];
  onChanged: () => void;
}) {
  const toast = useToast();
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);

  async function confirmDelete(reason: string) {
    setBusy(true);
    try {
      await api.feedingDelete(log.id, reason);
      setDeleting(false);
      onChanged();
    } catch (err) {
      toast.error(errorMessage(err) || "Failed to delete log");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex items-center justify-end gap-2">
      <button type="button" aria-label="Edit feeding log" title="Edit" onClick={() => setEditing(true)} className={quickButtonClass("edit")}>
        <Edit2 {...QUICK_ICON} />
      </button>
      <button
        type="button"
        aria-label="Delete feeding log"
        title="Delete"
        onClick={() => setDeleting(true)}
        className={quickButtonClass("delete")}
      >
        <Trash2 {...QUICK_ICON} />
      </button>
      <Dialog isOpen={editing} onOpenChange={setEditing} title="Edit feeding log">
        {editing && (
          <FeedForm
            log={log}
            batches={batches}
            inventory={inventory}
            formulations={formulations}
            onClose={() => setEditing(false)}
            onSaved={onChanged}
            onCreateMix={() => {}}
            onAddStock={() => {}}
          />
        )}
      </Dialog>
      <DeleteConfirmationDialog
        isOpen={deleting}
        onClose={() => setDeleting(false)}
        onConfirm={confirmDelete}
        itemName={`Feed Log (${new Date(log.logDate).toLocaleDateString()})`}
        isLoading={busy}
      />
    </div>
  );
}

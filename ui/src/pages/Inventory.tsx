// Port of poultry-pms src/app/dashboard/inventory (page.tsx, InventoryView.tsx):
// feed, medicine and egg stock, with add, edit and delete.
//
// Not here: the narrow-screen card list (the desktop window always shows the
// table) and `?quick=add` from the dashboard's quick actions (P5). After
// adding a supplier from the form the list is read again, so the new one
// sits in name order; the web adds it at the end until the next visit.

import { useCallback, useEffect, useState } from "react";
import type { ElementType } from "react";
import { Archive, Egg, FlaskConical, History, Package, Pencil, Plus, ShoppingBag, Syringe, Trash2, TrendingDown, Wheat } from "lucide-react";
import type { InventoryItemView } from "../bindings/InventoryItemView";
import type { InventoryPageView } from "../bindings/InventoryPageView";
import type { StockItemInput } from "../bindings/StockItemInput";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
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
  Segmented,
  Select,
  quickButtonClass,
} from "../components/ui";
import { useToast } from "../components/toast";
import { WorkerStamp } from "./flock-ui";
import { PartnerForm } from "./Partners";

/* ───────────────────── helpers ───────────────────── */
export function eggDisplay(stockLevel: number, eggsPerCrate = 30) {
  const epc = eggsPerCrate > 0 ? eggsPerCrate : 30;
  const crates = Math.floor(stockLevel / epc);
  const remainder = stockLevel % epc;
  return { crates, remainder };
}

const BAG_OPTIONS = [
  { label: "¼ Bag", value: 0.25 },
  { label: "½ Bag", value: 0.5 },
  { label: "¾ Bag", value: 0.75 },
  { label: "1 Bag", value: 1 },
];

const CATEGORY_META: Record<string, { color: string; label: string }> = {
  EGGS: { color: "border-fg/[0.08]", label: "Eggs" },
  FEED: { color: "border-fg/[0.08]", label: "Feed" },
  MEDICINE: { color: "border-fg/[0.08]", label: "Medicine" },
  VACCINE: { color: "border-fg/[0.08]", label: "Vaccine" },
  OTHER: { color: "border-fg/10", label: "Other" },
};

type Item = Omit<InventoryItemView, "stockLevel"> & { stockLevel: number };

type FormState = {
  itemName: string;
  stockLevel: string;
  unit: string;
  category: string;
  costPerUnit: string;
  supplierId: string;
  paymentPlan: string;
  amountPaid: string;
  usageType: string;
};

// Health stock can declare how it is consumed.
const HEALTH_CATEGORIES = ["MEDICINE", "VACCINE"];

const EMPTY_FORM: FormState = {
  itemName: "",
  stockLevel: "",
  unit: "bags",
  category: "FEED",
  costPerUnit: "",
  supplierId: "",
  paymentPlan: "full",
  amountPaid: "",
  usageType: "QUANTITY",
};

/* ───────────────────── main component ───────────────────── */
export default function InventoryPage({
  canEdit,
  currency,
  eggsPerCrate = 30,
  onChanged,
  onOpenItem,
  openAddOnLoad = false,
}: {
  canEdit: boolean;
  currency: string;
  eggsPerCrate?: number;
  /** Other screens read stock too: tell the app something changed. */
  onChanged: () => void;
  onOpenItem: (id: string) => void;
  /** The dashboard's "Add stock". */
  openAddOnLoad?: boolean;
}) {
  const toast = useToast();
  const money = (v: number) => formatCurrency(v, currency);
  const [data, setData] = useState<InventoryPageView | null>(null);
  const [loading, setLoading] = useState(true);
  const [showUsedUp, setShowUsedUp] = useState(false);
  const [showForm, setShowForm] = useState(openAddOnLoad && canEdit);
  const [editing, setEditing] = useState<Item | null>(null);
  const [isPending, setIsPending] = useState(false);
  const [showSupplierModal, setShowSupplierModal] = useState(false);
  const [showDeleteModal, setShowDeleteModal] = useState(false);
  const [itemToDelete, setItemToDelete] = useState<Item | null>(null);
  const [form, setForm] = useState<FormState>(EMPTY_FORM);

  const fetchItems = useCallback(async (usedUp: boolean) => {
    setLoading(true);
    try {
      setData(await api.inventoryPage(usedUp));
    } catch (err) {
      toast.error(errorMessage(err) || "Stock could not be loaded.");
    } finally {
      setLoading(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    void fetchItems(showUsedUp);
  }, [showUsedUp, fetchItems]);

  const refreshList = () => fetchItems(showUsedUp);

  const items: Item[] = (data?.items ?? []).map((i) => ({ ...i, stockLevel: Number(i.stockLevel) }));
  const eggStock = data?.eggStock ?? { totalEggs: 0, batches: [] };
  const usedUpCount = data?.usedUpCount ?? 0;
  const suppliers = data?.suppliers ?? [];

  const openAdd = () => {
    if (!canEdit) return;
    setEditing(null);
    setForm(EMPTY_FORM);
    setShowForm(true);
  };

  const openEdit = (item: Item) => {
    if (!canEdit) return;
    setEditing(item);
    setForm({
      itemName: item.itemName,
      stockLevel: String(item.stockLevel),
      unit: item.unit,
      category: item.category ?? "",
      costPerUnit: item.costPerUnit != null ? String(Number(item.costPerUnit)) : "",
      supplierId: item.supplierId ? String(item.supplierId) : "",
      paymentPlan: "full",
      amountPaid: "",
      usageType: item.usageType || "QUANTITY",
    });
    setShowForm(true);
  };

  const handleSave = async () => {
    if (!canEdit || isPending) return;
    if (!form.itemName.trim()) return toast.error("Enter a name for the item");
    let stockNum = parseFloat(form.stockLevel);
    if (isNaN(stockNum) || stockNum < 0) return toast.error("Enter how much is in stock");
    if (HEALTH_CATEGORIES.includes(form.category) && form.usageType === "ONE_TIME") {
      stockNum = 1;
    }
    const input: StockItemInput = {
      itemName: form.itemName,
      stockLevel: String(stockNum),
      unit: form.unit,
      category: form.category,
      ...(form.costPerUnit ? { costPerUnit: String(parseFloat(form.costPerUnit)) } : {}),
      ...(form.supplierId && form.supplierId !== "onetime" ? { supplierId: form.supplierId } : {}),
      ...(HEALTH_CATEGORIES.includes(form.category) ? { usageType: form.usageType } : {}),
    };
    setIsPending(true);
    try {
      if (editing) {
        await api.inventoryUpdate(editing.id, input);
      } else {
        await api.inventoryCreate({
          ...input,
          paymentPlan: form.paymentPlan,
          ...(form.paymentPlan === "installments" && form.amountPaid ? { amountPaid: String(parseFloat(form.amountPaid)) } : {}),
        });
      }
      toast.success(editing ? "Item updated" : "Item added to stock");
      setShowForm(false);
      void refreshList();
      onChanged();
    } catch (err) {
      toast.error(errorMessage(err) || "The item could not be saved. Try again.");
    } finally {
      setIsPending(false);
    }
  };

  const confirmDelete = (item: Item) => {
    if (!canEdit) return;
    setItemToDelete(item);
    setShowDeleteModal(true);
  };

  const handleDelete = async (reason: string) => {
    if (!canEdit || !itemToDelete || isPending) return;
    setIsPending(true);
    try {
      await api.inventoryDelete(itemToDelete.id, reason);
      toast.success("Item removed");
      void refreshList();
      onChanged();
      setShowDeleteModal(false);
    } catch (err) {
      toast.error(errorMessage(err) || "Delete failed");
    } finally {
      setIsPending(false);
    }
  };

  // separate eggs from everything else
  const otherItems = items.filter((i) => String(i.category || "").toUpperCase() !== "EGGS");
  const mutatingItemId = isPending ? (itemToDelete?.id ?? editing?.id ?? null) : null;

  const grouped: Record<string, Item[]> = {};
  otherItems.forEach((item) => {
    const cat = item.category || "OTHER";
    if (!grouped[cat]) grouped[cat] = [];
    grouped[cat].push(item);
  });

  const summary: Array<{ label: string; value: number; icon: ElementType; color: string }> = [
    { label: "Total SKUs", value: items.length, icon: Package, color: "text-fg" },
    { label: "Feed items", value: (grouped["FEED"] || []).length, icon: Wheat, color: "text-fg" },
    { label: "Medicine", value: (grouped["MEDICINE"] || []).length, icon: FlaskConical, color: "text-fg-2" },
    { label: "Vaccine", value: (grouped["VACCINE"] || []).length, icon: Syringe, color: "text-fg" },
    { label: "Other", value: (grouped["OTHER"] || []).length, icon: ShoppingBag, color: "text-fg-2" },
  ];
  const eggs = eggDisplay(eggStock.totalEggs, eggsPerCrate);
  const tabClass = (on: boolean) =>
    cn(
      "flex items-center gap-2 rounded-md px-4 py-2 text-sm font-medium transition-colors",
      on ? "bg-accent font-semibold text-accent-fg shadow-sm" : "bg-fg/10 text-fg/70 hover:bg-fg/15 hover:text-fg",
    );

  return (
    <div className="mx-auto max-w-7xl space-y-7 p-5">
      {/* ── Header ── */}
      <div className="flex flex-col items-start justify-between gap-4 sm:flex-row sm:items-center">
        <div>
          <h1 className="text-3xl font-semibold leading-tight text-fg">Inventory</h1>
          <p className="mt-2 text-sm text-fg-2">Feed, medicine and egg stock</p>
        </div>
        {canEdit ? (
          <button
            type="button"
            onClick={openAdd}
            className="flex items-center gap-2 rounded-md bg-fg px-4 py-2.5 text-sm font-medium text-page transition-colors hover:bg-fg/90"
          >
            <Plus className="h-4 w-4" /> Add item
          </button>
        ) : null}
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <button type="button" onClick={() => setShowUsedUp(false)} className={tabClass(!showUsedUp)}>
          <Package className="h-4 w-4" />
          In stock
        </button>
        <button type="button" onClick={() => setShowUsedUp(true)} className={tabClass(showUsedUp)}>
          <Archive className="h-4 w-4" />
          Used up
          {usedUpCount > 0 ? (
            <span
              className={cn(
                "rounded-full px-2 py-0.5 text-xs font-medium",
                showUsedUp ? "bg-fg/[0.08] text-fg" : "bg-fg/[0.04] text-yolk",
              )}
            >
              {usedUpCount}
            </span>
          ) : null}
        </button>
        {showUsedUp ? (
          <p className="text-xs font-medium text-fg/45">Fully depleted items — click a row to see who used them and when.</p>
        ) : null}
      </div>

      {/* ── Egg Inventory Card ── */}
      {!showUsedUp && eggStock.totalEggs > 0 ? (
        <div className="space-y-4 rounded-lg border border-fg/[0.08] bg-tile p-5">
          <div className="flex flex-col items-center justify-between gap-5 sm:flex-row">
            <div className="flex items-center gap-4">
              <div className="flex h-16 w-16 items-center justify-center rounded-md bg-fg/[0.04] shadow-inner">
                <Egg className="h-8 w-8 text-fg-3" />
              </div>
              <div>
                <p className="mb-1 text-sm font-medium text-fg/80">Egg inventory (active batches)</p>
                <p className="text-5xl font-medium leading-tight text-fg">
                  {eggs.crates}
                  <span className="ml-1 text-2xl font-medium text-fg/80">crates</span>
                </p>
                {eggs.remainder > 0 ? <p className="mt-1 text-base font-medium text-fg">+ {eggs.remainder} eggs remaining</p> : null}
              </div>
            </div>
            <div className="text-right">
              <p className="mb-1 text-sm font-medium text-fg/80">Raw count</p>
              <p className="text-3xl font-medium text-fg">{eggStock.totalEggs.toLocaleString()}</p>
              <p className="text-sm font-medium text-fg/80">eggs from active layer batches</p>
            </div>
          </div>
          {eggStock.batches.length > 0 ? (
            <div className="overflow-hidden rounded-md border border-fg/[0.08] bg-fg/[0.04]">
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-fg/10">
                    <th className="px-4 py-2 text-left text-xs font-semibold text-fg/70">Batch</th>
                    <th className="px-4 py-2 text-right text-xs font-semibold text-fg/70">Stock</th>
                  </tr>
                </thead>
                <tbody>
                  {eggStock.batches.map((batch) => {
                    const display = eggDisplay(batch.eggsRemaining, eggsPerCrate);
                    return (
                      <tr key={batch.batchId} className="border-b border-fg/5 last:border-0">
                        <td className="px-4 py-2 font-medium text-fg">{batch.batchName}</td>
                        <td className="px-4 py-2 text-right font-medium text-fg">
                          {display.crates} {display.crates === 1 ? "crate" : "crates"}
                          {display.remainder > 0 ? ` / ${display.remainder} eggs` : ""}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          ) : null}
        </div>
      ) : null}

      {/* ── Summary Cards ── */}
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-5">
        {summary.map((card) => (
          <div key={card.label} className="flex items-center gap-2 rounded-md border border-fg/[0.08] bg-card p-3">
            <card.icon className={cn("h-5 w-5", card.color)} />
            <div>
              <p className="text-3xl font-medium leading-none text-fg">{card.value}</p>
              <p className="mt-1 text-sm font-medium text-fg/80">{card.label}</p>
            </div>
          </div>
        ))}
      </div>

      {/* ── Category Tables ── */}
      {loading ? (
        <div className="flex animate-pulse items-center justify-center py-16 text-sm text-fg/70">
          Loading {showUsedUp ? "used-up" : "active"} inventory…
        </div>
      ) : otherItems.length === 0 && (showUsedUp || eggStock.totalEggs === 0) ? (
        <div className="flex flex-col items-center justify-center gap-2 py-20">
          {showUsedUp ? <Archive className="h-12 w-12 text-fg/10" /> : <Package className="h-12 w-12 text-fg/10" />}
          <p className="text-sm text-fg/70">
            {showUsedUp ? "No used-up items yet." : "No inventory items in stock. Add your first item above."}
          </p>
        </div>
      ) : (
        Object.entries(grouped).map(([cat, catItems]) => {
          const meta = CATEGORY_META[cat] || CATEGORY_META["OTHER"];
          return (
            <div key={cat} className="space-y-2">
              <p className="ml-1 text-sm font-medium text-fg">{meta.label}</p>
              <div className={cn("overflow-hidden rounded-lg border bg-tile", meta.color)}>
                <table className="w-full text-sm">
                  <thead>
                    <tr className="border-b border-fg/10">
                      <th className="px-4 py-3 text-left text-sm font-semibold text-fg/80">Item</th>
                      <th className="px-4 py-3 text-right text-sm font-semibold text-fg/80">Stock</th>
                      <th className="px-4 py-3 text-right text-sm font-semibold text-fg/80">Cost/unit</th>
                      <th className="px-4 py-3 text-right text-sm font-semibold text-fg/80">Unit</th>
                      <th className="px-4 py-2" />
                    </tr>
                  </thead>
                  <tbody>
                    {catItems.map((item, idx) => {
                      const isMutatingItem = mutatingItemId === item.id;
                      const low = !showUsedUp && item.stockLevel <= 5;
                      return (
                        <tr
                          key={item.id}
                          onClick={() => onOpenItem(item.id)}
                          className={cn(
                            idx < catItems.length - 1 && "border-b border-fg/5",
                            "cursor-pointer transition-colors hover:bg-fg/5",
                            isMutatingItem && "animate-pulse bg-fg/[0.04]",
                          )}
                        >
                          <td className="px-4 py-2 font-medium text-fg">
                            <div className="flex items-center gap-2">
                              {item.itemName}
                              <History className="h-3.5 w-3.5 text-fg/25" aria-hidden />
                            </div>
                          </td>
                          <td
                            className={cn(
                              "px-4 py-3 text-right text-lg font-medium",
                              showUsedUp ? "text-neg" : item.stockLevel <= 5 ? "text-neg" : "text-accent",
                            )}
                          >
                            {showUsedUp ? (
                              <span className="text-sm font-medium">Used up</span>
                            ) : item.unit === "bags" ? (
                              <span>
                                {item.stockLevel} <span className="text-sm font-medium text-fg/60">bags</span>
                              </span>
                            ) : (
                              item.stockLevel.toLocaleString()
                            )}
                            {low ? <TrendingDown className="ml-2 inline h-4 w-4" /> : null}
                          </td>
                          <td className="px-4 py-3 text-right">
                            {item.costPerUnit != null ? (
                              <span className="text-base font-medium text-fg">{money(Number(item.costPerUnit))}</span>
                            ) : (
                              <span className="text-fg/60">—</span>
                            )}
                          </td>
                          <td className="px-4 py-2 text-right text-fg/70">{item.unit}</td>
                          <td className="px-4 py-2 text-right" onClick={(e) => e.stopPropagation()}>
                            <div className="flex items-center justify-end gap-2">
                              <WorkerStamp user={item.user} />
                              {canEdit && !showUsedUp ? (
                                <>
                                  <button
                                    type="button"
                                    aria-label="Edit item"
                                    title="Edit"
                                    onClick={() => openEdit(item)}
                                    className={quickButtonClass("edit")}
                                  >
                                    <Pencil {...QUICK_ICON} />
                                  </button>
                                  <button
                                    type="button"
                                    aria-label="Delete item"
                                    title="Delete"
                                    onClick={() => confirmDelete(item)}
                                    className={quickButtonClass("delete")}
                                  >
                                    <Trash2 {...QUICK_ICON} />
                                  </button>
                                </>
                              ) : null}
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          );
        })
      )}

      {/* ── Add / Edit Modal ── */}
      <Dialog isOpen={showForm} onOpenChange={(open) => !isPending && setShowForm(open)} busy={isPending} title={editing ? "Edit item" : "Add to stock"}>
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void handleSave();
          }}
          noValidate
          className="space-y-6"
        >
          <FormSection title="What is it">
            <Segmented
              label="Type of item"
              value={form.category}
              onChange={(cat: string) =>
                setForm((p) => ({
                  ...p,
                  category: cat,
                  unit: cat === "FEED" ? "bags" : cat === "VACCINE" ? "doses" : "units",
                }))
              }
              options={[
                { value: "FEED", label: "Feed" },
                { value: "MEDICINE", label: "Medicine" },
                { value: "VACCINE", label: "Vaccine" },
                { value: "OTHER", label: "Other" },
              ]}
            />

            <Input
              label="Item name"
              required
              value={form.itemName}
              onChange={(e) => setForm((p) => ({ ...p, itemName: e.target.value }))}
              placeholder="e.g. Layer mash, Tylosin 50"
            />

            {HEALTH_CATEGORIES.includes(form.category) ? (
              <Segmented
                label="How is it used"
                value={form.usageType}
                onChange={(usageType: string) =>
                  setForm((p) => (usageType === "ONE_TIME" ? { ...p, usageType: "ONE_TIME", stockLevel: "1" } : { ...p, usageType: "QUANTITY" }))
                }
                options={[
                  { value: "ONE_TIME", label: "Used once" },
                  { value: "QUANTITY", label: "Measured amount" },
                ]}
                hint={
                  form.usageType === "ONE_TIME"
                    ? "Stock stays at 1 and is used up when it is marked done on a flock."
                    : "Stock goes down by the amount used each time."
                }
              />
            ) : null}
          </FormSection>

          <FormSection title="How much">
            {form.category === "FEED" ? (
              <div className="space-y-2">
                <Input
                  label="Bags in stock"
                  type="number"
                  step="0.25"
                  min="0"
                  unit="bags"
                  value={form.stockLevel}
                  onChange={(e) => {
                    const val = e.target.value;
                    if (val === "" || Number(val) >= 0) setForm((p) => ({ ...p, stockLevel: val }));
                  }}
                  placeholder="0"
                />
                <div className="grid grid-cols-4 gap-2" role="group" aria-label="Add to the bags in stock">
                  {BAG_OPTIONS.map((opt) => (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() => setForm((p) => ({ ...p, stockLevel: String((parseFloat(p.stockLevel || "0") + opt.value).toFixed(2)) }))}
                      className="min-h-11 rounded-lg border border-fg/[0.14] bg-page px-1 text-sm font-medium text-fg-2 transition-colors duration-150 hover:border-fg/25 hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
                    >
                      + {opt.label.toLowerCase()}
                    </button>
                  ))}
                </div>
              </div>
            ) : (
              <FormRow alwaysInline>
                <Input
                  label="In stock"
                  type="number"
                  min="0"
                  value={form.stockLevel}
                  onChange={(e) => {
                    const val = e.target.value;
                    if (val === "" || Number(val) >= 0) setForm((p) => ({ ...p, stockLevel: val }));
                  }}
                  placeholder="0"
                />
                <Input
                  label="Counted in"
                  value={form.unit}
                  onChange={(e) => setForm((p) => ({ ...p, unit: e.target.value }))}
                  placeholder="e.g. vials"
                />
              </FormRow>
            )}
          </FormSection>

          <FormSection title="Cost">
            <Input
              label={`Cost for one ${form.category === "FEED" ? "bag" : (form.unit || "unit").replace(/s$/, "")}`}
              optional
              type="number"
              step="0.01"
              min="0"
              unit={currency}
              value={form.costPerUnit}
              onChange={(e) => {
                const val = e.target.value;
                if (val === "" || Number(val) >= 0) setForm((p) => ({ ...p, costPerUnit: val }));
              }}
              placeholder="0.00"
            />
            {Number(form.costPerUnit) > 0 && Number(form.stockLevel) > 0 ? (
              <FormSummary>
                <FormSummaryRow label="Value of this stock" value={money(Number(form.costPerUnit) * Number(form.stockLevel))} strong />
              </FormSummary>
            ) : null}
          </FormSection>

          <FormSection title="Supplier and payment">
            <Select
              label="Supplier"
              optional
              value={form.supplierId}
              onChange={(e) => {
                const val = e.target.value;
                if (val === "add_new") {
                  setShowSupplierModal(true);
                } else {
                  setForm((p) => ({ ...p, supplierId: val, ...(val === "onetime" ? { paymentPlan: "full" } : {}) }));
                }
              }}
            >
              <option value="">No supplier chosen</option>
              <option value="onetime">One-time supplier</option>
              {suppliers.map((sup) => (
                <option key={sup.id} value={sup.id}>
                  {sup.name}
                </option>
              ))}
              <option value="add_new">+ Add a new supplier</option>
            </Select>

            <Segmented
              label="How was it paid for"
              value={form.paymentPlan}
              onChange={(paymentPlan: string) => setForm((p) => ({ ...p, paymentPlan }))}
              disabled={form.supplierId === "onetime"}
              options={[
                { value: "full", label: "Paid in full" },
                { value: "installments", label: "Part paid" },
                { value: "none", label: "Not paid" },
              ]}
              hint={form.supplierId === "onetime" ? "A one-time supplier is always paid in full." : undefined}
            />

            {form.paymentPlan === "installments" ? (
              <Input
                label="Paid so far"
                type="number"
                step="0.01"
                min="0"
                unit={currency}
                value={form.amountPaid}
                onChange={(e) => {
                  const val = e.target.value;
                  if (val === "" || Number(val) >= 0) setForm((p) => ({ ...p, amountPaid: val }));
                }}
                placeholder="0.00"
              />
            ) : null}
          </FormSection>

          <FormActions>
            <Button variant="outline" onClick={() => setShowForm(false)} disabled={isPending}>
              Cancel
            </Button>
            <Button type="submit" variant="accent" isLoading={isPending} loadingText="Saving">
              {editing ? "Save changes" : "Add to stock"}
            </Button>
          </FormActions>
        </form>
      </Dialog>

      {/* ── Add Supplier Modal ── */}
      <Dialog isOpen={showSupplierModal} onOpenChange={setShowSupplierModal} title="Add a supplier">
        {showSupplierModal ? (
          <PartnerForm
            kind="SUPPLIER"
            currency={currency}
            onClose={() => setShowSupplierModal(false)}
            onSaved={(id) => {
              setForm((p) => ({ ...p, supplierId: id }));
              void refreshList();
              onChanged();
            }}
          />
        ) : null}
      </Dialog>

      <DeleteConfirmationDialog
        isOpen={showDeleteModal}
        onClose={() => setShowDeleteModal(false)}
        onConfirm={(reason) => void handleDelete(reason)}
        itemName={itemToDelete?.itemName ?? ""}
        isLoading={isPending}
      />
    </div>
  );
}

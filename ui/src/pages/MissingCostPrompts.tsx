// Ports of poultry-pms src/components/finance/MissingCostPrompt.tsx and
// MissingHealthCostPrompt.tsx: the Finance hub asks for what a flock cost to
// buy, then for the price of health stock added without one. The web's
// browser `confirm()` for "It cost nothing" is an in-app dialog here.

import { useState } from "react";
import { Pill, Plus, Syringe, Trash2 } from "lucide-react";
import type { MissingCostBatchView } from "../bindings/MissingCostBatchView";
import type { MissingCostHealthItemView } from "../bindings/MissingCostHealthItemView";
import { api, errorMessage } from "../lib/commands";
import { formatCurrency } from "../lib/format";
import {
  Button,
  ConfirmDialog,
  Dialog,
  FormActions,
  FormError,
  FormSection,
  FormSteps,
  FormSummary,
  FormSummaryRow,
  Input,
} from "../components/ui";
import { useToast } from "../components/toast";

function nonNegative(set: (v: string) => void) {
  return (e: React.ChangeEvent<HTMLInputElement>) => {
    const val = e.target.value;
    if (val === "" || Number(val) >= 0) set(val);
  };
}

export function MissingCostPrompt({
  batches,
  currency,
  onDone,
}: {
  batches: MissingCostBatchView[];
  currency: string;
  onDone: () => void;
}) {
  const toast = useToast();
  const format = (v: number) => formatCurrency(v, currency);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [isOpen, setIsOpen] = useState(batches.length > 0);
  const [confirmZero, setConfirmZero] = useState(false);
  const [costPerUnit, setCostPerUnit] = useState("");
  const [carriageInward, setCarriageInward] = useState("");
  const [otherExpenses, setOtherExpenses] = useState<Array<{ label: string; amount: number }>>([]);
  const [newExpenseLabel, setNewExpenseLabel] = useState("");
  const [newExpenseAmount, setNewExpenseAmount] = useState("");

  const currentBatch = batches[currentIndex];
  if (!currentBatch || !isOpen) return null;

  const handleAddOther = () => {
    if (newExpenseLabel && newExpenseAmount) {
      setOtherExpenses([...otherExpenses, { label: newExpenseLabel, amount: Number(newExpenseAmount) }]);
      setNewExpenseLabel("");
      setNewExpenseAmount("");
    }
  };

  const handleSubmit = async (isZero = false) => {
    setIsSubmitting(true);
    try {
      await api.batchFinancials({
        batchId: currentBatch.id,
        actualCost: String(isZero ? 0.001 : Number(costPerUnit) * currentBatch.initialCount),
        carriageInward: String(isZero ? 0 : Number(carriageInward)),
        otherExpenses: (isZero ? [] : otherExpenses).map((e) => ({ label: e.label, amount: String(e.amount) })),
      });
      if (currentIndex < batches.length - 1) {
        setCurrentIndex(currentIndex + 1);
        setCostPerUnit("");
        setCarriageInward("");
        setOtherExpenses([]);
      } else {
        setIsOpen(false);
        onDone();
      }
    } catch (err) {
      toast.error(errorMessage(err) || "The cost could not be saved. Try again.");
    } finally {
      setIsSubmitting(false);
    }
  };

  const purchaseTotal = Number(costPerUnit) > 0 ? Number(costPerUnit) * currentBatch.initialCount : 0;
  const otherTotal = otherExpenses.reduce((sum, exp) => sum + exp.amount, 0);
  const isLast = currentIndex >= batches.length - 1;

  return (
    <>
      <Dialog
        isOpen={isOpen}
        onOpenChange={() => {}}
        busy
        title="What did this flock cost?"
        description={`${currentBatch.batchName} has no buying cost yet. Add it so your profit is worked out correctly.`}
      >
        <form
          noValidate
          className="space-y-6"
          onSubmit={(event) => {
            event.preventDefault();
            handleSubmit(false);
          }}
        >
          {batches.length > 1 ? <FormSteps steps={batches.map((b) => ({ id: b.id, label: b.batchName }))} current={currentIndex} /> : null}

          <FormSection title="Buying the birds">
            <Input
              label="Price for one"
              placeholder="0.00"
              type="number"
              min="0"
              step="0.01"
              unit={currency}
              hint={`${currentBatch.initialCount.toLocaleString()} in this flock`}
              value={costPerUnit}
              onChange={nonNegative(setCostPerUnit)}
            />
            <Input
              label="Transport"
              optional
              placeholder="0.00"
              type="number"
              min="0"
              step="0.01"
              unit={currency}
              value={carriageInward}
              onChange={nonNegative(setCarriageInward)}
            />
          </FormSection>

          <FormSection title="Other costs" hint="e.g. loading or an agent fee.">
            {otherExpenses.length > 0 ? (
              <ul className="divide-y divide-fg/[0.06] rounded-xl border border-fg/[0.08] bg-tile">
                {otherExpenses.map((exp, i) => (
                  <li key={i} className="flex min-h-12 items-center justify-between gap-3 py-1 pl-3.5 pr-1 text-sm">
                    <span className="min-w-0 truncate text-fg">{exp.label}</span>
                    <span className="flex shrink-0 items-center gap-1">
                      <span className="font-medium tabular-nums text-fg">{format(exp.amount)}</span>
                      <button
                        type="button"
                        aria-label={`Remove ${exp.label}`}
                        onClick={() => setOtherExpenses(otherExpenses.filter((_, j) => j !== i))}
                        className="flex h-11 w-11 items-center justify-center rounded-lg text-fg-3 transition-colors duration-150 hover:bg-neg-solid/10 hover:text-neg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
                      >
                        <Trash2 className="h-4 w-4" strokeWidth={1.75} />
                      </button>
                    </span>
                  </li>
                ))}
              </ul>
            ) : null}
            <div className="grid grid-cols-[minmax(0,1fr)_7.5rem] items-end gap-3">
              <Input label="What for" placeholder="e.g. Loading" value={newExpenseLabel} onChange={(e) => setNewExpenseLabel(e.target.value)} />
              <Input label="Amount" placeholder="0.00" type="number" min="0" value={newExpenseAmount} onChange={nonNegative(setNewExpenseAmount)} />
            </div>
            <Button variant="outline" onClick={handleAddOther} disabled={!newExpenseLabel || !newExpenseAmount} className="w-full">
              <Plus className="h-4 w-4" strokeWidth={1.75} />
              Add this cost
            </Button>
          </FormSection>

          <FormSummary>
            <FormSummaryRow
              label={`Birds (${currentBatch.initialCount.toLocaleString()} × ${format(Number(costPerUnit) || 0)})`}
              value={format(purchaseTotal)}
            />
            <FormSummaryRow label="Transport" value={format(Number(carriageInward) || 0)} />
            {otherExpenses.length > 0 ? <FormSummaryRow label="Other costs" value={format(otherTotal)} /> : null}
            <FormSummaryRow label="Total paid" value={format(purchaseTotal + (Number(carriageInward) || 0) + otherTotal)} strong />
          </FormSummary>

          <FormActions>
            <Button variant="outline" onClick={() => setConfirmZero(true)} disabled={isSubmitting}>
              It cost nothing
            </Button>
            <Button
              type="submit"
              variant="accent"
              isLoading={isSubmitting}
              loadingText="Saving"
              disabled={!costPerUnit || Number(costPerUnit) <= 0}
            >
              {isLast ? "Save" : "Save and next flock"}
            </Button>
          </FormActions>
        </form>
      </Dialog>
      <ConfirmDialog
        isOpen={confirmZero}
        onClose={() => setConfirmZero(false)}
        onConfirm={() => {
          setConfirmZero(false);
          handleSubmit(true);
        }}
        title="It cost nothing?"
        message="Did this flock really cost nothing? You will not be asked about it again."
        confirmLabel="It cost nothing"
      />
    </>
  );
}

export function MissingHealthCostPrompt({
  items,
  currency,
  onDone,
}: {
  items: MissingCostHealthItemView[];
  currency: string;
  onDone: () => void;
}) {
  const [index, setIndex] = useState(0);
  const [isOpen, setIsOpen] = useState(items.length > 0);
  const [cost, setCost] = useState("");
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const current = items[index];
  if (!current || !isOpen) return null;

  const isVaccine = current.kind === "VACCINE";
  const stockLevel = Number(current.stockLevel);
  const numericCost = Number(cost);
  const total = numericCost > 0 ? numericCost * stockLevel : 0;

  const advance = () => {
    if (index < items.length - 1) {
      setIndex(index + 1);
      setCost("");
    } else {
      setIsOpen(false);
      onDone();
    }
  };

  const handleSave = async () => {
    setError(null);
    setIsSubmitting(true);
    try {
      await api.healthItemCost(current.id, String(numericCost));
      advance();
    } catch (err) {
      setError(errorMessage(err) || "The price could not be saved. Try again.");
    } finally {
      setIsSubmitting(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={setIsOpen}
      title="What did this cost?"
      description={`${current.itemName} was added to stock without a price. Add it so your health spending is counted.`}
    >
      <form
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          handleSave();
        }}
      >
        {items.length > 1 ? <FormSteps steps={items.map((item) => ({ id: item.id, label: item.itemName }))} current={index} /> : null}

        <div className="flex items-center gap-3 rounded-xl border border-fg/[0.08] bg-tile p-3.5">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-fg/[0.06] text-fg-2">
            {isVaccine ? <Syringe className="h-5 w-5" strokeWidth={1.5} /> : <Pill className="h-5 w-5" strokeWidth={1.5} />}
          </span>
          <div className="min-w-0">
            <p className="truncate text-sm font-semibold text-fg">{current.itemName}</p>
            <p className="text-[13px] text-fg-3">
              {isVaccine ? "Vaccine" : "Medicine"} · {stockLevel} {current.unit} in stock
            </p>
          </div>
        </div>

        <Input
          label={`Price for one ${(current.unit || "unit").replace(/s$/, "")}`}
          placeholder="0.00"
          type="number"
          min="0"
          step="any"
          unit={currency}
          value={cost}
          onChange={nonNegative(setCost)}
          hint={stockLevel <= 0 ? "None left in stock, but the cost is still recorded." : undefined}
        />

        {total > 0 ? (
          <FormSummary>
            <FormSummaryRow label="Value of this stock" value={formatCurrency(total, currency)} strong />
          </FormSummary>
        ) : null}

        <FormError>{error}</FormError>

        <FormActions note="Skip and you will be asked again next time.">
          <Button variant="outline" onClick={() => setIsOpen(false)}>
            Skip for now
          </Button>
          <Button type="submit" variant="accent" isLoading={isSubmitting} loadingText="Saving" disabled={!cost || numericCost < 0}>
            {index < items.length - 1 ? "Save and next" : "Save"}
          </Button>
        </FormActions>
      </form>
    </Dialog>
  );
}

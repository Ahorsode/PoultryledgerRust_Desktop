// Port of poultry-pms src/components/modals/FinancialInitializationModal.tsx:
// opens right after a flock is added and asks what it cost. Skipping is fine;
// the Finance hub asks again (MissingCostPrompts.tsx).

import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { Button, Dialog, FormActions, FormSection, FormSummary, FormSummaryRow, Input } from "../components/ui";
import { useToast } from "../components/toast";
import { api, errorMessage } from "../lib/commands";
import { formatCurrency } from "../lib/format";

export type NewFlock = { id: string; name: string; quantity: number };

export function FlockCostDialog({
  flock,
  currency,
  onClose,
  onSaved,
}: {
  flock: NewFlock;
  currency: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const money = (v: number) => formatCurrency(v, currency);
  const [costPerUnit, setCostPerUnit] = useState("0");
  const [carriageCost, setCarriageCost] = useState("0");
  const [otherExpenses, setOtherExpenses] = useState<{ label: string; amount: string }[]>([]);
  const [saving, setSaving] = useState(false);

  const num = (v: string) => Number(v) || 0;
  const birdsTotal = num(costPerUnit) * flock.quantity;
  const otherTotal = otherExpenses.reduce((sum, exp) => sum + num(exp.amount), 0);
  const grandTotal = birdsTotal + num(carriageCost) + otherTotal;

  const updateOther = (index: number, patch: Partial<{ label: string; amount: string }>) =>
    setOtherExpenses(otherExpenses.map((exp, i) => (i === index ? { ...exp, ...patch } : exp)));

  async function save(event: React.FormEvent) {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    try {
      await api.batchFinancials({
        batchId: flock.id,
        actualCost: String(birdsTotal),
        carriageInward: String(num(carriageCost)),
        otherExpenses: otherExpenses.map((exp) => ({ label: exp.label, amount: String(num(exp.amount)) })),
      });
      toast.success("Flock costs saved");
      onSaved();
    } catch (err) {
      toast.error(errorMessage(err) || "The costs could not be saved. Try again.");
      setSaving(false);
    }
  }

  return (
    <Dialog
      isOpen
      onOpenChange={(open) => !open && !saving && onClose()}
      busy={saving}
      title="What did this flock cost?"
      description={`${flock.name}: record what you paid so your profit is worked out correctly.`}
    >
      <form onSubmit={save} noValidate className="space-y-6">
        <FormSection title="Buying the birds">
          <Input
            label="Price for one"
            type="number"
            min="0"
            step="0.01"
            unit={currency}
            placeholder="e.g. 12.50"
            hint={`${flock.quantity.toLocaleString()} in this flock`}
            value={costPerUnit}
            onChange={(e) => setCostPerUnit(e.target.value)}
            onFocus={(e) => e.target.select()}
            disabled={saving}
          />
          <Input
            label="Transport"
            optional
            type="number"
            min="0"
            step="0.01"
            unit={currency}
            placeholder="e.g. 200"
            value={carriageCost}
            onChange={(e) => setCarriageCost(e.target.value)}
            onFocus={(e) => e.target.select()}
            disabled={saving}
          />
        </FormSection>

        <FormSection title="Other costs" hint="Anything else you paid to bring this flock in, such as an agent fee.">
          {otherExpenses.length > 0 ? (
            <ul className="space-y-3">
              {otherExpenses.map((exp, i) => (
                <li
                  key={i}
                  className="grid grid-cols-[minmax(0,1fr)_10rem_auto] items-end gap-3 rounded-xl border border-fg/[0.08] bg-tile p-3"
                >
                  <Input
                    label="What for"
                    placeholder="e.g. Agent fee"
                    value={exp.label}
                    onChange={(e) => updateOther(i, { label: e.target.value })}
                    disabled={saving}
                  />
                  <Input
                    label="Amount"
                    type="number"
                    min="0"
                    step="0.01"
                    unit={currency}
                    placeholder="0"
                    value={exp.amount}
                    onChange={(e) => updateOther(i, { amount: e.target.value })}
                    disabled={saving}
                  />
                  <button
                    type="button"
                    aria-label={`Remove cost ${i + 1}`}
                    onClick={() => setOtherExpenses(otherExpenses.filter((_, j) => j !== i))}
                    disabled={saving}
                    className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg border border-neg/30 bg-neg/10 text-neg transition-colors duration-150 hover:bg-neg/20 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60 disabled:cursor-not-allowed disabled:opacity-50"
                  >
                    <Trash2 className="h-5 w-5" strokeWidth={1.75} />
                  </button>
                </li>
              ))}
            </ul>
          ) : null}
          <Button
            variant="outline"
            onClick={() => setOtherExpenses([...otherExpenses, { label: "", amount: "" }])}
            disabled={saving}
            className="w-full"
          >
            <Plus className="h-4 w-4" strokeWidth={1.75} />
            Add another cost
          </Button>
        </FormSection>

        <FormSummary>
          <FormSummaryRow label={`Birds (${flock.quantity.toLocaleString()} × ${money(num(costPerUnit))})`} value={money(birdsTotal)} />
          <FormSummaryRow label="Transport" value={money(num(carriageCost))} />
          {otherExpenses.length > 0 ? <FormSummaryRow label="Other costs" value={money(otherTotal)} /> : null}
          <FormSummaryRow label="Total paid" value={money(grandTotal)} strong />
        </FormSummary>

        <FormActions>
          <Button variant="outline" onClick={onClose} disabled={saving}>
            Skip for now
          </Button>
          <Button type="submit" variant="accent" isLoading={saving} loadingText="Saving">
            Save costs
          </Button>
        </FormActions>
      </form>
    </Dialog>
  );
}

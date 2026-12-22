// Port of poultry-pms src/app/dashboard/finance (page.tsx, FinanceHubClient.tsx):
// one ledger of manual entries and the expenses logged elsewhere, what is
// still owed, and the prompts for costs nobody has entered yet.
//
// Not here: the narrow-screen card list (the desktop window always shows the
// table) and the FINANCE plan gate (a local profile has no plan). After a save
// the page reloads the ledger, so a split expense reads as the stored expense
// ("Operational", paid) straight away; the web shows the form's values until
// the next visit.

import { useState } from "react";
import type { FormEvent } from "react";
import {
  AlertTriangle,
  ArrowDownRight,
  ArrowUpRight,
  Check,
  CheckCircle2,
  Clock,
  GitBranch,
  Plus,
  Search,
  Trash2,
  XCircle,
} from "lucide-react";
import type { FinanceData } from "../bindings/FinanceData";
import type { LedgerEntryView } from "../bindings/LedgerEntryView";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
import { toLocalDateTimeInputValue } from "../lib/ledger-allocation";
import {
  Button,
  Dialog,
  FormActions,
  FormError,
  FormRow,
  FormSection,
  FormSummary,
  FormSummaryRow,
  Input,
  MoreDetails,
  QUICK_ICON,
  Segmented,
  Select,
  Textarea,
  fieldStyles,
  quickButtonClass,
} from "../components/ui";
import { MissingCostPrompt, MissingHealthCostPrompt } from "./MissingCostPrompts";
import { SpecifyAllocationDialog, type SavedAllocation } from "./SpecifyAllocationDialog";

const REVENUE_CATEGORIES = ["Egg Wholesale Revenue", "Broiler Sales", "Manure Sales", "Other Revenue"];
const OPEX_CATEGORIES = [
  "Feed Purchases",
  "Flock Vaccines & Medication",
  "Day-Old Chicks Purchase",
  "Labor & Salaries",
  "Utilities",
  "Transport",
  "Other OpEx",
];
const CAPEX_CATEGORIES = ["Equipment & Maintenance", "Infrastructure & Setup", "Other CapEx"];
const EXPENSE_CATEGORIES = [...OPEX_CATEGORIES, ...CAPEX_CATEGORIES];
const PAYMENT_METHODS = ["Cash", "Mobile Money", "Bank Transfer", "Card"];

/** Ledger rows drawn at first and per "Show more"; totals, search and filters still use every row. */
const LEDGER_PAGE_SIZE = 50;

type EntryType = "REVENUE" | "EXPENSE";
type PayStatus = "PAID" | "UNPAID" | "PARTIALLY_PAID";

export function statusLabel(status: string) {
  if (status === "PAID") return "Paid";
  if (status === "UNPAID") return "Unpaid";
  if (status === "PARTIALLY_PAID") return "Partially paid";
  const text = String(status || "").replace(/_/g, " ").toLowerCase();
  return text.charAt(0).toUpperCase() + text.slice(1);
}

const mediumDate = (d: string) => new Date(d).toLocaleDateString(undefined, { dateStyle: "medium" });

function emptyForm() {
  return {
    type: "EXPENSE" as EntryType,
    category: EXPENSE_CATEGORIES[0],
    amount: "",
    paymentStatus: "PAID" as PayStatus,
    paymentMethod: "Cash",
    referenceNum: "",
    transactionDate: toLocalDateTimeInputValue(),
    description: "",
  };
}

const card = "relative overflow-hidden rounded-xl border border-fg/[0.08] bg-card";

export default function FinancePage({
  data,
  currency,
  canEdit,
  onChanged,
}: {
  data: FinanceData;
  currency: string;
  canEdit: boolean;
  onChanged: () => void;
}) {
  const format = (v: number | string) => formatCurrency(v, currency);
  const transactions = data.ledger;

  const [isAddOpen, setIsAddOpen] = useState(false);
  const [isSettleOpen, setIsSettleOpen] = useState(false);
  const [isDeleteOpen, setIsDeleteOpen] = useState(false);
  const [selectedTx, setSelectedTx] = useState<LedgerEntryView | null>(null);
  const [mutationMode, setMutationMode] = useState<"add" | "settle" | "delete" | null>(null);
  const [errorMsg, setErrorMsg] = useState("");
  const [formData, setFormData] = useState(emptyForm);
  const [savedAllocation, setSavedAllocation] = useState<SavedAllocation | null>(null);
  const [isAllocationOpen, setIsAllocationOpen] = useState(false);
  const [settleRef, setSettleRef] = useState("");
  const [deleteReason, setDeleteReason] = useState("");
  const [searchTerm, setSearchTerm] = useState("");
  const [filterType, setFilterType] = useState<"ALL" | EntryType>("ALL");
  const [filterStatus, setFilterStatus] = useState("ALL");

  const totalRevenue = transactions.filter((t) => t.type === "REVENUE").reduce((sum, t) => sum + Number(t.amount), 0);
  const totalExpense = transactions.filter((t) => t.type === "EXPENSE").reduce((sum, t) => sum + Number(t.amount), 0);
  const netPosition = totalRevenue - totalExpense;
  const outstanding = transactions.filter((t) => t.paymentStatus !== "PAID");

  const handleTypeChange = (type: EntryType) =>
    setFormData((prev) => ({ ...prev, type, category: type === "REVENUE" ? REVENUE_CATEGORIES[0] : EXPENSE_CATEGORIES[0] }));

  async function handleAddSubmit(e: FormEvent) {
    e.preventDefault();
    if (mutationMode) return;
    setMutationMode("add");
    setErrorMsg("");
    const amt = parseFloat(formData.amount);
    if (isNaN(amt) || amt <= 0) {
      setErrorMsg("Please enter a valid amount greater than 0");
      setMutationMode(null);
      return;
    }
    try {
      await api.ledgerCreate({
        ...formData,
        amount: String(amt),
        currency,
        allocationMode: savedAllocation?.allocationMode,
        allocations: savedAllocation?.allocations.map((a) => ({
          batchId: a.batchId,
          percentage: a.percentage == null ? undefined : String(a.percentage),
          amount: a.amount == null ? undefined : String(a.amount),
        })),
      });
      setIsAddOpen(false);
      setSavedAllocation(null);
      setFormData(emptyForm());
      onChanged();
    } catch (err) {
      setErrorMsg(errorMessage(err) || "Failed to create transaction");
    } finally {
      setMutationMode(null);
    }
  }

  async function handleSettleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!selectedTx || mutationMode) return;
    setMutationMode("settle");
    setErrorMsg("");
    try {
      await api.ledgerSettle(selectedTx.id, settleRef, currency);
      setIsSettleOpen(false);
      setSettleRef("");
      setSelectedTx(null);
      onChanged();
    } catch (err) {
      setErrorMsg(errorMessage(err) || "Failed to settle transaction");
    } finally {
      setMutationMode(null);
    }
  }

  async function handleDeleteSubmit(e: FormEvent) {
    e.preventDefault();
    if (!selectedTx || mutationMode) return;
    setMutationMode("delete");
    setErrorMsg("");
    try {
      await api.ledgerDelete(selectedTx.id, deleteReason);
      setIsDeleteOpen(false);
      setDeleteReason("");
      setSelectedTx(null);
      onChanged();
    } catch (err) {
      setErrorMsg(errorMessage(err) || "Failed to delete transaction");
    } finally {
      setMutationMode(null);
    }
  }

  const filterKey = `${searchTerm}|${filterType}|${filterStatus}`;
  const [shownRows, setShownRows] = useState({ filterKey, count: LEDGER_PAGE_SIZE });
  const visibleCount = shownRows.filterKey === filterKey ? shownRows.count : LEDGER_PAGE_SIZE;
  const needle = searchTerm.toLowerCase();
  const filteredTransactions = transactions.filter((t) => {
    const matchesSearch =
      t.category.toLowerCase().includes(needle) ||
      (t.description && t.description.toLowerCase().includes(needle)) ||
      (t.referenceNum && t.referenceNum.toLowerCase().includes(needle));
    const matchesType = filterType === "ALL" ? true : t.type === filterType;
    const matchesStatus = filterStatus === "ALL" ? true : t.paymentStatus === filterStatus;
    return matchesSearch && matchesType && matchesStatus;
  });
  const visibleTransactions = filteredTransactions.slice(0, visibleCount);

  const openSettle = (tx: LedgerEntryView) => {
    setSelectedTx(tx);
    setErrorMsg("");
    setIsSettleOpen(true);
  };
  const openDelete = (tx: LedgerEntryView) => {
    setSelectedTx(tx);
    setErrorMsg("");
    setIsDeleteOpen(true);
  };

  return (
    <div className="mx-auto max-w-7xl space-y-5 p-5">
      {canEdit && data.missingCostBatches.length > 0 ? (
        <MissingCostPrompt batches={data.missingCostBatches} currency={currency} onDone={onChanged} />
      ) : null}
      {canEdit && data.missingCostBatches.length === 0 && data.missingHealthCosts.length > 0 ? (
        <MissingHealthCostPrompt items={data.missingHealthCosts} currency={currency} onDone={onChanged} />
      ) : null}

      <div className="space-y-6">
        <div className="flex flex-col justify-between gap-4 px-1 md:flex-row md:items-end">
          <div>
            <h1 className="text-3xl font-semibold leading-tight text-fg">Finance</h1>
            <p className="mt-2 text-sm text-fg-2">Every sale, expense and balance owed, in one ledger</p>
          </div>
          {canEdit ? (
            <Button
              variant="primary"
              onClick={() => {
                setErrorMsg("");
                setIsAddOpen(true);
              }}
            >
              <Plus className="h-4 w-4" strokeWidth={1.5} />
              New entry
            </Button>
          ) : null}
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
          <div className="min-w-0 rounded-xl border border-fg/[0.08] bg-card p-5">
            <p className="flex items-center gap-2 text-sm text-fg-2">
              <span className="h-1.5 w-1.5 rounded-full bg-accent" />
              Revenue
            </p>
            <p className="mt-2 truncate text-3xl font-medium leading-none tabular-nums text-fg">{format(totalRevenue)}</p>
            <p className="mt-2 font-mono text-xs text-fg-3">All income in the ledger</p>
          </div>
          <div className="min-w-0 rounded-xl border border-fg/[0.08] bg-card p-5">
            <p className="flex items-center gap-2 text-sm text-fg-2">
              <span className="h-1.5 w-1.5 rounded-full bg-clay" />
              Expenses
            </p>
            <p className="mt-2 truncate text-3xl font-medium leading-none tabular-nums text-fg">{format(totalExpense)}</p>
            <p className="mt-2 font-mono text-xs text-fg-3">Operating and capital costs</p>
          </div>
          <div className="min-w-0 rounded-xl border border-fg/[0.08] bg-card p-5">
            <p className="text-sm text-fg-2">{netPosition >= 0 ? "Net profit" : "Net deficit"}</p>
            <p className={cn("mt-2 truncate text-3xl font-medium leading-none tabular-nums", netPosition >= 0 ? "text-accent" : "text-neg")}>
              {format(netPosition)}
            </p>
            <p className="mt-2 font-mono text-xs text-fg-3">Revenue minus expenses</p>
          </div>
        </div>

        <div className={card}>
          <div className="flex flex-col gap-3 p-4 md:flex-row md:items-end md:justify-between">
            <div className="relative md:w-80">
              <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-fg-3" strokeWidth={1.75} />
              <input
                aria-label="Search entries"
                type="search"
                placeholder="Search"
                value={searchTerm}
                onChange={(e) => setSearchTerm(e.target.value)}
                className={cn(fieldStyles.control, "pl-10")}
              />
            </div>
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
              <div role="radiogroup" aria-label="Show" className="inline-flex gap-1 rounded-lg border border-fg/[0.08] bg-card p-1">
                {(
                  [
                    ["ALL", "All"],
                    ["REVENUE", "Money in"],
                    ["EXPENSE", "Money out"],
                  ] as const
                ).map(([value, label]) => (
                  <button
                    key={value}
                    type="button"
                    role="radio"
                    aria-checked={filterType === value}
                    onClick={() => setFilterType(value)}
                    className={cn(
                      "inline-flex h-8 items-center rounded-lg px-3 text-[13px] transition-colors",
                      filterType === value ? "bg-accent font-semibold text-accent-fg shadow-sm" : "text-fg-2 hover:bg-fg/[0.04] hover:text-fg",
                    )}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <select
                aria-label="Paid status"
                value={filterStatus}
                onChange={(e) => setFilterStatus(e.target.value)}
                className={cn(fieldStyles.control, "sm:w-44")}
              >
                <option value="ALL">Any status</option>
                <option value="PAID">Paid</option>
                <option value="UNPAID">Not paid</option>
                <option value="PARTIALLY_PAID">Part paid</option>
              </select>
            </div>
          </div>
        </div>

        <div className={card}>
          <div className="flex items-center justify-between border-b border-fg/[0.08] px-5 py-4">
            <h3 className="text-lg font-medium text-fg">Outstanding balances</h3>
            <span className="font-mono text-xs tabular-nums text-fg-3">{outstanding.length} open</span>
          </div>
          <div className="overflow-x-auto">
            {outstanding.length === 0 ? (
              <div className="p-8 text-center text-xs font-medium text-fg-3">Nothing outstanding</div>
            ) : (
              <table className="w-full border-collapse text-left">
                <thead>
                  <tr className="border-b border-fg/5 bg-fg/5 text-xs font-medium text-fg-3">
                    <th className="px-6 py-3">Due date</th>
                    <th className="px-4 py-3">Type</th>
                    <th className="px-4 py-3">Category</th>
                    <th className="px-4 py-3">Reference</th>
                    <th className="px-4 py-3">Status</th>
                    <th className="px-6 py-3 text-right">Amount</th>
                    {canEdit ? <th className="px-6 py-3 text-center">Quick action</th> : null}
                  </tr>
                </thead>
                <tbody className="divide-y divide-fg/5">
                  {outstanding.map((tx) => (
                    <tr
                      key={tx.id}
                      onClick={() => canEdit && openSettle(tx)}
                      className="group cursor-pointer transition-colors hover:bg-fg/[0.04]"
                      title="Click to quickly settle transaction"
                    >
                      <td className="px-6 py-4 text-xs font-medium text-fg">{mediumDate(tx.transactionDate)}</td>
                      <td className="px-4 py-4 text-xs font-medium">
                        <span className={cn("inline-flex items-center gap-1", tx.type === "REVENUE" ? "text-fg" : "text-yolk")}>
                          {tx.type === "REVENUE" ? <ArrowUpRight className="h-4 w-4" /> : <ArrowDownRight className="h-4 w-4" />}
                          {tx.type === "REVENUE" ? "Receivable" : "Payable"}
                        </span>
                      </td>
                      <td className="max-w-[150px] truncate px-4 py-4 text-xs font-medium text-fg">{tx.category}</td>
                      <td className="px-4 py-4 font-mono text-xs font-medium text-fg-3">{tx.referenceNum || "—"}</td>
                      <td className="px-4 py-4 text-xs">
                        <span
                          className={cn(
                            "inline-flex items-center gap-1 rounded-full border border-fg/[0.08] bg-fg/[0.04] px-2.5 py-1 text-xs font-medium",
                            tx.paymentStatus === "UNPAID" ? "text-neg" : "text-yolk",
                          )}
                        >
                          <AlertTriangle className="h-3 w-3" />
                          {statusLabel(tx.paymentStatus)}
                        </span>
                      </td>
                      <td className={cn("px-6 py-4 text-right text-sm font-medium", tx.type === "REVENUE" ? "text-fg" : "text-yolk")}>
                        {format(tx.amount)}
                      </td>
                      {canEdit ? (
                        <td className="px-6 py-4 text-center">
                          <span className="inline-flex items-center gap-1 rounded border border-fg/[0.08] bg-fg/[0.04] px-2.5 py-1 text-xs font-medium text-fg transition-colors group-hover:bg-fg/[0.08] group-hover:text-fg">
                            <Check className="h-3.5 w-3.5" />
                            Settle
                          </span>
                        </td>
                      ) : null}
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>

        <div className={card}>
          <div className="flex items-center justify-between border-b border-fg/[0.08] px-5 py-4">
            <h3 className="text-lg font-medium text-fg">All transactions</h3>
            <span className="font-mono text-xs tabular-nums text-fg-3">
              {filteredTransactions.length} {filteredTransactions.length === 1 ? "entry" : "entries"}
            </span>
          </div>
          <div className="overflow-x-auto">
            {filteredTransactions.length === 0 ? (
              <div className="p-12 text-center text-sm font-medium text-fg-3">No financial ledger records found matching current criteria.</div>
            ) : (
              <>
                <table className="w-full border-collapse text-left">
                  <thead>
                    <tr className="border-b border-fg/5 bg-fg/5 text-xs font-medium text-fg-3">
                      <th className="px-6 py-3">Date</th>
                      <th className="px-4 py-3">Type</th>
                      <th className="px-4 py-3">Category</th>
                      <th className="px-4 py-3">Method</th>
                      <th className="px-4 py-3">Reference</th>
                      <th className="px-4 py-3">Status</th>
                      <th className="px-6 py-3 text-right">Amount</th>
                      {canEdit ? <th className="px-6 py-3 text-center">Actions</th> : null}
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-fg/5">
                    {visibleTransactions.map((tx) => (
                      <tr key={tx.id} className="group transition-colors hover:bg-fg/5">
                        <td className="px-6 py-4 text-xs font-medium text-fg">{mediumDate(tx.transactionDate)}</td>
                        <td className="px-4 py-4 text-xs font-medium">
                          <span className={cn("inline-flex items-center gap-1", tx.type === "REVENUE" ? "text-accent" : "text-neg")}>
                            {tx.type === "REVENUE" ? <ArrowUpRight className="h-4 w-4" /> : <ArrowDownRight className="h-4 w-4" />}
                            {tx.type === "REVENUE" ? "Revenue" : "Expense"}
                          </span>
                        </td>
                        <td className="max-w-[150px] truncate px-4 py-4 text-xs font-medium text-fg" title={tx.category}>
                          {tx.category}
                        </td>
                        <td className="px-4 py-4 text-xs font-medium text-fg-2">{tx.paymentMethod}</td>
                        <td className="px-4 py-4 font-mono text-xs font-medium text-fg-3" title={tx.referenceNum || ""}>
                          {tx.referenceNum || "—"}
                        </td>
                        <td className="px-4 py-4 text-xs">
                          <span
                            className={cn(
                              "inline-flex items-center gap-1 rounded-full border border-fg/[0.08] bg-fg/[0.04] px-2.5 py-1 text-xs font-medium",
                              tx.paymentStatus === "PAID" ? "text-accent" : tx.paymentStatus === "UNPAID" ? "text-neg" : "text-yolk",
                            )}
                          >
                            {tx.paymentStatus === "PAID" ? <CheckCircle2 className="h-3 w-3" /> : null}
                            {tx.paymentStatus === "UNPAID" ? <AlertTriangle className="h-3 w-3" /> : null}
                            {tx.paymentStatus === "PARTIALLY_PAID" ? <Clock className="h-3 w-3" /> : null}
                            {statusLabel(tx.paymentStatus)}
                          </span>
                        </td>
                        <td className={cn("px-6 py-4 text-right text-sm font-medium", tx.type === "REVENUE" ? "text-accent" : "text-neg")}>
                          {`${tx.type === "REVENUE" ? "+" : "-"}${format(tx.amount)}`}
                        </td>
                        {canEdit ? (
                          <td className="px-6 py-4 text-center">
                            {tx.source === "EXPENSE" ? (
                              <span
                                className="inline-flex items-center gap-1 rounded border border-fg/[0.08] bg-raised px-2.5 py-1 text-xs font-medium text-fg-3"
                                title="Auto-logged operational expense — manage it from inventory, health, or the source module"
                              >
                                Auto-logged
                              </span>
                            ) : (
                              <div className="flex items-center justify-center gap-2">
                                {tx.paymentStatus !== "PAID" ? (
                                  <button
                                    type="button"
                                    onClick={() => openSettle(tx)}
                                    className="flex items-center gap-1 rounded border border-fg/[0.08] bg-fg/[0.04] px-2.5 py-1 text-xs font-medium text-fg transition-colors hover:bg-fg/[0.08] hover:text-fg"
                                    title="Settle outstanding balance"
                                  >
                                    <Check className="h-3.5 w-3.5" />
                                    Settle
                                  </button>
                                ) : null}
                                <button
                                  type="button"
                                  aria-label="Delete transaction (soft)"
                                  onClick={() => openDelete(tx)}
                                  className={quickButtonClass("delete")}
                                  title="Delete transaction (soft)"
                                >
                                  <Trash2 {...QUICK_ICON} />
                                </button>
                              </div>
                            )}
                          </td>
                        ) : null}
                      </tr>
                    ))}
                  </tbody>
                </table>
                {filteredTransactions.length > visibleTransactions.length ? (
                  <div className="flex items-center justify-between gap-2 border-t border-fg/[0.08] px-5 py-4">
                    <span className="font-mono text-xs tabular-nums text-fg-3">
                      Showing {visibleTransactions.length} of {filteredTransactions.length}
                    </span>
                    <Button variant="outline" onClick={() => setShownRows({ filterKey, count: visibleCount + LEDGER_PAGE_SIZE })}>
                      Show {Math.min(LEDGER_PAGE_SIZE, filteredTransactions.length - visibleTransactions.length)} more
                    </Button>
                  </div>
                ) : null}
              </>
            )}
          </div>
        </div>

        <Dialog
          isOpen={isAddOpen}
          onOpenChange={(open) => mutationMode !== "add" && setIsAddOpen(open)}
          busy={mutationMode === "add"}
          title="Add money in or out"
        >
          <form onSubmit={handleAddSubmit} className="space-y-6">
            <FormError>{errorMsg}</FormError>

            <Segmented
              label="Is this money in or money out"
              value={formData.type}
              onChange={handleTypeChange}
              options={[
                { value: "REVENUE", label: "Money in", icon: <ArrowUpRight className="h-4 w-4" strokeWidth={1.75} /> },
                { value: "EXPENSE", label: "Money out", icon: <ArrowDownRight className="h-4 w-4" strokeWidth={1.75} /> },
              ]}
            />

            <FormSection title="What and how much">
              <Select
                label={formData.type === "REVENUE" ? "Where it came from" : "What it was for"}
                value={formData.category}
                onChange={(e) => setFormData((prev) => ({ ...prev, category: e.target.value }))}
              >
                {formData.type === "REVENUE" ? (
                  <optgroup label="Money in">
                    {REVENUE_CATEGORIES.map((c) => (
                      <option key={c} value={c}>
                        {c}
                      </option>
                    ))}
                  </optgroup>
                ) : (
                  <>
                    <optgroup label="Running costs">
                      {OPEX_CATEGORIES.map((c) => (
                        <option key={c} value={c}>
                          {c}
                        </option>
                      ))}
                    </optgroup>
                    <optgroup label="Equipment and buildings">
                      {CAPEX_CATEGORIES.map((c) => (
                        <option key={c} value={c}>
                          {c}
                        </option>
                      ))}
                    </optgroup>
                  </>
                )}
              </Select>
              <Input
                label="Amount"
                type="number"
                step="0.01"
                required
                unit={currency}
                placeholder="0.00"
                value={formData.amount}
                onChange={(e) => setFormData((prev) => ({ ...prev, amount: e.target.value }))}
              />
            </FormSection>

            <FormSection title="Payment">
              <Segmented
                label="Paid?"
                value={formData.paymentStatus}
                onChange={(paymentStatus: PayStatus) => setFormData((prev) => ({ ...prev, paymentStatus }))}
                options={[
                  { value: "PAID", label: "Paid" },
                  { value: "PARTIALLY_PAID", label: "Part paid" },
                  { value: "UNPAID", label: "Not paid" },
                ]}
              />
              <FormRow>
                <Select
                  label="Paid by"
                  value={formData.paymentMethod}
                  onChange={(e) => setFormData((prev) => ({ ...prev, paymentMethod: e.target.value }))}
                  options={PAYMENT_METHODS.map((m) => ({ value: m, label: m }))}
                />
                <Input
                  label="Date and time"
                  type="datetime-local"
                  required
                  value={formData.transactionDate}
                  onChange={(e) => setFormData((prev) => ({ ...prev, transactionDate: e.target.value }))}
                />
              </FormRow>
            </FormSection>

            <MoreDetails label="Reference, notes and split across flocks" defaultOpen={Boolean(savedAllocation)}>
              <Input
                label="Reference"
                optional
                type="text"
                placeholder="e.g. MoMo ID or receipt number"
                value={formData.referenceNum}
                onChange={(e) => setFormData((prev) => ({ ...prev, referenceNum: e.target.value }))}
              />
              <Textarea
                label="Notes"
                optional
                placeholder="e.g. Paid to the vet for the March visit"
                value={formData.description}
                onChange={(e) => setFormData((prev) => ({ ...prev, description: e.target.value }))}
                rows={2}
              />
              <div className="space-y-2">
                <p className={fieldStyles.label}>Split across flocks</p>
                {savedAllocation ? (
                  <div className="flex min-h-12 items-center justify-between gap-3 rounded-lg border border-accent/30 bg-accent/10 px-3.5 text-sm">
                    <span className="min-w-0 truncate font-medium text-fg">{savedAllocation.label}</span>
                    <button
                      type="button"
                      onClick={() => setSavedAllocation(null)}
                      className="inline-flex min-h-11 shrink-0 items-center gap-1 rounded-lg px-2 text-neg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
                    >
                      <XCircle className="h-4 w-4" strokeWidth={1.75} />
                      Clear
                    </button>
                  </div>
                ) : null}
                <Button
                  variant="outline"
                  onClick={() => setIsAllocationOpen(true)}
                  disabled={!formData.amount || Number(formData.amount) <= 0}
                  className="w-full"
                >
                  <GitBranch className="h-4 w-4" strokeWidth={1.75} />
                  {savedAllocation ? "Change the split" : "Split across flocks"}
                </Button>
                <p className={fieldStyles.hint}>
                  {!formData.amount || Number(formData.amount) <= 0 ? "Enter the amount first." : "Charge part of this to each flock."}
                </p>
              </div>
            </MoreDetails>

            <SpecifyAllocationDialog
              isOpen={isAllocationOpen}
              onOpenChange={setIsAllocationOpen}
              totalAmount={Number(formData.amount) || 0}
              initial={savedAllocation}
              onSave={setSavedAllocation}
              batches={data.allocationBatches}
              currency={currency}
            />

            <FormActions>
              <Button variant="outline" onClick={() => setIsAddOpen(false)} disabled={mutationMode === "add"}>
                Cancel
              </Button>
              <Button type="submit" variant="accent" isLoading={mutationMode === "add"} loadingText="Saving">
                Save
              </Button>
            </FormActions>
          </form>
        </Dialog>

        <Dialog
          isOpen={isSettleOpen && Boolean(selectedTx)}
          onOpenChange={(open) => mutationMode !== "settle" && setIsSettleOpen(open)}
          busy={mutationMode === "settle"}
          title="Mark as paid"
          description={
            selectedTx
              ? `${selectedTx.type === "REVENUE" ? "Money you are owed" : "Money you owe"}, from ${new Date(selectedTx.transactionDate).toLocaleDateString()}`
              : undefined
          }
          size="md"
        >
          {selectedTx ? (
            <form onSubmit={handleSettleSubmit} className="space-y-6">
              <FormError>{errorMsg}</FormError>
              <FormSummary>
                <FormSummaryRow label={selectedTx.category} value={format(selectedTx.amount)} strong />
              </FormSummary>
              {selectedTx.description ? <p className="-mt-3 truncate text-[13px] text-fg-3">{selectedTx.description}</p> : null}
              <Input
                label="Payment reference"
                type="text"
                required
                placeholder="e.g. MoMo ID, bank reference or cheque number"
                value={settleRef}
                onChange={(e) => setSettleRef(e.target.value)}
              />
              <FormActions>
                <Button variant="outline" onClick={() => setIsSettleOpen(false)} disabled={mutationMode === "settle"}>
                  Cancel
                </Button>
                <Button type="submit" variant="accent" isLoading={mutationMode === "settle"} loadingText="Saving">
                  Mark as paid
                </Button>
              </FormActions>
            </form>
          ) : null}
        </Dialog>

        <Dialog
          isOpen={isDeleteOpen && Boolean(selectedTx)}
          onOpenChange={(open) => mutationMode !== "delete" && setIsDeleteOpen(open)}
          busy={mutationMode === "delete"}
          title="Delete this entry?"
          description="It is moved out of your records and a note of why is kept."
          size="md"
        >
          {selectedTx ? (
            <form onSubmit={handleDeleteSubmit} className="space-y-6">
              <FormError>{errorMsg}</FormError>
              <p className="rounded-lg border border-fg/[0.08] bg-tile px-3.5 py-3 text-sm font-medium text-fg">
                {selectedTx.category} · {format(selectedTx.amount)}
              </p>
              <Textarea
                label="Reason for deleting"
                required
                rows={3}
                placeholder="e.g. Entered twice by mistake"
                hint="At least 5 characters."
                value={deleteReason}
                onChange={(e) => setDeleteReason(e.target.value)}
              />
              <FormActions>
                <Button variant="outline" onClick={() => setIsDeleteOpen(false)} disabled={mutationMode === "delete"}>
                  Cancel
                </Button>
                <Button
                  type="submit"
                  variant="danger"
                  disabled={deleteReason.trim().length < 5}
                  isLoading={mutationMode === "delete"}
                  loadingText="Deleting"
                >
                  <Trash2 className="h-4 w-4" strokeWidth={1.75} />
                  Delete
                </Button>
              </FormActions>
            </form>
          ) : null}
        </Dialog>
      </div>
    </div>
  );
}

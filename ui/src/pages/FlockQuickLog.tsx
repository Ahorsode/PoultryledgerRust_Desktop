// Port of poultry-pms src/app/dashboard/flocks/[id]/FlockQuickLog.tsx: record
// a weight, feeding, eggs, deaths, a sale or an expense from a flock's page.

import { useState } from "react";
import type { ElementType, ReactNode } from "react";
import { Banknote, Egg, Scale, Skull, Truck, Wheat } from "lucide-react";
import type { AllocationFlockView } from "../bindings/AllocationFlockView";
import type { AllocationShare } from "../bindings/AllocationShare";
import type { FeedOption } from "../bindings/FeedOption";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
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
  SearchSelect,
  Segmented,
  Select,
} from "../components/ui";
import { DeathSourceDialog, type DeathSource } from "./DeathSourceDialog";
import { flockButtonClass, tone } from "./flock-ui";

type LogKind = "weight" | "feed" | "eggs" | "mortality" | "sale" | "expense";

export const MORTALITY_CATEGORIES = [
  { label: "Disease", value: "Disease" },
  { label: "Environmental", value: "Environmental" },
  { label: "Predator", value: "Predator" },
  { label: "Injury / trauma", value: "Injury" },
  { label: "Culled", value: "Culled" },
  { label: "Unknown", value: "Unknown" },
];

const EXPENSE_CATEGORIES = [
  { label: "Feed", value: "FEED" },
  { label: "Medicine", value: "MEDICATION" },
  { label: "Equipment", value: "EQUIPMENT" },
  { label: "Utilities", value: "UTILITIES" },
  { label: "Wages", value: "SALARY" },
  { label: "Maintenance", value: "MAINTENANCE" },
  { label: "Transport", value: "TRANSPORT" },
  { label: "Other", value: "OTHER" },
];

const TITLES: Record<LogKind, string> = {
  weight: "Record weight",
  feed: "Record feeding",
  eggs: "Record eggs",
  mortality: "Record deaths or sick birds",
  sale: "Record a sale",
  expense: "Add an expense",
};

function today() {
  return new Date().toISOString().split("T")[0];
}

export function FlockQuickLog({
  batchId,
  batchName,
  currentCount,
  isolationCount,
  isLayer,
  feedInventory,
  allocationBatches,
  canEditFinance,
  currency,
  onChanged,
}: {
  batchId: string;
  batchName: string;
  currentCount: number;
  /** Birds of this flock in quarantine; deaths can be logged against them. */
  isolationCount: number;
  isLayer: boolean;
  feedInventory: FeedOption[];
  allocationBatches: AllocationFlockView[];
  canEditFinance: boolean;
  currency: string;
  onChanged: () => void;
}) {
  const [active, setActive] = useState<LogKind | null>(null);
  const [busy, setBusy] = useState(false);

  const buttons: { kind: LogKind; label: string; icon: ElementType; show: boolean }[] = [
    { kind: "weight", label: "Weight", icon: Scale, show: true },
    { kind: "feed", label: "Feed", icon: Wheat, show: true },
    { kind: "eggs", label: "Eggs", icon: Egg, show: isLayer },
    { kind: "mortality", label: "Deaths / sick", icon: Skull, show: true },
    { kind: "sale", label: "Sale", icon: Truck, show: true },
    { kind: "expense", label: "Expense", icon: Banknote, show: canEditFinance },
  ];

  const done = () => setActive(null);
  const props = { batchId, onDone: done, onSaved: onChanged, onBusy: setBusy };

  return (
    <section aria-label="Quick log" className={cn(tone.panel, "flex flex-col gap-3 p-3 md:flex-row md:items-center md:gap-4 md:pl-5")}>
      <h2 className={cn("shrink-0 text-[13px]", tone.text2)}>Quick log</h2>
      <div className="grid grid-cols-2 gap-2 sm:flex sm:flex-wrap">
        {buttons
          .filter((b) => b.show)
          .map((b) => (
            <button
              key={b.kind}
              type="button"
              onClick={() => setActive(b.kind)}
              className={flockButtonClass("secondary", "sm", "justify-start sm:justify-center")}
            >
              <b.icon className="h-4 w-4 text-fg-2" strokeWidth={1.5} />
              {b.label}
            </button>
          ))}
      </div>

      <Dialog
        isOpen={active !== null}
        onOpenChange={(open) => !open && setActive(null)}
        title={active ? TITLES[active] : ""}
        description={batchName}
        busy={busy}
      >
        {active === "weight" ? <WeightForm {...props} /> : null}
        {active === "feed" ? <FeedForm {...props} feedInventory={feedInventory} /> : null}
        {active === "eggs" ? <EggsForm {...props} /> : null}
        {active === "mortality" ? <MortalityForm {...props} currentCount={currentCount} isolationCount={isolationCount} /> : null}
        {active === "sale" ? <SaleForm {...props} batchName={batchName} currentCount={currentCount} currency={currency} /> : null}
        {active === "expense" ? <ExpenseForm {...props} allocationBatches={allocationBatches} currency={currency} /> : null}
      </Dialog>
    </section>
  );
}

type FormProps = {
  batchId: string;
  onDone: () => void;
  onSaved: () => void;
  onBusy: (busy: boolean) => void;
};

function useSubmit({ onDone, onSaved, onBusy }: FormProps) {
  const [isPending, setIsPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async (fn: () => Promise<unknown>) => {
    setError(null);
    setIsPending(true);
    onBusy(true);
    try {
      await fn();
      onSaved();
      onDone();
    } catch (err) {
      setError(errorMessage(err) || "That could not be saved. Try again.");
    } finally {
      setIsPending(false);
      onBusy(false);
    }
  };

  return { isPending, error, run };
}

/** Cancel on the left, the green save button on the right. */
function QuickLogActions({
  onCancel,
  isPending,
  label,
  loadingText = "Saving",
}: {
  onCancel: () => void;
  isPending: boolean;
  label: string;
  loadingText?: string;
}) {
  return (
    <FormActions>
      <Button variant="outline" onClick={onCancel} disabled={isPending}>
        Cancel
      </Button>
      <Button type="submit" variant="accent" isLoading={isPending} loadingText={loadingText}>
        {label}
      </Button>
    </FormActions>
  );
}

function QuickForm({ onSubmit, children }: { onSubmit: () => void; children: ReactNode }) {
  return (
    <form
      className="space-y-5"
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit();
      }}
    >
      {children}
    </form>
  );
}

function WeightForm(props: FormProps) {
  const { isPending, error, run } = useSubmit(props);
  const [weight, setWeight] = useState("");
  const [logDate, setLogDate] = useState(today());

  return (
    <QuickForm
      onSubmit={() => {
        if (!weight) return;
        void run(() => api.weightLog(props.batchId, String(Number(weight)), logDate));
      }}
    >
      <FormError>{error}</FormError>
      <Input
        label="Average weight of one bird"
        type="number"
        step="0.001"
        unit="kg"
        placeholder="e.g. 1.85"
        hint="Weigh a few birds and enter the average."
        value={weight}
        onChange={(e) => setWeight(e.target.value)}
        required
        disabled={isPending}
      />
      <Input label="Date weighed" type="date" value={logDate} onChange={(e) => setLogDate(e.target.value)} required disabled={isPending} />
      <QuickLogActions onCancel={props.onDone} isPending={isPending} label="Save weight" />
    </QuickForm>
  );
}

function FeedForm(props: FormProps & { feedInventory: FeedOption[] }) {
  const { feedInventory } = props;
  const { isPending, error, run } = useSubmit(props);
  const [feedTypeId, setFeedTypeId] = useState(feedInventory[0]?.id || "");
  const [amount, setAmount] = useState("");
  const [logDate, setLogDate] = useState(today());

  if (feedInventory.length === 0) {
    return (
      <p className="rounded-xl border border-dashed border-fg/[0.14] px-4 py-6 text-center text-sm leading-6 text-fg-2">
        There is no feed in stock. Add feed under Inventory first, then record feedings here.
      </p>
    );
  }

  const selectedFeed = feedInventory.find((f) => f.id === feedTypeId);

  return (
    <QuickForm
      onSubmit={() => {
        if (!feedTypeId || !amount) return;
        void run(() => api.feedingQuickLog(props.batchId, feedTypeId, String(Number(amount)), logDate));
      }}
    >
      <FormError>{error}</FormError>
      <SearchSelect
        label="Feed"
        value={feedTypeId}
        onChange={setFeedTypeId}
        options={feedInventory.map((f) => ({ label: f.itemName, description: `${Number(f.stockLevel)} ${f.unit} in stock`, value: f.id }))}
        searchPlaceholder="Search feed"
        emptyText="No feed matches"
      />
      <Input
        label="Bags used"
        type="number"
        step="0.25"
        unit="bags"
        placeholder="e.g. 2.5"
        hint={selectedFeed ? `${Number(selectedFeed.stockLevel)} ${selectedFeed.unit} in stock` : undefined}
        value={amount}
        onChange={(e) => setAmount(e.target.value)}
        required
        disabled={isPending}
      />
      <Input label="Date fed" type="date" value={logDate} onChange={(e) => setLogDate(e.target.value)} required disabled={isPending} />
      <QuickLogActions onCancel={props.onDone} isPending={isPending} label="Save feeding" />
    </QuickForm>
  );
}

function EggsForm(props: FormProps) {
  const { isPending, error, run } = useSubmit(props);
  const [eggs, setEggs] = useState("");
  const [unusable, setUnusable] = useState("");
  const [logDate, setLogDate] = useState(today());

  return (
    <QuickForm
      onSubmit={() => {
        if (!eggs) return;
        void run(() =>
          api.eggCreate(props.batchId, {
            eggsCollected: Math.trunc(Number(eggs)),
            unusableCount: unusable ? Math.trunc(Number(unusable)) : 0,
            qualityGrade: null,
            isSorted: false,
            smallCount: 0,
            mediumCount: 0,
            largeCount: 0,
            logDate,
          }),
        );
      }}
    >
      <FormError>{error}</FormError>
      <Input label="Good eggs" type="number" unit="eggs" placeholder="e.g. 1200" value={eggs} onChange={(e) => setEggs(e.target.value)} required disabled={isPending} />
      <Input
        label="Unusable eggs"
        optional
        type="number"
        unit="eggs"
        hint="Cracked or damaged. Counted on top of the good eggs."
        value={unusable}
        onChange={(e) => setUnusable(e.target.value)}
        disabled={isPending}
      />
      <Input label="Date collected" type="date" value={logDate} onChange={(e) => setLogDate(e.target.value)} required disabled={isPending} />
      <QuickLogActions onCancel={props.onDone} isPending={isPending} label="Save eggs" />
    </QuickForm>
  );
}

function MortalityForm(props: FormProps & { currentCount: number; isolationCount: number }) {
  const { isPending, error, run } = useSubmit(props);
  const [type, setType] = useState<"DEAD" | "SICK">("DEAD");
  const [count, setCount] = useState("");
  const [category, setCategory] = useState("Unknown");
  const [subCategory, setSubCategory] = useState("Unknown cause yet");
  const [reason, setReason] = useState("");
  const [logDate, setLogDate] = useState(today());
  /** Deaths ask one last question, active flock or quarantine, before they are saved. */
  const [askSource, setAskSource] = useState(false);

  const save = async (source?: DeathSource) => {
    const input = {
      batchId: props.batchId,
      type,
      count: Math.trunc(Number(count)),
      isolationRoomId: null,
      category,
      subCategory: subCategory || category,
      reason,
      logDate,
    };
    await run(() => (source === "quarantine" ? api.quarantineDeathLog(input) : api.healthEventQuickLog(input)));
    // On a failure the form behind shows why.
    setAskSource(false);
  };

  return (
    <>
    <QuickForm
      onSubmit={() => {
        if (!count) return;
        if (type === "DEAD") setAskSource(true);
        else void save();
      }}
    >
      <FormError>{error}</FormError>
      <Segmented
        label="What happened"
        value={type}
        onChange={setType}
        options={[
          { value: "DEAD", label: "Died" },
          { value: "SICK", label: "Sick" },
        ]}
      />
      <Input
        label={type === "DEAD" ? "Birds that died" : "Sick birds"}
        type="number"
        unit="birds"
        placeholder="e.g. 3"
        value={count}
        onChange={(e) => setCount(e.target.value)}
        required
        disabled={isPending}
      />
      <Input label="Date" type="date" value={logDate} onChange={(e) => setLogDate(e.target.value)} required disabled={isPending} />
      <FormSection title="Why">
        <Select label="Cause" value={category} onChange={(e) => setCategory(e.target.value)} options={MORTALITY_CATEGORIES} />
        <Input
          label="What exactly"
          optional
          placeholder="e.g. Newcastle, heat stress"
          value={subCategory}
          onChange={(e) => setSubCategory(e.target.value)}
          disabled={isPending}
        />
        <Input label="Notes" optional value={reason} onChange={(e) => setReason(e.target.value)} disabled={isPending} />
      </FormSection>
      <QuickLogActions onCancel={props.onDone} isPending={isPending} label="Save" />
    </QuickForm>
    <DeathSourceDialog
      isOpen={askSource}
      count={Math.trunc(Number(count)) || 0}
      activeCount={props.currentCount}
      quarantineCount={props.isolationCount}
      saving={isPending}
      onChoose={(source) => void save(source)}
      onCancel={() => setAskSource(false)}
    />
    </>
  );
}

function SaleForm(props: FormProps & { batchName: string; currentCount: number; currency: string }) {
  const { batchId, batchName, currentCount, currency } = props;
  const { isPending, error, run } = useSubmit(props);
  const [quantity, setQuantity] = useState("");
  const [unitPrice, setUnitPrice] = useState("");
  const [customer, setCustomer] = useState("");
  const [orderDate, setOrderDate] = useState(() => new Date().toISOString().slice(0, 16));

  const total = (Number(quantity) || 0) * (Number(unitPrice) || 0);

  return (
    <QuickForm
      onSubmit={() => {
        if (!quantity || !unitPrice) return;
        void run(() =>
          api.orderCreate({
            discountAmount: "0",
            totalCashReceived: String(total),
            orderDate,
            paymentMethod: "CASH",
            paymentReference: "",
            paymentAccountName: "",
            currency,
            items: [
              {
                // The typed name only goes in the description, as on the web.
                description: customer ? `${batchName} — ${customer}` : `${batchName} livestock sale`,
                quantity: String(Number(quantity)),
                unitPrice: String(Number(unitPrice)),
                livestockId: batchId,
                lineDiscountAmount: "0",
                lineDiscountType: "flat",
              },
            ],
          }),
        );
      }}
    >
      <FormError>{error}</FormError>
      <FormRow>
        <Input
          label="Birds sold"
          type="number"
          unit="birds"
          hint={`${currentCount.toLocaleString()} in this flock`}
          value={quantity}
          onChange={(e) => setQuantity(e.target.value)}
          required
          disabled={isPending}
          max={currentCount}
        />
        <Input
          label="Price for one bird"
          type="number"
          step="0.01"
          unit={currency}
          value={unitPrice}
          onChange={(e) => setUnitPrice(e.target.value)}
          required
          disabled={isPending}
        />
      </FormRow>
      <FormSummary>
        <FormSummaryRow label="Total" value={formatCurrency(total, currency)} strong />
      </FormSummary>
      <Input
        label="Customer"
        optional
        placeholder="e.g. Kofi Mensah"
        value={customer}
        onChange={(e) => setCustomer(e.target.value)}
        disabled={isPending}
      />
      <Input
        label="Date and time of sale"
        type="datetime-local"
        value={orderDate}
        onChange={(e) => setOrderDate(e.target.value)}
        required
        disabled={isPending}
      />
      <QuickLogActions onCancel={props.onDone} isPending={isPending} label="Record sale" loadingText="Saving sale" />
    </QuickForm>
  );
}

/** "All flocks" splits by head count; the last flock takes what is left of 100%. */
export function expenseShares(mode: "direct" | "general", batchId: string, flocks: AllocationFlockView[]): AllocationShare[] {
  const totalHead = flocks.reduce((s, b) => s + (b.currentCount || 0), 0);
  if (mode === "direct" || totalHead <= 0 || flocks.length === 0) return [{ batchId, percentage: "100" }];
  const raw = flocks.map((b) => Math.round(((b.currentCount || 0) / totalHead) * 10000) / 100);
  const sum = raw.reduce((s, p) => s + p, 0);
  raw[raw.length - 1] = Math.round((raw[raw.length - 1] + (100 - sum)) * 100) / 100;
  return flocks.map((b, i) => ({ batchId: b.id, percentage: String(raw[i]) }));
}

function ExpenseForm(props: FormProps & { allocationBatches: AllocationFlockView[]; currency: string }) {
  const { batchId, allocationBatches, currency } = props;
  const { isPending, error, run } = useSubmit(props);
  const [amount, setAmount] = useState("");
  const [category, setCategory] = useState(EXPENSE_CATEGORIES[0].value);
  const [description, setDescription] = useState("");
  const [expenseDate, setExpenseDate] = useState(() => new Date().toISOString().slice(0, 16));
  const [mode, setMode] = useState<"direct" | "general">("direct");

  const totalHead = allocationBatches.reduce((s, b) => s + (b.currentCount || 0), 0);
  const thisBatch = allocationBatches.find((b) => b.id === batchId);
  const thisShare = totalHead > 0 && thisBatch ? (thisBatch.currentCount / totalHead) * 100 : 0;

  return (
    <QuickForm
      onSubmit={() => {
        if (!amount) return;
        void run(() =>
          api.expenseQuickLog({
            amount: String(Number(amount)),
            category,
            description,
            expenseDate,
            allocations: expenseShares(mode, batchId, allocationBatches),
          }),
        );
      }}
    >
      <FormError>{error}</FormError>
      <FormRow>
        <Select label="What was it for" value={category} onChange={(e) => setCategory(e.target.value)} options={EXPENSE_CATEGORIES} />
        <Input
          label="Amount"
          type="number"
          step="0.01"
          unit={currency}
          placeholder="e.g. 250"
          value={amount}
          onChange={(e) => setAmount(e.target.value)}
          required
          disabled={isPending}
        />
      </FormRow>
      <Input
        label="Date and time"
        type="datetime-local"
        value={expenseDate}
        onChange={(e) => setExpenseDate(e.target.value)}
        required
        disabled={isPending}
      />
      <Segmented
        label="Who pays for it"
        value={mode}
        onChange={setMode}
        options={[
          { value: "direct", label: "This flock only" },
          { value: "general", label: "All flocks" },
        ]}
        hint={
          mode === "general" ? (
            <>
              Shared across {allocationBatches.length} active {allocationBatches.length === 1 ? "flock" : "flocks"} by number of birds. This
              flock carries <span className="font-medium tabular-nums text-fg">{thisShare.toFixed(1)}%</span>
              {amount ? (
                <>
                  , about{" "}
                  <span className="font-medium tabular-nums text-fg">{formatCurrency((Number(amount) * thisShare) / 100, currency)}</span>
                </>
              ) : null}
              .
            </>
          ) : (
            "The full amount is charged to this flock."
          )
        }
      />
      <Input
        label="Notes"
        optional
        placeholder="e.g. Vet visit"
        value={description}
        onChange={(e) => setDescription(e.target.value)}
        disabled={isPending}
      />
      <QuickLogActions onCancel={props.onDone} isPending={isPending} label="Save expense" />
    </QuickForm>
  );
}

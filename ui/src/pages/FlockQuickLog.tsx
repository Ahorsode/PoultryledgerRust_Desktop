// Port of poultry-pms src/app/dashboard/flocks/[id]/FlockQuickLog.tsx: record
// a weight, feeding, eggs or deaths straight from a flock's page. Sale and
// expense come with P4 (sales and finance).

import { useState } from "react";
import type { ElementType, ReactNode } from "react";
import { Egg, Scale, Skull, Wheat } from "lucide-react";
import type { FeedOption } from "../bindings/FeedOption";
import { api, errorMessage } from "../lib/commands";
import { cn } from "../lib/format";
import { Button, Dialog, FormActions, FormError, FormSection, Input, Segmented, Select } from "../components/ui";
import { flockButtonClass, tone } from "./flock-ui";

type LogKind = "weight" | "feed" | "eggs" | "mortality";

export const MORTALITY_CATEGORIES = [
  { label: "Disease", value: "Disease" },
  { label: "Environmental", value: "Environmental" },
  { label: "Predator", value: "Predator" },
  { label: "Injury / trauma", value: "Injury" },
  { label: "Culled", value: "Culled" },
  { label: "Unknown", value: "Unknown" },
];

const TITLES: Record<LogKind, string> = {
  weight: "Record weight",
  feed: "Record feeding",
  eggs: "Record eggs",
  mortality: "Record deaths or sick birds",
};

function today() {
  return new Date().toISOString().split("T")[0];
}

export function FlockQuickLog({
  batchId,
  batchName,
  isLayer,
  feedInventory,
  onChanged,
}: {
  batchId: string;
  batchName: string;
  isLayer: boolean;
  feedInventory: FeedOption[];
  onChanged: () => void;
}) {
  const [active, setActive] = useState<LogKind | null>(null);
  const [busy, setBusy] = useState(false);

  const buttons: { kind: LogKind; label: string; icon: ElementType; show: boolean }[] = [
    { kind: "weight", label: "Weight", icon: Scale, show: true },
    { kind: "feed", label: "Feed", icon: Wheat, show: true },
    { kind: "eggs", label: "Eggs", icon: Egg, show: isLayer },
    { kind: "mortality", label: "Deaths / sick", icon: Skull, show: true },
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
        {active === "mortality" ? <MortalityForm {...props} /> : null}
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
function QuickLogActions({ onCancel, isPending, label }: { onCancel: () => void; isPending: boolean; label: string }) {
  return (
    <FormActions>
      <Button variant="outline" onClick={onCancel} disabled={isPending}>
        Cancel
      </Button>
      <Button type="submit" variant="accent" isLoading={isPending} loadingText="Saving">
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
      <Select
        label="Feed"
        value={feedTypeId}
        onChange={(e) => setFeedTypeId(e.target.value)}
        options={feedInventory.map((f) => ({ label: `${f.itemName} — ${Number(f.stockLevel)} ${f.unit} in stock`, value: f.id }))}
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

function MortalityForm(props: FormProps) {
  const { isPending, error, run } = useSubmit(props);
  const [type, setType] = useState<"DEAD" | "SICK">("DEAD");
  const [count, setCount] = useState("");
  const [category, setCategory] = useState("Unknown");
  const [subCategory, setSubCategory] = useState("Unknown cause yet");
  const [reason, setReason] = useState("");
  const [logDate, setLogDate] = useState(today());

  return (
    <QuickForm
      onSubmit={() => {
        if (!count) return;
        void run(() =>
          api.healthEventQuickLog({
            batchId: props.batchId,
            type,
            count: Math.trunc(Number(count)),
            isolationRoomId: null,
            category,
            subCategory: subCategory || category,
            reason,
            logDate,
          }),
        );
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
  );
}

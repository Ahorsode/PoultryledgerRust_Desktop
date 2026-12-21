// Port of poultry-pms src/app/dashboard/eggs/EggForm.tsx: log or edit one egg
// collection. Good eggs are what the farmer types; unusable eggs go on top.

import { useState } from "react";
import type { EggLogView } from "../bindings/EggLogView";
import type { EggSettingsView } from "../bindings/EggSettingsView";
import type { FlockView } from "../bindings/FlockView";
import { api, errorMessage } from "../lib/commands";
import { dateInputValue, formatCount } from "../lib/format";
import {
  Button,
  FormActions,
  FormError,
  FormRow,
  FormSection,
  FormSummary,
  FormSummaryRow,
  Input,
  Segmented,
  Select,
} from "../components/ui";
import { useToast } from "../components/toast";

type Mode = "individual" | "crates";

/** Strips leading zeros as the farmer types and reads the field as a whole number (empty = 0). */
function readCount(e: React.ChangeEvent<HTMLInputElement>): number {
  let value = e.target.value;
  if (value.startsWith("0") && value.length > 1) {
    value = value.replace(/^0+/, "");
    e.target.value = value;
  }
  return value === "" ? 0 : Number(value);
}

const selectOnFocus = (e: React.FocusEvent<HTMLInputElement>) => e.target.select();

export function EggForm({
  batches,
  settings,
  log,
  defaultBatchId,
  onClose,
  onSaved,
}: {
  batches: FlockView[];
  settings: EggSettingsView;
  /** Present when editing. */
  log?: EggLogView;
  defaultBatchId?: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const { eggsPerCrate } = settings;
  const isEdit = Boolean(log);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loggingMode, setLoggingMode] = useState<Mode>(
    log ? (log.cratesCollected != null ? "crates" : "individual") : settings.defaultEggUnit === "crate" ? "crates" : "individual",
  );
  // A saved log's eggsCollected is every egg laid; the form edits the good eggs.
  const initialGood = log ? Math.max(0, (log.eggsCollected || 0) - (log.unusableCount || 0)) : 0;
  const [crates, setCrates] = useState(initialGood ? Math.floor(initialGood / eggsPerCrate) : 0);
  const [remainder, setRemainder] = useState(initialGood ? initialGood % eggsPerCrate : 0);
  const [form, setForm] = useState({
    batchId: log?.batchId || defaultBatchId || batches[0]?.id || "",
    eggsCollected: initialGood,
    unusableCount: log?.unusableCount || 0,
    qualityGrade: log?.qualityGrade || "MEDIUM",
    isSorted: log?.isSorted ?? settings.defaultEggSortMode === "sorted",
    smallCount: log?.smallCount || 0,
    mediumCount: log?.mediumCount || 0,
    largeCount: log?.largeCount || 0,
    logDate: dateInputValue(log?.logDate),
  });

  const setCrateCount = (c: number, r: number) => {
    setCrates(c);
    setRemainder(r);
    setForm((prev) => ({ ...prev, eggsCollected: c * eggsPerCrate + r }));
  };

  const sortedTotal = form.smallCount + form.mediumCount + form.largeCount;
  const isOverTotal = form.isSorted && sortedTotal > form.eggsCollected;
  const remainderMax = Math.max(eggsPerCrate - 1, 0);
  const totalLaid = Number(form.eggsCollected) + Number(form.unusableCount);

  /** Size fields refuse a value that would take the sorted total past the good eggs. */
  const sizeInput = (label: string, key: "smallCount" | "mediumCount" | "largeCount") => (
    <Input
      label={label}
      type="number"
      min="0"
      value={form[key]}
      onChange={(e) => {
        const value = readCount(e);
        if (sortedTotal - form[key] + value > form.eggsCollected) return;
        setForm({ ...form, [key]: value });
      }}
      onFocus={selectOnFocus}
    />
  );

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (isOverTotal || isLoading) return;
    setIsLoading(true);
    setError(null);
    const input = {
      eggsCollected: Number(form.eggsCollected),
      unusableCount: Number(form.unusableCount),
      qualityGrade: form.qualityGrade,
      isSorted: form.isSorted,
      smallCount: Number(form.smallCount),
      mediumCount: Number(form.mediumCount),
      largeCount: Number(form.largeCount),
      logDate: form.logDate,
    };
    try {
      if (log) {
        await api.eggUpdate(log.id, input);
      } else {
        await api.eggCreate(form.batchId, input);
      }
      toast.success(isEdit ? "Egg record updated" : "Egg record saved");
      onClose();
      onSaved();
    } catch (err) {
      setError(errorMessage(err) || "The egg record could not be saved. Try again.");
    } finally {
      setIsLoading(false);
    }
  }

  return (
    <form onSubmit={submit} className="space-y-6">
      <FormError>{error}</FormError>

      {!isEdit && (
        <Select
          label="Flock"
          value={form.batchId}
          onChange={(e) => setForm({ ...form, batchId: e.target.value })}
          options={batches.map((b) => ({ label: `${b.batchName} · ${b.typeLabel}`, value: b.id }))}
          required
        />
      )}

      <FormSection title="Eggs collected">
        {settings.allowEggUnitChange ? (
          <Segmented
            label="Count by"
            value={loggingMode}
            onChange={(v) => setLoggingMode(v as Mode)}
            options={[
              { value: "crates", label: `Crates of ${eggsPerCrate}` },
              { value: "individual", label: "Single eggs" },
            ]}
          />
        ) : null}

        {loggingMode === "individual" ? (
          <Input
            label="Good eggs"
            type="number"
            min="0"
            unit="eggs"
            value={form.eggsCollected}
            onChange={(e) => setForm({ ...form, eggsCollected: readCount(e) })}
            onFocus={selectOnFocus}
            required
          />
        ) : (
          <FormRow>
            <Input
              label="Full crates"
              type="number"
              min="0"
              unit="crates"
              value={crates}
              onChange={(e) => setCrateCount(readCount(e), remainder)}
              onFocus={selectOnFocus}
              required
            />
            <Input
              label="Loose eggs"
              type="number"
              min="0"
              max={remainderMax}
              unit="eggs"
              value={remainder}
              onChange={(e) => {
                let value = readCount(e);
                if (value > remainderMax) {
                  value = remainderMax;
                  e.target.value = String(remainderMax);
                }
                setCrateCount(crates, value);
              }}
              onFocus={selectOnFocus}
            />
          </FormRow>
        )}

        <Input
          label="Unusable eggs"
          type="number"
          min="0"
          unit="eggs"
          hint="Cracked or damaged. Counted on top of the good eggs."
          value={form.unusableCount}
          onChange={(e) => setForm({ ...form, unusableCount: readCount(e) })}
          onFocus={selectOnFocus}
        />

        <FormSummary>
          <FormSummaryRow label="Good eggs" value={formatCount(form.eggsCollected)} />
          <FormSummaryRow label="Unusable eggs" value={formatCount(form.unusableCount)} />
          <FormSummaryRow label="Total laid" value={`${formatCount(totalLaid)} eggs`} strong />
        </FormSummary>
      </FormSection>

      <FormSection
        title="Egg size"
        aside={
          form.isSorted ? (
            <span className={isOverTotal ? "font-medium text-neg" : "font-medium text-accent"}>
              {formatCount(sortedTotal)} of {formatCount(form.eggsCollected)} sorted
            </span>
          ) : undefined
        }
      >
        {settings.allowEggSortModeChange ? (
          <Segmented
            label="Sorted by size?"
            value={form.isSorted ? "sorted" : "unsorted"}
            onChange={(v) => {
              const isSorted = v === "sorted";
              setForm({ ...form, isSorted, ...(isSorted ? {} : { smallCount: 0, mediumCount: 0, largeCount: 0 }) });
            }}
            options={[
              { value: "unsorted", label: "Not sorted" },
              { value: "sorted", label: "Sorted" },
            ]}
          />
        ) : null}

        {!form.isSorted ? (
          <Segmented
            label="Size of most eggs"
            value={form.qualityGrade}
            onChange={(qualityGrade) => setForm({ ...form, qualityGrade })}
            options={[
              { label: "Small", value: "SMALL" },
              { label: "Medium", value: "MEDIUM" },
              { label: "Large", value: "LARGE" },
            ]}
          />
        ) : (
          <>
            <div className="grid grid-cols-3 gap-3">
              {sizeInput("Small", "smallCount")}
              {sizeInput("Medium", "mediumCount")}
              {sizeInput("Large", "largeCount")}
            </div>
            {isOverTotal ? <FormError>The sizes add up to more than the good eggs. Lower one of them.</FormError> : null}
          </>
        )}
      </FormSection>

      <FormSection title="When">
        <Input
          label="Date collected"
          type="date"
          value={form.logDate}
          onChange={(e) => setForm({ ...form, logDate: e.target.value })}
          required
        />
      </FormSection>

      <FormActions>
        <Button variant="outline" onClick={onClose} disabled={isLoading}>
          Cancel
        </Button>
        <Button type="submit" variant="accent" isLoading={isLoading} loadingText="Saving" disabled={isOverTotal}>
          {isEdit ? "Save changes" : "Save eggs"}
        </Button>
      </FormActions>
    </form>
  );
}

// Port of poultry-pms src/components/reports/ReportGeneratorLauncher.tsx and
// BatchReportWizard.tsx: "Make a report" for one flock or all of them, as a
// PDF or Word file in the Downloads folder or a WhatsApp message.

import { useCallback, useMemo, useState } from "react";
import { Calendar, ChevronLeft, ChevronRight, Download, Eye, FileText, Loader2, MessageCircle, SkipForward } from "lucide-react";
import {
  Button,
  Dialog,
  FormActions,
  FormNote,
  FormRow,
  FormSection,
  FormSteps,
  FormSummary,
  FormSummaryRow,
  Input,
  MoreDetails,
  OptionCards,
  SearchSelect,
} from "../components/ui";
import { useToast } from "../components/toast";
import {
  ALL_REPORT_SECTIONS,
  OPERATIONAL_SECTIONS,
  batchReportFileName,
  batchReportPdf,
  batchReportWhatsAppUrl,
  batchReportWord,
  buildBatchReportHtml,
  buildReportFromSources,
  earliestBatchArrivalDate,
  resolveDateRange,
  type BatchReportDocument,
  type BatchReportSource,
  type DurationPreset,
  type ReportFormat,
  type ReportSectionKey,
} from "../lib/batch-report";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
import { flockButtonClass } from "./flock-ui";

const DURATION_OPTIONS: { value: DurationPreset; label: string; description: string }[] = [
  { value: "lifetime", label: "Lifetime", description: "From batch arrival to today" },
  { value: "today", label: "Today", description: "Records from today only" },
  { value: "weekly", label: "Weekly", description: "Last 7 days" },
  { value: "monthly", label: "Monthly", description: "Current calendar month" },
  { value: "custom", label: "Custom range", description: "Pick start and end dates" },
];

const FINANCE_SECTIONS: ReportSectionKey[] = ["finance", "sales", "expenses"];

const DATA_GROUPS = [
  { key: "finance", label: "Finance", hint: "Summary, sales, and expenses", sections: FINANCE_SECTIONS },
  { key: "operational", label: "Operational logs", hint: "Feed, mortality, eggs, weight, and health", sections: OPERATIONAL_SECTIONS },
];

const INDIVIDUAL_SECTIONS: { key: ReportSectionKey; label: string }[] = [
  { key: "finance", label: "Finance summary" },
  { key: "sales", label: "Sales" },
  { key: "expenses", label: "Expenses" },
  { key: "feed", label: "Feed logs" },
  { key: "mortality", label: "Mortality" },
  { key: "eggs", label: "Eggs" },
  { key: "weight", label: "Weight" },
  { key: "health", label: "Health" },
];

const WIZARD_STEPS = [
  { id: "duration", label: "Dates" },
  { id: "data", label: "What to include" },
  { id: "format", label: "File type" },
  { id: "preview", label: "Preview" },
] as const;
type WizardStep = (typeof WIZARD_STEPS)[number]["id"];

function CheckCard({
  label,
  hint,
  checked,
  disabled,
  onChange,
}: {
  label: string;
  hint: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label
      className={cn(
        "flex min-h-12 cursor-pointer items-start gap-3 rounded-xl border px-3.5 py-3 transition-colors duration-150",
        checked ? "border-accent bg-accent/10" : "border-fg/[0.14] bg-page hover:border-fg/25",
        disabled && "cursor-not-allowed opacity-70",
      )}
    >
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
        className="mt-0.5 h-5 w-5 shrink-0 accent-[var(--accent)]"
      />
      <span>
        <span className="block text-sm font-semibold text-fg">{label}</span>
        <span className="block text-[13px] leading-5 text-fg-2">{hint}</span>
      </span>
    </label>
  );
}

export function ReportWizard({ dataSources, currency }: { dataSources: BatchReportSource[]; currency: string }) {
  const toast = useToast();
  const canViewFinance = dataSources.some((source) => source.finance !== null);
  const [step, setStep] = useState<WizardStep>("duration");
  const [duration, setDuration] = useState<DurationPreset>("lifetime");
  const [customStart, setCustomStart] = useState("");
  const [customEnd, setCustomEnd] = useState("");
  const [allData, setAllData] = useState(true);
  const [selectedSections, setSelectedSections] = useState<ReportSectionKey[]>(ALL_REPORT_SECTIONS);
  const [format, setFormat] = useState<ReportFormat>("pdf");
  const [previewReport, setPreviewReport] = useState<BatchReportDocument | null>(null);
  const [busy, setBusy] = useState(false);

  const availableSections = useMemo(
    () => ALL_REPORT_SECTIONS.filter((s) => canViewFinance || !FINANCE_SECTIONS.includes(s)),
    [canViewFinance],
  );
  const effectiveSections = useMemo(
    () => (allData ? availableSections : selectedSections.filter((s) => availableSections.includes(s))),
    [allData, availableSections, selectedSections],
  );
  const dateRange = useMemo(
    () => resolveDateRange(duration, earliestBatchArrivalDate(dataSources), customStart, customEnd),
    [duration, dataSources, customStart, customEnd],
  );
  const builtReport = useMemo(
    () => (effectiveSections.length === 0 ? null : buildReportFromSources(dataSources, dateRange, effectiveSections, currency)),
    [dataSources, dateRange, effectiveSections, currency],
  );

  const toggle = (sections: ReportSectionKey[], checked: boolean) => {
    setAllData(false);
    setSelectedSections((prev) => {
      const next = new Set(prev);
      for (const section of sections) {
        if (!availableSections.includes(section)) continue;
        if (checked) next.add(section);
        else next.delete(section);
      }
      return Array.from(next);
    });
  };
  const isGroupChecked = (sections: ReportSectionKey[]) =>
    sections.filter((s) => availableSections.includes(s)).every((s) => effectiveSections.includes(s));

  const canProceedFromDuration = duration !== "custom" || (customStart !== "" && customEnd !== "" && customStart <= customEnd);

  const run = async (work: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    try {
      await work();
    } catch (err) {
      toast.error(errorMessage(err) || "The report could not be made. Try again.");
    } finally {
      setBusy(false);
    }
  };
  const download = (report: BatchReportDocument) =>
    run(async () => {
      const file = format === "pdf" ? await batchReportPdf(report) : batchReportWord(report);
      const path = await api.downloadSave(batchReportFileName(report, format), file);
      toast.success(`Report downloaded: ${path}`);
    });
  const share = (report: BatchReportDocument) => run(() => api.whatsappOpen(batchReportWhatsAppUrl(report)));

  return (
    <div className="space-y-6">
      <FormSteps
        steps={[...WIZARD_STEPS]}
        current={WIZARD_STEPS.findIndex((s) => s.id === step)}
        onStepClick={(index) => setStep(WIZARD_STEPS[index].id)}
      />

      {step === "duration" ? (
        <>
          <OptionCards label="Which dates" value={duration} onChange={setDuration} options={DURATION_OPTIONS} />
          {duration === "custom" ? (
            <FormRow>
              <Input label="From" type="date" value={customStart} onChange={(e) => setCustomStart(e.target.value)} />
              <Input label="To" type="date" value={customEnd} onChange={(e) => setCustomEnd(e.target.value)} />
            </FormRow>
          ) : (
            <FormNote>
              <span className="flex items-center gap-2">
                <Calendar className="h-4 w-4 shrink-0 text-fg-3" strokeWidth={1.75} />
                {dateRange.label}
              </span>
            </FormNote>
          )}
          <FormActions>
            <Button variant="accent" onClick={() => setStep("data")} disabled={!canProceedFromDuration}>
              Next: what to include
              <ChevronRight className="h-4 w-4" strokeWidth={1.75} />
            </Button>
          </FormActions>
        </>
      ) : null}

      {step === "data" ? (
        <>
          <CheckCard
            label="Everything"
            hint="Every section available for this report"
            checked={allData}
            onChange={(checked) => {
              setAllData(checked);
              if (checked) setSelectedSections(availableSections);
            }}
          />
          <FormSection title="Or choose parts">
            <div className="grid gap-2 sm:grid-cols-2">
              {DATA_GROUPS.filter((group) => group.key !== "finance" || canViewFinance).map((group) => (
                <CheckCard
                  key={group.key}
                  label={group.label}
                  hint={group.hint}
                  checked={allData || isGroupChecked(group.sections)}
                  disabled={allData}
                  onChange={(checked) => toggle(group.sections, checked)}
                />
              ))}
            </div>
            <MoreDetails label="Pick single sections">
              <div className="grid gap-x-4 sm:grid-cols-2">
                {INDIVIDUAL_SECTIONS.filter((s) => availableSections.includes(s.key)).map((section) => (
                  <label key={section.key} className="flex min-h-11 cursor-pointer items-center gap-3 text-sm text-fg">
                    <input
                      type="checkbox"
                      checked={effectiveSections.includes(section.key)}
                      disabled={allData}
                      onChange={(e) => toggle([section.key], e.target.checked)}
                      className="h-5 w-5 shrink-0 accent-[var(--accent)]"
                    />
                    {section.label}
                  </label>
                ))}
              </div>
            </MoreDetails>
          </FormSection>
          <FormActions>
            <Button variant="outline" onClick={() => setStep("duration")}>
              <ChevronLeft className="h-4 w-4" strokeWidth={1.75} />
              Back
            </Button>
            <Button variant="accent" onClick={() => setStep("format")} disabled={effectiveSections.length === 0}>
              Next: file type
              <ChevronRight className="h-4 w-4" strokeWidth={1.75} />
            </Button>
          </FormActions>
        </>
      ) : null}

      {step === "format" ? (
        <>
          <OptionCards
            label="File type"
            value={format}
            onChange={setFormat}
            options={[
              { value: "pdf", label: "PDF", description: "Best for sharing and printing" },
              { value: "word", label: "Word (.doc)", description: "You can edit it after" },
            ]}
          />
          {builtReport?.finance ? (
            <FormSummary>
              <FormSummaryRow
                label={`Profit, ${dateRange.label.toLowerCase()}`}
                value={formatCurrency(builtReport.finance.netProfit, currency)}
                tone={builtReport.finance.netProfit >= 0 ? "positive" : "negative"}
                strong
              />
            </FormSummary>
          ) : null}
          <FormActions>
            <Button variant="outline" onClick={() => setStep("data")}>
              <ChevronLeft className="h-4 w-4" strokeWidth={1.75} />
              Back
            </Button>
            <Button variant="outline" disabled={!builtReport || busy} onClick={() => builtReport && download(builtReport)}>
              <SkipForward className="h-4 w-4" strokeWidth={1.75} />
              Download now
            </Button>
            <Button
              variant="accent"
              disabled={!builtReport}
              onClick={() => {
                setPreviewReport(builtReport);
                setStep("preview");
              }}
            >
              <Eye className="h-4 w-4" strokeWidth={1.75} />
              Preview
            </Button>
          </FormActions>
        </>
      ) : null}

      {step === "preview" && previewReport ? (
        <>
          <div className="overflow-hidden rounded-xl border border-fg/[0.08] bg-card">
            {/* Every value from the records is escaped by buildBatchReportHtml. */}
            <div
              aria-label="Report preview"
              role="document"
              tabIndex={0}
              className="custom-scrollbar max-h-[min(50vh,420px)] overflow-y-auto"
              dangerouslySetInnerHTML={{ __html: buildBatchReportHtml(previewReport, true) }}
            />
          </div>
          <FormActions>
            <Button variant="outline" onClick={() => setStep("format")} disabled={busy}>
              <ChevronLeft className="h-4 w-4" strokeWidth={1.75} />
              Back
            </Button>
            <Button variant="outline" disabled={busy} onClick={() => share(previewReport)}>
              <MessageCircle className="h-4 w-4" strokeWidth={1.75} />
              WhatsApp
            </Button>
            <Button variant="accent" isLoading={busy} loadingText="Preparing" onClick={() => download(previewReport)}>
              <Download className="h-4 w-4" strokeWidth={1.75} />
              Download {format === "pdf" ? "PDF" : "Word"}
            </Button>
          </FormActions>
        </>
      ) : null}
    </div>
  );
}

export type ReportFlockOption = { id: string; batchName: string };

export function ReportMaker({
  flocks,
  presetId,
  preloaded,
  currency,
}: {
  flocks: ReportFlockOption[];
  /** Report on this flock only, without asking. */
  presetId?: string;
  /** The flock's data, when the page already has it. */
  preloaded?: BatchReportSource;
  currency: string;
}) {
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const [scope, setScope] = useState<"all" | "single">("all");
  const [selectedId, setSelectedId] = useState(flocks[0]?.id ?? "");
  const [loading, setLoading] = useState(false);
  const [sources, setSources] = useState<BatchReportSource[] | null>(null);

  const load = useCallback(
    async (ids: string[]) => {
      setLoading(true);
      try {
        const details = await Promise.all(ids.map((id) => api.flockDetail(id)));
        const found = details.filter((d) => d !== null);
        if (found.length === 0) toast.error("Could not load batch data for this report");
        else setSources(found);
      } catch {
        toast.error("Failed to load report data");
      } finally {
        setLoading(false);
      }
    },
    [toast],
  );

  const start = () => {
    setScope("all");
    setSelectedId(flocks[0]?.id ?? "");
    setSources(preloaded ? [preloaded] : null);
    setOpen(true);
    if (!preloaded && presetId) void load([presetId]);
  };

  const scopeLabel = !sources
    ? "Choose the flocks to report on."
    : sources.length > 1
      ? `All batches (${sources.length})`
      : sources[0].batch.batchName || "This batch";

  return (
    <>
      <button type="button" onClick={start} className={flockButtonClass("secondary", "md")}>
        <FileText className="h-4 w-4 text-fg-2" strokeWidth={1.5} />
        Make a report
      </button>

      <Dialog isOpen={open} onOpenChange={setOpen} size="2xl" title="Make a report" description={scopeLabel}>
        {sources ? (
          <ReportWizard dataSources={sources} currency={currency} />
        ) : presetId ? (
          <div className="flex flex-col items-center justify-center gap-3 py-16 text-center">
            {loading ? <Loader2 className="h-8 w-8 animate-spin text-fg-3" /> : null}
            <p className="text-sm text-fg-2">{loading ? "Getting your report ready..." : "Could not load batch data for this report"}</p>
          </div>
        ) : (
          <div className="space-y-6">
            <OptionCards
              label="Which flocks"
              hideLabel
              value={scope}
              onChange={setScope}
              options={[
                { value: "all", label: "All flocks", description: `One report for every flock (${flocks.length})` },
                { value: "single", label: "One flock", description: "A report for a single flock" },
              ]}
            />
            {scope === "single" ? (
              <SearchSelect
                label="Flock"
                value={selectedId}
                onChange={setSelectedId}
                searchPlaceholder="Search flocks"
                emptyText="No flock matches"
                options={flocks.map((f) => ({ value: f.id, label: f.batchName || "Unnamed flock" }))}
              />
            ) : null}
            <FormActions>
              <Button variant="outline" onClick={() => setOpen(false)}>
                Cancel
              </Button>
              <Button
                variant="accent"
                onClick={() => load(scope === "all" ? flocks.map((f) => f.id) : [selectedId])}
                disabled={flocks.length === 0 || (scope === "single" && !selectedId)}
                isLoading={loading}
                loadingText="Preparing"
              >
                Continue
              </Button>
            </FormActions>
          </div>
        )}
      </Dialog>
    </>
  );
}

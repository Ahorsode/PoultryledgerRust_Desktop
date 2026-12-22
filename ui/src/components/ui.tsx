// Shared controls, styled with the web's classes (form/styles.ts, quick-action.ts,
// flocks/flock-ui.tsx, ui/Dialog.tsx) so the desktop looks the same.

import { useCallback, useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { AlertCircle, Check, ChevronDown, Loader2, Search, X } from "lucide-react";
import { cn } from "../lib/format";

export const fieldStyles = {
  label: "block text-sm font-medium leading-5 text-fg",
  hint: "text-[13px] leading-5 text-fg-3",
  error: "text-[13px] font-medium leading-5 text-neg",
  control:
    "block min-h-11 w-full rounded-lg border border-fg/[0.14] bg-page px-3.5 py-2.5 text-base leading-6 text-fg " +
    "placeholder:text-fg-3 transition-[border-color,box-shadow] duration-150 " +
    "hover:border-fg/25 focus:border-accent focus:outline-none focus:ring-2 focus:ring-accent/25 " +
    "disabled:cursor-not-allowed disabled:opacity-60",
  controlInvalid: "border-neg-solid hover:border-neg-solid focus:border-neg-solid focus:ring-neg-solid/25",
};

const QUICK_TONES = {
  open: "text-accent bg-accent/10 border-accent/30 hover:bg-accent/20",
  restore: "text-steel bg-steel/10 border-steel/30 hover:bg-steel/20",
  edit: "text-steel bg-steel/10 border-steel/30 hover:bg-steel/20",
  sell: "text-accent bg-accent/10 border-accent/30 hover:bg-accent/20",
  mortality: "text-clay bg-clay/10 border-clay/30 hover:bg-clay/20",
  delete: "text-neg bg-neg/10 border-neg/30 hover:bg-neg/20",
} as const;

export function quickButtonClass(tone: keyof typeof QUICK_TONES): string {
  return `inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-lg border transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-fg/30 disabled:cursor-not-allowed disabled:opacity-50 ${QUICK_TONES[tone]}`;
}

export const QUICK_ICON = { className: "h-5 w-5", strokeWidth: 1.75 } as const;

type Variant = "accent" | "primary" | "secondary" | "outline" | "danger";

const VARIANTS: Record<Variant, string> = {
  accent: "bg-accent text-accent-fg hover:bg-accent/90",
  primary: "bg-fg text-page hover:bg-fg/90",
  secondary: "border border-fg/[0.08] bg-raised text-fg hover:bg-raised-2",
  outline: "border border-fg/[0.14] bg-transparent text-fg hover:bg-fg/[0.04]",
  danger: "bg-neg-solid text-white hover:bg-neg-solid/90",
};

export function buttonClass(variant: Variant = "secondary", className?: string): string {
  return cn(
    "inline-flex h-10 shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-lg px-4 text-sm font-medium",
    "transition-[background-color,color,border-color,transform] duration-150 active:scale-[0.98]",
    "disabled:pointer-events-none disabled:opacity-50",
    "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60",
    VARIANTS[variant],
    className,
  );
}

export function Button({
  variant = "secondary",
  isLoading,
  loadingText,
  className,
  children,
  type = "button",
  disabled,
  ...props
}: React.ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: Variant;
  isLoading?: boolean;
  loadingText?: ReactNode;
}) {
  return (
    <button
      type={type}
      disabled={disabled || isLoading}
      aria-busy={isLoading || undefined}
      className={buttonClass(variant, className)}
      {...props}
    >
      {isLoading ? (
        <>
          <Loader2 className="h-4 w-4 animate-spin" strokeWidth={1.5} />
          {loadingText ?? children}
        </>
      ) : (
        children
      )}
    </button>
  );
}

function FieldShell({
  id,
  label,
  hint,
  error,
  required,
  optional,
  children,
}: {
  id: string;
  label: string;
  hint?: string;
  error?: string | null;
  required?: boolean;
  /** Marks the label "(optional)", as the web's form kit does. */
  optional?: boolean;
  children: ReactNode;
}) {
  return (
    <div className="space-y-1.5">
      <label htmlFor={id} className={fieldStyles.label}>
        {label}
        {required ? <span className="text-fg-3"> *</span> : null}
        {optional ? <span className="ml-1.5 font-normal text-fg-3">(optional)</span> : null}
      </label>
      {children}
      {error ? (
        <p role="alert" className={fieldStyles.error}>
          {error}
        </p>
      ) : hint ? (
        <p className={fieldStyles.hint}>{hint}</p>
      ) : null}
    </div>
  );
}

export function Input({
  label,
  hint,
  error,
  unit,
  leading,
  optional,
  className,
  ...props
}: React.InputHTMLAttributes<HTMLInputElement> & {
  label: string;
  hint?: string;
  error?: string | null;
  unit?: ReactNode;
  /** An icon at the start of the box. */
  leading?: ReactNode;
  optional?: boolean;
}) {
  const id = useId();
  return (
    <FieldShell id={id} label={label} hint={hint} error={error} required={props.required} optional={optional}>
      <div className="relative">
        {leading ? (
          <span className="pointer-events-none absolute inset-y-0 left-3.5 flex items-center text-fg-3">{leading}</span>
        ) : null}
        <input
          id={id}
          aria-invalid={error ? true : undefined}
          className={cn(
            fieldStyles.control,
            error && fieldStyles.controlInvalid,
            unit ? "pr-20" : null,
            leading ? "pl-11" : null,
            className,
          )}
          {...props}
        />
        {unit ? (
          <span className="pointer-events-none absolute inset-y-0 right-3.5 flex items-center text-sm text-fg-3">
            {unit}
          </span>
        ) : null}
      </div>
    </FieldShell>
  );
}

export function Select({
  label,
  hint,
  error,
  options,
  className,
  children,
  optional,
  ...props
}: React.SelectHTMLAttributes<HTMLSelectElement> & {
  label: string;
  hint?: string;
  error?: string | null;
  /** Or pass `<option>` / `<optgroup>` children. */
  options?: Array<{ label: string; value: string }>;
  optional?: boolean;
}) {
  const id = useId();
  return (
    <FieldShell id={id} label={label} hint={hint} error={error} required={props.required} optional={optional}>
      <select
        id={id}
        aria-invalid={error ? true : undefined}
        className={cn(fieldStyles.control, error && fieldStyles.controlInvalid, className)}
        {...props}
      >
        {options
          ? options.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))
          : children}
      </select>
    </FieldShell>
  );
}

/** Segmented control (the web's `Segmented`). */
export function Segmented<T extends string>({
  label,
  hint,
  value,
  onChange,
  options,
  disabled,
}: {
  label: string;
  hint?: ReactNode;
  value: T;
  onChange: (value: T) => void;
  options: Array<{ label: string; value: T; icon?: ReactNode }>;
  disabled?: boolean;
}) {
  return (
    <div className="space-y-1.5">
      <p className={fieldStyles.label}>{label}</p>
      <div role="radiogroup" aria-label={label} className="inline-flex gap-1 rounded-lg border border-fg/[0.08] bg-card p-1">
        {options.map((o) => (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={value === o.value}
            disabled={disabled}
            onClick={() => onChange(o.value)}
            className={cn(
              "inline-flex h-8 items-center rounded-lg px-3 text-[13px] transition-colors disabled:cursor-not-allowed disabled:opacity-50",
              value === o.value ? "bg-accent font-semibold text-accent-fg shadow-sm" : "text-fg-2 hover:bg-fg/[0.04] hover:text-fg",
            )}
          >
            {o.icon ? <span className="mr-1.5 inline-flex">{o.icon}</span> : null}
            {o.label}
          </button>
        ))}
      </div>
      {hint ? <p className={fieldStyles.hint}>{hint}</p> : null}
    </div>
  );
}

const NOTE_TONES = {
  info: "border-fg/[0.08] bg-tile text-fg-2",
  success: "border-accent/30 bg-accent/10 text-fg",
  warning: "border-yolk/40 bg-yolk/10 text-fg",
} as const;

/** The web's FormNote: a short, calm note inside a form. Not for errors. */
export function FormNote({ tone = "info", children }: { tone?: keyof typeof NOTE_TONES; children: ReactNode }) {
  return <div className={cn("rounded-lg border px-3.5 py-3 text-sm leading-5", NOTE_TONES[tone])}>{children}</div>;
}

export function FormSection({
  title,
  hint,
  aside,
  children,
}: {
  title: string;
  hint?: string;
  aside?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="space-y-4">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h3 className="text-[15px] font-semibold text-fg">{title}</h3>
          {hint ? <p className="mt-0.5 text-sm text-fg-2">{hint}</p> : null}
        </div>
        {aside ? <div className="shrink-0 text-sm text-fg-2">{aside}</div> : null}
      </div>
      {children}
    </section>
  );
}

/** The web's FormError: a form-level message. */
export function FormError({ children }: { children: ReactNode }) {
  if (!children) return null;
  return (
    <div
      role="alert"
      className="flex items-start gap-2.5 rounded-lg border border-neg-solid/30 bg-neg-solid/10 px-3.5 py-3 text-sm leading-5 text-neg"
    >
      <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" strokeWidth={1.75} aria-hidden="true" />
      <div className="min-w-0 font-medium">{children}</div>
    </div>
  );
}

/** The web's FormSummary / FormSummaryRow: totals under a form. */
export function FormSummary({ title, children }: { title?: ReactNode; children: ReactNode }) {
  return (
    <div className="rounded-xl border border-fg/[0.08] bg-tile px-4 py-3">
      {title ? <p className="mb-2 text-[13px] font-medium leading-5 text-fg-3">{title}</p> : null}
      <dl className="space-y-1.5">{children}</dl>
    </div>
  );
}

export function FormSummaryRow({
  label,
  value,
  strong = false,
  tone = "default",
}: {
  label: ReactNode;
  value: ReactNode;
  strong?: boolean;
  tone?: "default" | "positive" | "negative";
}) {
  return (
    <div
      className={cn(
        "flex items-baseline justify-between gap-4",
        strong && "[&:not(:first-child)]:mt-2 [&:not(:first-child)]:border-t [&:not(:first-child)]:border-fg/[0.08] [&:not(:first-child)]:pt-2",
      )}
    >
      <dt className={cn("min-w-0 text-sm", strong ? "font-medium text-fg" : "text-fg-2")}>{label}</dt>
      <dd
        className={cn(
          "shrink-0 text-right tabular-nums",
          strong ? "text-lg font-semibold" : "text-sm font-medium",
          tone === "positive" ? "text-accent" : tone === "negative" ? "text-neg" : "text-fg",
        )}
      >
        {value}
      </dd>
    </div>
  );
}

export function FormRow({ children, alwaysInline = false }: { children: ReactNode; alwaysInline?: boolean }) {
  return <div className={cn("grid gap-4 sm:grid-cols-2", alwaysInline ? "grid-cols-2" : "grid-cols-1")}>{children}</div>;
}

export function FormActions({ note, children }: { note?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex flex-col-reverse gap-2 border-t border-fg/[0.08] pt-4 sm:flex-row sm:items-center sm:justify-end">
      {note ? <div className="min-w-0 flex-1 text-[13px] leading-5 text-fg-3">{note}</div> : null}
      {children}
    </div>
  );
}

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex="0"]';

/** Tab goes round inside the dialog instead of into the page behind it. */
function keepFocusIn(box: HTMLElement | null, event: KeyboardEvent) {
  const all = [...(box?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])].filter((el) => !el.closest("[hidden]"));
  if (!box || all.length === 0) return;
  const at = document.activeElement;
  const edge = event.shiftKey ? all[0] : all[all.length - 1];
  if (at !== edge && box.contains(at)) return;
  event.preventDefault();
  (event.shiftKey ? all[all.length - 1] : all[0]).focus();
}

/** Open dialogs, topmost last: Escape closes only the top one. */
const openDialogs: symbol[] = [];

/** Modal dialog: Escape and the backdrop close it unless `busy`. */
export function Dialog({
  isOpen,
  onOpenChange,
  title,
  description,
  busy,
  wide,
  size,
  children,
}: {
  isOpen: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: ReactNode;
  busy?: boolean;
  /** The web's `className="max-w-3xl"` dialogs. */
  wide?: boolean;
  /** The web's `max-w-md` / `max-w-2xl` dialogs. */
  size?: "md" | "2xl";
  children: ReactNode;
}) {
  const titleId = useId();
  const box = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);

  // Latest props for the key handler, so callers may pass inline functions.
  const latest = useRef({ busy, onOpenChange });
  useEffect(() => {
    latest.current = { busy, onOpenChange };
  });

  // Runs only when the dialog opens or closes: re-running it on every render
  // would pull focus back to the first field while the user is typing.
  useEffect(() => {
    if (!isOpen) return;
    const self = Symbol("dialog");
    openDialogs.push(self);
    // Where the person was, to go back there when the dialog closes.
    const opener = document.activeElement as HTMLElement | null;
    const onKey = (e: KeyboardEvent) => {
      if (openDialogs.at(-1) !== self) return;
      if (e.key === "Tab") keepFocusIn(box.current, e);
      if (e.key !== "Escape" || latest.current.busy) return;
      latest.current.onOpenChange(false);
    };
    window.addEventListener("keydown", onKey);
    // First field of the form, not the Close button in the header.
    body.current?.querySelector<HTMLElement>("input, select, textarea, button")?.focus();
    return () => {
      window.removeEventListener("keydown", onKey);
      openDialogs.splice(openDialogs.indexOf(self), 1);
      if (opener?.isConnected) opener.focus();
    };
  }, [isOpen]);

  if (!isOpen) return null;
  return (
    <div className="fixed inset-0 z-[100] flex items-center justify-center p-4">
      <div className="absolute inset-0 bg-black/70" onClick={() => !busy && onOpenChange(false)} />
      <div
        ref={box}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        className={cn("relative flex max-h-[90vh] w-full flex-col", wide ? "max-w-3xl" : size === "md" ? "max-w-md" : size === "2xl" ? "max-w-2xl" : "max-w-lg",
          " overflow-hidden rounded-xl border border-fg/[0.08] bg-card shadow-2xl")}
      >
        <div className="flex shrink-0 items-start justify-between gap-3 border-b border-fg/[0.08] py-3 pl-5 pr-3">
          <div className="min-w-0 py-1.5">
            <h2 id={titleId} className="text-lg font-semibold leading-6 text-fg">
              {title}
            </h2>
            {description ? <p className="mt-1 text-sm leading-5 text-fg-2">{description}</p> : null}
          </div>
          <button
            type="button"
            aria-label="Close"
            disabled={busy}
            onClick={() => onOpenChange(false)}
            className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-fg-3 hover:bg-fg/[0.06] hover:text-fg"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div ref={body} className="custom-scrollbar overflow-y-auto p-5">{children}</div>
      </div>
    </div>
  );
}

/** Yes/no question. The web uses `window.confirm`, which WebView2 titles "tauri.localhost says". */
export function ConfirmDialog({
  isOpen,
  onClose,
  onConfirm,
  title,
  message,
  confirmLabel,
}: {
  isOpen: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: string;
  message: string;
  confirmLabel: string;
}) {
  return (
    <Dialog isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title={title}>
      <div className="space-y-5">
        <p className="text-sm text-fg-2">{message}</p>
        <FormActions>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="danger" onClick={onConfirm}>
            {confirmLabel}
          </Button>
        </FormActions>
      </div>
    </Dialog>
  );
}

/** The web's DeleteConfirmationModal: asks for a reason (5+ characters). */
export function DeleteConfirmationDialog({
  isOpen,
  onClose,
  onConfirm,
  itemName,
  isLoading,
  serverError,
}: {
  isOpen: boolean;
  onClose: () => void;
  onConfirm: (reason: string) => void;
  itemName: string;
  isLoading?: boolean;
  serverError?: string | null;
}) {
  const [reason, setReason] = useStateReset(isOpen, "");
  const [error, setError] = useStateReset<string | null>(isOpen, null);

  const confirm = (e: React.FormEvent) => {
    e.preventDefault();
    if (isLoading) return;
    if (!reason.trim()) return setError("Enter a reason for deleting this item.");
    if (reason.trim().length < 5) return setError("Add a few more words so the reason is clear.");
    onConfirm(reason.trim());
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && onClose()}
      busy={isLoading}
      title="Delete this item?"
      description="It will be moved to the trash. Tell us why you are deleting it so there is a record."
    >
      <form onSubmit={confirm} className="space-y-5">
        <p className="rounded-lg bg-raised px-3.5 py-2.5 text-sm font-medium text-fg">{itemName}</p>
        <Input
          label="Reason for deleting"
          value={reason}
          onChange={(e) => {
            setReason(e.target.value);
            setError(null);
          }}
          placeholder="e.g. Entered twice, wrong amount, customer cancelled"
          error={error ?? serverError}
          required
        />
        <FormActions>
          <Button variant="outline" onClick={onClose} disabled={isLoading}>
            Cancel
          </Button>
          <Button type="submit" variant="danger" isLoading={isLoading} loadingText="Deleting" disabled={!reason.trim()}>
            Delete
          </Button>
        </FormActions>
      </form>
    </Dialog>
  );
}

/** useState that resets to `initial` each time `key` becomes true. */
function useStateReset<T>(key: boolean, initial: T): [T, (v: T) => void] {
  const [value, setValue] = useState(initial);
  const [lastKey, setLastKey] = useState(key);
  if (key !== lastKey) {
    setLastKey(key);
    if (key) setValue(initial);
  }
  return [value, setValue];
}

/** The web's `Textarea`. */
export function Textarea({
  label,
  hint,
  optional,
  className,
  rows = 3,
  ...props
}: React.TextareaHTMLAttributes<HTMLTextAreaElement> & { label: string; hint?: string; optional?: boolean }) {
  const id = useId();
  return (
    <FieldShell id={id} label={label} hint={hint} required={props.required} optional={optional}>
      <textarea id={id} rows={rows} className={cn(fieldStyles.control, "resize-y", className)} {...props} />
    </FieldShell>
  );
}

/** `MoreDetails`: optional fields, folded away until asked for. The fields stay in the form either way. */
export function MoreDetails({
  label = "More details",
  defaultOpen = false,
  children,
}: {
  label?: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  const panelId = useId();
  return (
    <div className="rounded-xl border border-fg/[0.08]">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((v) => !v)}
        className="flex min-h-12 w-full items-center justify-between gap-3 rounded-xl px-4 text-left text-sm font-medium text-fg transition-colors duration-150 hover:bg-fg/[0.04] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
      >
        <span>{label}</span>
        <ChevronDown
          className={cn("h-4 w-4 shrink-0 text-fg-3 transition-transform duration-150", open && "rotate-180")}
          strokeWidth={1.75}
          aria-hidden="true"
        />
      </button>
      <div id={panelId} hidden={!open} className="space-y-4 border-t border-fg/[0.08] px-4 py-4">
        {children}
      </div>
    </div>
  );
}

/** The web's `OptionCards`: a radio group drawn as cards. */
export function OptionCards<T extends string>({
  label,
  value,
  onChange,
  options,
  cols = 2,
  hideLabel,
}: {
  label: string;
  value: T | undefined;
  onChange: (value: T) => void;
  options: Array<{ value: T; label: string; description?: string; icon?: ReactNode; aside?: ReactNode }>;
  cols?: 1 | 2 | 3;
  /** Name the group for screen readers only. */
  hideLabel?: boolean;
}) {
  return (
    <div className="space-y-1.5">
      {hideLabel ? null : <p className={fieldStyles.label}>{label}</p>}
      <div
        role="radiogroup"
        aria-label={label}
        className={cn("grid grid-cols-1 gap-2", cols === 2 && "sm:grid-cols-2", cols === 3 && "sm:grid-cols-3")}
      >
        {options.map((option) => {
          const selected = option.value === value;
          return (
            <button
              key={option.value}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => onChange(option.value)}
              className={cn(
                "flex min-h-12 w-full items-start gap-3 rounded-xl border px-3.5 py-3 text-left transition-colors duration-150",
                "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60",
                selected ? "border-accent bg-accent/10" : "border-fg/[0.14] bg-page hover:border-fg/25",
              )}
            >
              {option.icon ? <span className={cn("mt-0.5 shrink-0", selected ? "text-accent" : "text-fg-3")}>{option.icon}</span> : null}
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline justify-between gap-2">
                  <span className="text-sm font-semibold leading-5 text-fg">{option.label}</span>
                  {option.aside ? <span className="shrink-0 text-[13px] text-fg-2">{option.aside}</span> : null}
                </span>
                {option.description ? <span className="mt-0.5 block text-[13px] leading-5 text-fg-2">{option.description}</span> : null}
              </span>
              <span
                aria-hidden="true"
                className={cn(
                  "mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full border",
                  selected ? "border-accent bg-accent text-accent-fg" : "border-fg/25",
                )}
              >
                {selected ? <Check className="h-3 w-3" strokeWidth={3} /> : null}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** The web's `FormSteps`: where a multi-step form is. */
export function FormSteps({
  steps,
  current,
  onStepClick,
}: {
  steps: Array<{ id: string; label: string }>;
  current: number;
  /** Makes finished steps clickable. */
  onStepClick?: (index: number) => void;
}) {
  return (
    <nav aria-label="Progress">
      <ol className="flex items-center gap-2">
        {steps.map((step, index) => {
          const done = index < current;
          const isCurrent = index === current;
          const pill = (
              <span
                className={cn(
                  "flex h-9 w-full items-center justify-center gap-2 rounded-lg border px-3 text-[13px] transition-colors duration-150",
                  isCurrent && "border-accent bg-accent font-semibold text-accent-fg",
                  done && "border-accent/40 bg-accent/10 font-medium text-accent",
                  !isCurrent && !done && "border-fg/[0.08] bg-transparent text-fg-3",
                )}
              >
                {done ? <Check className="h-3.5 w-3.5" strokeWidth={2.25} aria-hidden="true" /> : <span className="tabular-nums">{index + 1}</span>}
                <span className="truncate">{step.label}</span>
              </span>
          );
          return (
            <li key={step.id} className="min-w-0 flex-1" aria-current={isCurrent ? "step" : undefined}>
              {onStepClick && done ? (
                <button
                  type="button"
                  onClick={() => onStepClick(index)}
                  aria-label={`Back to step ${index + 1}: ${step.label}`}
                  className="block w-full rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
                >
                  {pill}
                </button>
              ) : (
                pill
              )}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

export interface SearchSelectOption {
  value: string;
  label: string;
  /** A second, quieter line: a phone number, a breed, a balance. */
  description?: string;
  /** Extra words the search should match. */
  keywords?: string;
  disabled?: boolean;
}

/**
 * The web's `SearchSelect`: a dropdown for long lists. Click to open, type to
 * narrow the list, arrow keys and Enter to pick.
 */
export function SearchSelect({
  label,
  hint,
  error,
  required,
  optional,
  options,
  value,
  onChange,
  placeholder = "Select...",
  searchPlaceholder = "Search",
  emptyText = "Nothing matches",
  disabled = false,
  searchThreshold = 7,
}: {
  label: string;
  hint?: string;
  error?: string | null;
  required?: boolean;
  optional?: boolean;
  options: SearchSelectOption[];
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  searchPlaceholder?: string;
  /** Shown when nothing matches the search. */
  emptyText?: string;
  disabled?: boolean;
  /** The search box appears once the list is longer than this. */
  searchThreshold?: number;
}) {
  const id = useId();
  const listId = `${id}-list`;
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const selected = options.find((option) => option.value === value) ?? null;
  const showSearch = options.length > searchThreshold;

  const filtered = useMemo(() => {
    const term = query.trim().toLowerCase();
    if (!term) return options;
    return options.filter((option) =>
      `${option.label} ${option.description ?? ""} ${option.keywords ?? ""}`.toLowerCase().includes(term),
    );
  }, [options, query]);

  const close = useCallback((returnFocus: boolean) => {
    setOpen(false);
    setQuery("");
    if (returnFocus) triggerRef.current?.focus();
  }, []);

  /** Open on the chosen option, as the web does. */
  const show = () => {
    setActiveIndex(Math.max(0, options.findIndex((option) => option.value === value)));
    setOpen(true);
  };

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) close(false);
    };
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
  }, [open, close]);

  useEffect(() => {
    if (!open) return;
    if (showSearch) searchRef.current?.focus();
    else listRef.current?.focus();
  }, [open, showSearch]);

  useEffect(() => {
    if (!open) return;
    listRef.current?.querySelector<HTMLElement>(`[data-index="${activeIndex}"]`)?.scrollIntoView?.({ block: "nearest" });
  }, [open, activeIndex]);

  const pick = (option: SearchSelectOption) => {
    if (option.disabled) return;
    onChange(option.value);
    close(true);
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === "Escape") {
      // Only the list closes, not the dialog around it (which listens on window).
      event.preventDefault();
      event.nativeEvent.stopImmediatePropagation();
      event.stopPropagation();
      close(true);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      setActiveIndex((index) => Math.min(index + 1, filtered.length - 1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActiveIndex((index) => Math.max(index - 1, 0));
    } else if (event.key === "Enter") {
      event.preventDefault();
      // Enter also confirms a word typed with an input method editor.
      if (event.nativeEvent.isComposing || event.keyCode === 229) return;
      const option = filtered[activeIndex];
      if (option) pick(option);
    } else if (event.key === "Tab") {
      close(false);
    }
  };

  return (
    <FieldShell id={id} label={label} hint={hint} error={error} required={required} optional={optional}>
      <div ref={rootRef} className="relative">
        <button
          ref={triggerRef}
          id={id}
          type="button"
          role="combobox"
          aria-haspopup="listbox"
          aria-expanded={open}
          aria-controls={listId}
          aria-invalid={error ? true : undefined}
          disabled={disabled}
          onClick={() => (open ? close(false) : show())}
          onKeyDown={(event) => {
            if (!open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
              event.preventDefault();
              show();
            }
          }}
          className={cn(
            fieldStyles.control,
            error && fieldStyles.controlInvalid,
            "flex items-center justify-between gap-2 text-left",
          )}
        >
          <span className={cn("truncate", !selected && "text-fg-3")}>{selected?.label ?? placeholder}</span>
          <ChevronDown className="h-4 w-4 shrink-0 text-fg-3" strokeWidth={1.75} aria-hidden="true" />
        </button>

        {open ? (
          <div
            className="absolute left-0 right-0 z-50 mt-1.5 overflow-hidden rounded-xl border border-fg/[0.14] bg-raised shadow-[0_8px_24px_var(--shadow)]"
            onKeyDown={onKeyDown}
          >
            {showSearch ? (
              <div className="relative border-b border-fg/[0.08]">
                <Search
                  className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-fg-3"
                  strokeWidth={1.75}
                  aria-hidden="true"
                />
                <input
                  ref={searchRef}
                  type="text"
                  value={query}
                  onChange={(event) => {
                    setQuery(event.target.value);
                    setActiveIndex(0);
                  }}
                  placeholder={searchPlaceholder}
                  aria-label={searchPlaceholder}
                  aria-controls={listId}
                  autoComplete="off"
                  className="h-12 w-full bg-transparent pl-10 pr-3.5 text-base text-fg placeholder:text-fg-3 focus:outline-none"
                />
              </div>
            ) : null}
            <div
              ref={listRef}
              id={listId}
              role="listbox"
              aria-label={label}
              tabIndex={-1}
              className="custom-scrollbar max-h-64 overflow-y-auto overscroll-contain p-1 focus:outline-none"
            >
              {filtered.length === 0 ? (
                <p className="px-3 py-3 text-sm text-fg-3">{emptyText}</p>
              ) : (
                filtered.map((option, index) => {
                  const isSelected = option.value === value;
                  return (
                    <button
                      key={option.value}
                      type="button"
                      role="option"
                      data-index={index}
                      aria-selected={isSelected}
                      disabled={option.disabled}
                      tabIndex={-1}
                      onClick={() => pick(option)}
                      onMouseMove={() => setActiveIndex(index)}
                      className={cn(
                        "flex min-h-11 w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-base text-fg transition-colors duration-100 disabled:cursor-not-allowed disabled:opacity-50",
                        index === activeIndex && "bg-fg/[0.08]",
                        isSelected && "font-semibold",
                      )}
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block truncate">{option.label}</span>
                        {option.description ? (
                          <span className="block truncate text-[13px] font-normal leading-5 text-fg-3">{option.description}</span>
                        ) : null}
                      </span>
                      {isSelected ? <Check className="h-4 w-4 shrink-0 text-accent" strokeWidth={2.25} aria-hidden="true" /> : null}
                    </button>
                  );
                })
              )}
            </div>
          </div>
        ) : null}
      </div>
    </FieldShell>
  );
}

/** The web's `Switch`: an on/off setting with its label on the left. */
export function Switch({
  checked,
  onChange,
  label,
  hint,
  disabled,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  hint?: string;
  disabled?: boolean;
}) {
  const id = useId();
  return (
    <div className="flex min-h-12 items-center justify-between gap-4 py-2">
      <div className="min-w-0">
        <label htmlFor={id} className="block cursor-pointer text-sm font-medium leading-5 text-fg">
          {label}
        </label>
        {hint ? <p className="mt-0.5 text-[13px] leading-5 text-fg-3">{hint}</p> : null}
      </div>
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={cn(
          "relative inline-flex h-7 w-12 shrink-0 items-center rounded-full border transition-colors duration-150",
          "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60 disabled:cursor-not-allowed disabled:opacity-50",
          checked ? "border-accent bg-accent" : "border-fg/20 bg-fg/10",
        )}
      >
        <span
          aria-hidden="true"
          className={cn(
            "inline-block h-5 w-5 rounded-full shadow-sm transition-transform duration-150",
            checked ? "translate-x-6 bg-accent-fg" : "translate-x-0.5 bg-fg-2",
          )}
        />
      </button>
    </div>
  );
}

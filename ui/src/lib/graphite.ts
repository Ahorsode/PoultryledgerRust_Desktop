// The web's graphite class tokens (src/components/ui/graphite.ts), copied so
// screens built on them look the same.

const focus = "outline-none focus-visible:ring-2 focus-visible:ring-accent/60";

export const g = {
  focus,
  card: "rounded-2xl border border-fg/[0.08] bg-card",
  well: "rounded-xl border border-fg/[0.08] bg-page",
  tile: "rounded-xl border border-fg/[0.06] bg-tile",
  hairline: "border-fg/[0.08]",
  title: "text-3xl font-medium leading-tight text-fg",
  sectionTitle: "text-lg font-medium text-fg",
  text: "text-fg",
  secondary: "text-fg-2",
  muted: "text-fg-3",
  ledger: "font-mono text-xs text-fg-3",
  buttonPrimary: `inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-lg bg-fg px-4 text-sm font-medium text-page transition-[background-color,transform] duration-150 hover:bg-fg/90 active:scale-[0.98] disabled:pointer-events-none disabled:opacity-50 ${focus}`,
  buttonSecondary: `inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-lg border border-fg/[0.08] bg-raised px-4 text-sm font-medium text-fg shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] transition-[background-color,transform] duration-150 hover:bg-raised-2 active:scale-[0.98] disabled:pointer-events-none disabled:opacity-50 ${focus}`,
  buttonQuiet: `inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-lg px-3 text-sm text-fg-2 transition-colors duration-150 hover:bg-fg/[0.06] hover:text-fg disabled:pointer-events-none disabled:opacity-50 ${focus}`,
  segmented: "flex gap-1 rounded-[10px] border border-fg/[0.08] bg-page p-1",
  segment: `h-8 whitespace-nowrap rounded-md px-3 text-sm transition-colors duration-150 ${focus}`,
  segmentOn: "bg-raised-2 font-medium text-fg shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]",
  segmentOff: "text-fg-2 hover:text-fg",
} as const;

/** The web's `ink`: the same colours for inline styles and charts. */
export const ink = {
  muted: "var(--fg-3)",
  bar: "var(--bar)",
  accent: "var(--accent)",
  yolk: "var(--yolk)",
  warning: "var(--yolk)",
  negative: "var(--neg-solid)",
  straw: "var(--straw)",
} as const;

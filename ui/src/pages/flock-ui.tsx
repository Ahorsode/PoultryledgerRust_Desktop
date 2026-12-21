// Port of poultry-pms src/app/dashboard/flocks/flock-ui.tsx and
// components/ui/WorkerStamp.tsx: the shared look of the flock screens.

import type { ReactNode } from "react";
import type { PersonView } from "../bindings/PersonView";
import { cn, formatCount } from "../lib/format";

export const tone = {
  panel: "rounded-xl border border-fg/[0.08] bg-card",
  hairline: "border-fg/[0.08]",
  text: "text-fg",
  text2: "text-fg-2",
  muted: "text-fg-3",
  accent: "text-accent",
  negative: "text-neg",
  focus: "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60",
  ease: "duration-150 ease-[cubic-bezier(0.22,1,0.36,1)]",
} as const;

type ButtonVariant = "primary" | "secondary" | "danger";
type ButtonSize = "sm" | "md";

const BUTTON_VARIANTS: Record<ButtonVariant, string> = {
  primary: "bg-fg text-page hover:bg-fg/90",
  secondary: "border border-fg/[0.08] bg-raised text-fg hover:bg-raised-2",
  danger: "border border-neg-solid/30 text-neg hover:bg-neg-solid/10",
};

const BUTTON_SIZES: Record<ButtonSize, string> = {
  sm: "h-9 px-3 text-[13px]",
  md: "h-10 px-4 text-sm",
};

export function flockButtonClass(variant: ButtonVariant = "secondary", size: ButtonSize = "md", className?: string) {
  return cn(
    "inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-lg font-medium",
    "transition-[background-color,color,border-color,transform] active:scale-[0.98]",
    "disabled:pointer-events-none disabled:opacity-50",
    tone.ease,
    tone.focus,
    BUTTON_VARIANTS[variant],
    BUTTON_SIZES[size],
    className,
  );
}

/** Square icon-only button for row actions. */
export function iconButtonClass(intent: "default" | "danger" = "default", className?: string) {
  return cn(
    "inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg",
    "transition-colors disabled:pointer-events-none disabled:opacity-50",
    tone.ease,
    tone.focus,
    tone.muted,
    intent === "danger" ? "hover:bg-neg-solid/10 hover:text-neg" : "hover:bg-fg/[0.06] hover:text-fg",
    className,
  );
}

export function segmentClass(active: boolean) {
  return cn(
    "inline-flex h-8 shrink-0 items-center gap-2 rounded-lg px-3 text-[13px] transition-colors",
    tone.ease,
    tone.focus,
    active ? "bg-accent font-semibold text-accent-fg shadow-sm" : "text-fg-2 hover:bg-fg/[0.04] hover:text-fg",
  );
}

export function Panel({ className, children, label }: { className?: string; children: ReactNode; label?: string }) {
  return (
    <section aria-label={label} className={cn(tone.panel, "overflow-hidden", className)}>
      {children}
    </section>
  );
}

export function PanelHeader({ title, right, className }: { title: ReactNode; right?: ReactNode; className?: string }) {
  return (
    <div className={cn("flex min-h-14 items-center justify-between gap-3 border-b px-5 py-3", tone.hairline, className)}>
      <h2 className={cn("text-[15px] font-medium", tone.text)}>{title}</h2>
      {right}
    </div>
  );
}

/** The head count with its alive / isolated / dead bar. */
export function HeadCount({
  current,
  initial,
  isolated,
  active = true,
  className,
}: {
  current: number;
  initial: number;
  isolated: number;
  active?: boolean;
  className?: string;
}) {
  const alive = Math.max(Number(current) || 0, 0);
  const iso = Math.max(Number(isolated) || 0, 0);
  const start = Math.max(Number(initial) || 0, alive + iso);
  const dead = Math.max(start - (alive + iso), 0);
  const total = Math.max(alive + iso + dead, 1);
  const pct = (n: number) => `${(Math.max(n, 0) / total) * 100}%`;
  return (
    <div className={cn("min-w-0", className)}>
      <div className="flex items-baseline justify-between gap-3">
        <span className="text-base">
          <span className={cn("font-mono font-semibold tabular-nums", tone.text)}>{formatCount(alive)}</span>{" "}
          <span className={cn("text-sm font-medium", tone.muted)}>{active ? "alive" : "final"}</span>
        </span>
        <span className={cn("text-sm font-medium", tone.muted)}>
          of <span className="font-mono tabular-nums">{formatCount(start)}</span>
        </span>
      </div>
      <div
        role="img"
        aria-label={`${formatCount(alive)} alive, ${formatCount(iso)} in isolation, ${formatCount(dead)} dead`}
        className="mt-2 flex h-1.5 w-full gap-px overflow-hidden rounded-full bg-fg/[0.06]"
      >
        {alive > 0 ? <span className="h-full bg-accent" style={{ width: pct(alive) }} /> : null}
        {iso > 0 ? <span className="h-full bg-yolk" style={{ width: pct(iso) }} /> : null}
        {dead > 0 ? <span className="h-full bg-neg-solid/80" style={{ width: pct(dead) }} /> : null}
      </div>
      {iso > 0 || dead > 0 ? (
        <p className={cn("mt-2 flex flex-wrap gap-x-3 gap-y-1 text-sm font-medium", tone.text2)}>
          {iso > 0 ? (
            <span className="inline-flex items-center gap-1.5">
              <span className="h-1.5 w-1.5 rounded-full bg-yolk" />
              <span className="font-mono tabular-nums">{formatCount(iso)}</span> isolated
            </span>
          ) : null}
          {dead > 0 ? (
            <span className="inline-flex items-center gap-1.5">
              <span className="h-1.5 w-1.5 rounded-full bg-neg-solid" />
              <span className="font-mono tabular-nums">{formatCount(dead)}</span> dead
            </span>
          ) : null}
        </p>
      ) : null}
    </div>
  );
}

/** `WorkerStamp`: who logged an entry, as initials with a hover card. */
export function WorkerStamp({ user }: { user?: PersonView | null }) {
  if (!user) return null;
  return (
    <div className="group/worker relative ml-2 inline-block align-middle">
      <div className="flex h-6 w-6 cursor-help items-center justify-center rounded-full border border-emerald-100 bg-emerald-50 text-xs font-medium text-emerald-600 shadow-sm transition-colors hover:bg-emerald-100">
        {user.initials}
      </div>
      <div className="absolute bottom-full right-0 z-50 mb-2 hidden group-hover/worker:block">
        <div className="whitespace-nowrap rounded-lg border border-fg/[0.08] bg-card px-3 py-1.5 text-xs text-fg">
          <p className="font-medium">{user.fullName || "System"}</p>
          <p className="text-xs text-fg-3">{user.role}</p>
        </div>
      </div>
    </div>
  );
}

// Port of poultry-pms src/app/dashboard/mortality/DeathSourceDialog.tsx: the
// last step before deaths are saved. Each answer takes them off another count.

import type { ElementType } from "react";
import { Bird, ShieldAlert } from "lucide-react";
import { Button, Dialog } from "../components/ui";
import { cn, formatCount } from "../lib/format";

export type DeathSource = "active" | "quarantine";

const birds = (n: number) => `${formatCount(n)} ${n === 1 ? "bird" : "birds"}`;

export function DeathSourceDialog({
  isOpen,
  count,
  activeCount,
  quarantineCount,
  saving,
  onChoose,
  onCancel,
}: {
  isOpen: boolean;
  /** How many birds are being recorded as dead. */
  count: number;
  activeCount: number;
  quarantineCount: number;
  saving: boolean;
  onChoose: (source: DeathSource) => void;
  onCancel: () => void;
}) {
  const options: { source: DeathSource; icon: ElementType; title: string; available: number; note: string }[] = [
    { source: "active", icon: Bird, title: "Active flock", available: activeCount, note: `${birds(activeCount)} in the flock now` },
    {
      source: "quarantine",
      icon: ShieldAlert,
      title: "Quarantine",
      available: quarantineCount,
      note: quarantineCount > 0 ? `${birds(quarantineCount)} in quarantine now` : "No birds in quarantine",
    },
  ];

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && onCancel()}
      busy={saving}
      title="Where did they die?"
      description={`Recording ${birds(count)} as dead`}
    >
      <div className="space-y-3 pb-2">
        <ul className="space-y-2">
          {options.map(({ source, icon: Icon, title, available, note }) => {
            const tooMany = count > available;
            return (
              <li key={source}>
                <button
                  type="button"
                  disabled={saving || tooMany}
                  onClick={() => onChoose(source)}
                  className="flex min-h-16 w-full items-center gap-3 rounded-xl border border-fg/[0.06] bg-tile px-4 py-3 text-left outline-none transition-colors duration-150 hover:bg-raised focus-visible:ring-2 focus-visible:ring-accent/60 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <span
                    className={cn(
                      "flex h-10 w-10 shrink-0 items-center justify-center rounded-lg",
                      source === "active" ? "bg-accent/10 text-accent" : "bg-yolk/10 text-yolk",
                    )}
                  >
                    <Icon className="h-5 w-5" strokeWidth={1.75} aria-hidden="true" />
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block text-sm font-medium text-fg">{title}</span>
                    <span className="block text-xs text-fg-2">{tooMany && available > 0 ? `Only ${birds(available)} here` : note}</span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
        <Button variant="outline" className="w-full" onClick={onCancel} disabled={saving}>
          {saving ? "Saving…" : "Go back"}
        </Button>
      </div>
    </Dialog>
  );
}

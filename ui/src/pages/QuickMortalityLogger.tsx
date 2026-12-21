// Port of poultry-pms src/app/dashboard/mortality/QuickMortalityLogger.tsx.

import { useState, type ReactNode } from "react";
import { Plus } from "lucide-react";
import type { FlockView } from "../bindings/FlockView";
import type { IsolationRoomView } from "../bindings/IsolationRoomView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import type { MortalityReason } from "../bindings/MortalityReason";
import { formatCount } from "../lib/format";
import { Dialog } from "../components/ui";
import { HealthEventForm } from "./HealthEventForm";

function sentenceCase(text: string) {
  const lower = text.toLowerCase();
  return lower.charAt(0).toUpperCase() + lower.slice(1);
}

export function QuickMortalityLogger({
  flocks,
  catalog,
  reasons,
  rooms,
  kind,
  headerAside,
  onChanged,
}: {
  /** Active units only. */
  flocks: FlockView[];
  catalog: LivestockCatalog;
  reasons: MortalityReason[];
  rooms: IsolationRoomView[];
  kind: "DEAD" | "SICK";
  headerAside?: ReactNode;
  onChanged: () => void;
}) {
  const [selected, setSelected] = useState<FlockView | null>(null);
  const isDead = kind === "DEAD";
  const label = (f: FlockView) => f.batchName || `Unit ${flocks.findIndex((x) => x.id === f.id) + 1}`;

  return (
    <div>
      <div className="mb-4 flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div>
          <h2 className="text-lg font-medium text-fg">{isDead ? "Log deaths" : "Isolate birds"}</h2>
          <p className="mt-1 text-sm text-fg-2">
            {isDead ? "Pick a flock to record birds that died" : "Pick a flock to move sick birds into isolation"}
          </p>
        </div>
        {headerAside}
      </div>

      {flocks.length > 0 ? (
        <ul className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
          {flocks.map((f) => (
            <li key={f.id}>
              <button
                type="button"
                onClick={() => setSelected(f)}
                aria-label={isDead ? `Log deaths for ${label(f)}` : `Isolate birds from ${label(f)}`}
                className="group flex w-full items-center justify-between gap-3 rounded-xl border border-fg/[0.06] bg-tile px-4 py-3 text-left outline-none transition-colors duration-150 hover:bg-raised focus-visible:ring-2 focus-visible:ring-accent/60"
              >
                <span className="min-w-0">
                  <span className="block truncate text-sm font-medium text-fg">{label(f)}</span>
                  <span className="block truncate font-mono text-xs tabular-nums text-fg-3">
                    {sentenceCase(f.typeLabel)} · {formatCount(f.currentCount)}{" "}
                    {(catalog.categories.find((c) => c.value === f.type)?.unit ?? "units").toLowerCase()}
                  </span>
                </span>
                <Plus className="h-4 w-4 shrink-0 text-fg-3 transition-colors duration-150 group-hover:text-fg" strokeWidth={1.5} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="rounded-xl border border-dashed border-fg/[0.08] py-8 text-center text-sm text-fg-2">
          {isDead ? "No active batches to log deaths for" : "No active batches to isolate birds from"}
        </p>
      )}

      <Dialog
        isOpen={Boolean(selected)}
        onOpenChange={(open) => !open && setSelected(null)}
        title={isDead ? "Record deaths" : "Isolate sick birds"}
        description={selected ? label(selected) : undefined}
      >
        {selected ? (
          <HealthEventForm
            batch={selected}
            catalog={catalog}
            reasons={reasons}
            rooms={rooms}
            defaultKind={kind}
            onRoomAdded={onChanged}
            onDone={() => {
              setSelected(null);
              onChanged();
            }}
          />
        ) : null}
      </Dialog>
    </div>
  );
}

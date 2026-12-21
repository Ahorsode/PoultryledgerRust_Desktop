// Port of poultry-pms src/app/dashboard/quarantine (QuarantineView,
// NewRoomButton), IsolationRoomForm and flocks/InfirmaryManagement.

import { useState } from "react";
import { Check, Plus } from "lucide-react";
import type { FlockView } from "../bindings/FlockView";
import type { IsolationRoomView } from "../bindings/IsolationRoomView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import type { MortalityReason } from "../bindings/MortalityReason";
import { api, asCommandError } from "../lib/commands";
import { formatCount } from "../lib/format";
import { Button, Dialog, FormActions, Input } from "../components/ui";
import { useToast } from "../components/toast";
import { QuickMortalityLogger } from "./QuickMortalityLogger";

const card = "rounded-2xl border border-fg/[0.08] bg-card p-5";
const birds = (n: number) => `${formatCount(n)} ${n === 1 ? "bird" : "birds"}`;

function RoomList({ rooms }: { rooms: IsolationRoomView[] }) {
  return (
    <div className="sm:max-w-md sm:text-right">
      <p className="mb-2 text-xs font-semibold text-fg-2">
        Isolation rooms <span className="font-mono tabular-nums">· {rooms.length}</span>
      </p>
      {rooms.length > 0 ? (
        <ul className="flex flex-wrap gap-2 sm:justify-end">
          {rooms.map((room) => (
            <li key={room.id} className="rounded-xl border border-fg/[0.06] bg-tile px-3 py-2 text-left">
              <p className="truncate text-sm font-semibold text-fg">{room.name}</p>
              <p className="font-mono text-xs tabular-nums text-fg-3">Holds {birds(room.capacity)}</p>
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-sm text-fg-2">No rooms yet. Add one with New room.</p>
      )}
    </div>
  );
}

function RoomForm({ onCreated }: { onCreated: () => void }) {
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<{ field: string | null; message: string } | null>(null);
  const [name, setName] = useState("");
  const [capacity, setCapacity] = useState("");

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (saving) return;
    const holds = parseInt(capacity, 10);
    if (Number.isNaN(holds) || holds < 0) {
      setError({ field: "capacity", message: "Enter how many birds the room can hold. It cannot be less than zero." });
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await api.isolationRoomCreate(name, holds);
      onCreated();
    } catch (err) {
      const ce = asCommandError(err);
      setError({ field: ce.field, message: ce.message || "The room could not be added. Try again." });
    } finally {
      setSaving(false);
    }
  }

  return (
    <form onSubmit={submit} noValidate className="space-y-4">
      <Input
        label="Room name"
        placeholder="e.g. Sick bay A"
        required
        value={name}
        disabled={saving}
        onChange={(e) => setName(e.target.value)}
        error={error?.field === "name" ? error.message : null}
      />
      <Input
        label="How many birds it holds"
        type="number"
        min="0"
        unit="birds"
        placeholder="e.g. 50"
        required
        value={capacity}
        disabled={saving}
        onChange={(e) => setCapacity(e.target.value)}
        error={error?.field === "capacity" ? error.message : null}
      />
      {error && !error.field ? (
        <p role="alert" className="text-sm font-medium text-neg">
          {error.message}
        </p>
      ) : null}
      <FormActions>
        <Button type="submit" variant="accent" isLoading={saving} loadingText="Adding room">
          <Plus className="h-4 w-4" strokeWidth={1.75} />
          Add room
        </Button>
      </FormActions>
    </form>
  );
}

/** Return recovered birds to their house, or record the ones that died. */
export function Infirmary({ flocks, canEdit, onChanged }: { flocks: FlockView[]; canEdit: boolean; onChanged: () => void }) {
  const toast = useToast();
  const [busy, setBusy] = useState<string | null>(null);
  const [counts, setCounts] = useState<Record<string, string>>({});
  const isolated = flocks.filter((f) => f.isolationCount > 0);
  const total = isolated.reduce((sum, f) => sum + f.isolationCount, 0);

  async function act(f: FlockView, kind: "RECOVER" | "DEAD") {
    if (busy) return;
    // Empty means "all of them", as the placeholder says. Anything typed is
    // sent as it is, so 0 is refused rather than read as "all".
    const typed = counts[f.id]?.trim();
    const count = typed ? Number(typed) : f.isolationCount;
    if (!Number.isInteger(count) || count <= 0 || count > f.isolationCount) {
      toast.error(`Enter a count from 1 to ${f.isolationCount}`);
      return;
    }
    setBusy(`${f.id}-${kind}`);
    try {
      if (kind === "RECOVER") await api.isolationReturn(f.id, count);
      else await api.isolationDeath(f.id, count);
      toast.success(kind === "RECOVER" ? `${birds(count)} returned to the house` : `${birds(count)} recorded as dead`);
      setCounts((c) => ({ ...c, [f.id]: "" }));
      onChanged();
    } catch (err) {
      toast.error(asCommandError(err).message || "Something went wrong, try again");
    } finally {
      setBusy(null);
    }
  }

  return (
    <div>
      <div className="mb-4 flex items-baseline justify-between gap-3">
        <div>
          <h2 className="text-lg font-medium text-fg">Birds in isolation</h2>
          <p className="mt-1 text-sm text-fg-2">Return recovered birds to their house, or record the ones that died</p>
        </div>
        {isolated.length > 0 ? <span className="shrink-0 font-mono text-xs tabular-nums text-fg-3">{birds(total)}</span> : null}
      </div>

      {isolated.length > 0 ? (
        <ul className="space-y-2">
          {isolated.map((f) => (
            <li
              key={f.id}
              className="flex flex-col gap-4 rounded-xl border border-fg/[0.06] bg-tile px-4 py-4 lg:flex-row lg:items-center lg:justify-between"
            >
              <div className="min-w-0">
                <p className="truncate text-base font-medium text-fg">{f.batchName}</p>
                <p className="mt-1 flex items-center gap-2 text-sm text-fg-2">
                  <span className="h-1.5 w-1.5 rounded-full bg-yolk" />
                  <span className="tabular-nums">{birds(f.isolationCount)} in isolation</span>
                </p>
              </div>
              {canEdit ? (
                <div className="flex flex-col gap-3 sm:flex-row sm:items-end">
                  <div className="sm:w-40">
                    <Input
                      label="How many"
                      type="number"
                      unit="birds"
                      placeholder={`All ${f.isolationCount}`}
                      min="1"
                      max={f.isolationCount}
                      value={counts[f.id] ?? ""}
                      disabled={busy !== null}
                      onChange={(e) => {
                        if (Number(e.target.value) > f.isolationCount) {
                          toast.error(`Only ${f.isolationCount} birds are in isolation`);
                          return;
                        }
                        setCounts((c) => ({ ...c, [f.id]: e.target.value }));
                      }}
                    />
                  </div>
                  <div className="flex gap-3">
                    <Button
                      variant="outline"
                      className="h-11"
                      onClick={() => act(f, "RECOVER")}
                      disabled={busy !== null}
                      isLoading={busy === `${f.id}-RECOVER`}
                      loadingText="Returning"
                    >
                      <Check className="h-4 w-4 text-pos" strokeWidth={1.75} />
                      Recovered
                    </Button>
                    <Button
                      variant="danger"
                      className="h-11"
                      onClick={() => act(f, "DEAD")}
                      disabled={busy !== null}
                      isLoading={busy === `${f.id}-DEAD`}
                      loadingText="Saving"
                    >
                      Died
                    </Button>
                  </div>
                </div>
              ) : null}
            </li>
          ))}
        </ul>
      ) : (
        <div className="rounded-xl border border-dashed border-fg/[0.08] px-6 py-12 text-center">
          <p className="text-base font-medium text-fg">No birds in isolation</p>
          <p className="mt-2 text-sm text-fg-2">Every bird is in its house</p>
        </div>
      )}
    </div>
  );
}

export default function QuarantinePage({
  flocks,
  rooms,
  catalog,
  reasons,
  canEdit,
  onChanged,
}: {
  flocks: FlockView[];
  rooms: IsolationRoomView[];
  catalog: LivestockCatalog;
  reasons: MortalityReason[];
  canEdit: boolean;
  onChanged: () => void;
}) {
  const [addingRoom, setAddingRoom] = useState(false);

  return (
    <div className="mx-auto max-w-7xl space-y-6 px-4 py-8">
      <div className="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
        <div>
          <h1 className="text-3xl font-medium leading-tight text-fg">Quarantine and isolation</h1>
          <p className="mt-2 text-sm text-fg-2">Isolate sick birds, then return them to their house or record the loss</p>
        </div>
        {canEdit && (
          <Button variant="accent" className="h-11 px-5" onClick={() => setAddingRoom(true)}>
            <Plus className="h-4 w-4" strokeWidth={2} />
            New room
          </Button>
        )}
      </div>

      <section className={card}>
        {canEdit ? (
          <QuickMortalityLogger
            flocks={flocks.filter((f) => f.status === "active")}
            catalog={catalog}
            reasons={reasons}
            rooms={rooms}
            kind="SICK"
            headerAside={<RoomList rooms={rooms} />}
            onChanged={onChanged}
          />
        ) : (
          <RoomList rooms={rooms} />
        )}
      </section>

      <section className={card}>
        <Infirmary flocks={flocks} canEdit={canEdit} onChanged={onChanged} />
      </section>

      <Dialog isOpen={addingRoom} onOpenChange={setAddingRoom} title="New isolation room" description="A room set aside for sick birds.">
        <RoomForm
          onCreated={() => {
            setAddingRoom(false);
            onChanged();
          }}
        />
      </Dialog>
    </div>
  );
}

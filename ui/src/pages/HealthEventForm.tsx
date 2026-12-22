// Port of LivestockForm mode="mortality" (poultry-pms flocks/FlockForm.tsx):
// birds that died, or sick birds moved to isolation.

import { useState } from "react";
import type { FlockView } from "../bindings/FlockView";
import type { IsolationRoomView } from "../bindings/IsolationRoomView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import type { MortalityReason } from "../bindings/MortalityReason";
import { api, asCommandError } from "../lib/commands";
import { formatCount } from "../lib/format";
import { Button, FormActions, FormRow, FormSection, Input, Segmented, Select } from "../components/ui";
import { useToast } from "../components/toast";
import { DeathSourceDialog, type DeathSource } from "./DeathSourceDialog";

type Kind = "DEAD" | "SICK";

export function HealthEventForm({
  batch,
  catalog,
  reasons,
  rooms,
  defaultKind,
  onDone,
  onRoomAdded,
}: {
  batch: FlockView;
  catalog: LivestockCatalog;
  reasons: MortalityReason[];
  rooms: IsolationRoomView[];
  /** Fixes the kind; without it the form asks "What happened". */
  defaultKind?: Kind;
  onDone: () => void;
  onRoomAdded: () => void;
}) {
  const toast = useToast();
  const [saving, setSaving] = useState(false);
  const [askSource, setAskSource] = useState(false);
  const [error, setError] = useState<{ field: string; message: string } | null>(null);
  const [kind, setKind] = useState<Kind>(defaultKind ?? "DEAD");
  const [count, setCount] = useState("");
  const [roomId, setRoomId] = useState(rooms[0]?.id ?? "");
  const [newRoom, setNewRoom] = useState({ name: "", capacity: "" });
  const [category, setCategory] = useState("Unknown");
  const [subCategory, setSubCategory] = useState("Unknown cause yet");
  const [reason, setReason] = useState("");

  const isSick = kind === "SICK";
  const quarantined = batch.isolationCount;
  // A death can come from the flock or from quarantine; the last question checks which.
  const left = isSick ? batch.currentCount : Math.max(batch.currentCount, quarantined);
  const unit = catalog.categories.find((c) => c.value === batch.type)?.unit ?? "units";
  const details = reasons.find((r) => r.category === category)?.details ?? [];
  const errorFor = (field: string) => (error?.field === field ? error.message : null);

  /** What must be filled in before asking where the birds died. */
  function missing() {
    if (!(Math.trunc(Number(count)) >= 1)) return { field: "count", message: "Enter how many birds" };
    if (!category) return { field: "category", message: "Select a cause" };
    if (category !== "Unknown" && !subCategory) return { field: "subCategory", message: "Select one" };
    return null;
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (saving) return;
    if (isSick) return save();
    const problem = missing();
    setError(problem);
    if (!problem) setAskSource(true);
  }

  async function save(source?: DeathSource) {
    setSaving(true);
    setError(null);
    try {
      let room = isSick ? roomId : "";
      if (room === "add_new") {
        if (!newRoom.name) {
          toast.error("Enter a name for the new room");
          return;
        }
        room = (await api.isolationRoomCreate(newRoom.name, Number(newRoom.capacity) || 0)).id;
        // Keep the new room selected, so a retry does not add it twice.
        setRoomId(room);
        onRoomAdded();
      }
      const input = {
        batchId: batch.id,
        type: kind,
        count: Number(count) || 0,
        isolationRoomId: room || null,
        category,
        subCategory: category === "Unknown" ? "Unknown cause yet" : subCategory,
        reason,
      };
      if (source === "quarantine") await api.quarantineDeathLog(input);
      else await api.healthEventLog(input);
      toast.success(isSick ? "Birds moved to isolation" : source === "quarantine" ? "Deaths in quarantine recorded" : "Deaths recorded");
      onDone();
    } catch (err) {
      const ce = asCommandError(err);
      if (ce.field && ["count", "category", "subCategory"].includes(ce.field)) {
        setError({ field: ce.field, message: ce.message });
      } else {
        toast.error(ce.message || "That could not be saved. Try again.");
      }
    } finally {
      setSaving(false);
      setAskSource(false);
    }
  }

  return (
    <>
    <form onSubmit={submit} noValidate>
      <fieldset disabled={saving} className="min-w-0 space-y-6">
        {!defaultKind && (
          <Segmented
            label="What happened"
            value={kind}
            onChange={(k) => setKind(k as Kind)}
            options={[
              { value: "DEAD", label: "Died" },
              { value: "SICK", label: "Sick" },
            ]}
          />
        )}

        <FormSection title="How many">
          <Input
            label={isSick ? "Sick birds" : "Birds that died"}
            type="number"
            min="0"
            unit={unit}
            required
            placeholder="e.g. 3"
            value={count}
            onChange={(e) => {
              setError(null);
              // Like the web, typing past the flock's head count does nothing.
              if (Number(e.target.value) <= left) setCount(e.target.value);
            }}
            hint={
              !isSick && quarantined > 0
                ? `${formatCount(batch.currentCount)} in this flock, ${formatCount(quarantined)} in quarantine`
                : `${formatCount(batch.currentCount)} in this flock now`
            }
            error={errorFor("count")}
          />
          {isSick && (
            <>
              <Select
                label="Move to isolation room"
                options={[
                  { label: "No room", value: "" },
                  ...rooms.map((r) => ({ label: `${r.name} (holds ${r.capacity})`, value: r.id })),
                  { label: "Add a new room", value: "add_new" },
                ]}
                value={roomId}
                onChange={(e) => setRoomId(e.target.value)}
              />
              {roomId === "add_new" && (
                <FormRow>
                  <Input
                    label="New room name"
                    placeholder="e.g. Room A"
                    required
                    value={newRoom.name}
                    onChange={(e) => setNewRoom({ ...newRoom, name: e.target.value })}
                  />
                  <Input
                    label="Holds"
                    type="number"
                    min="0"
                    unit="birds"
                    placeholder="e.g. 50"
                    required
                    value={newRoom.capacity}
                    onChange={(e) => Number(e.target.value) >= 0 && setNewRoom({ ...newRoom, capacity: e.target.value })}
                  />
                </FormRow>
              )}
            </>
          )}
        </FormSection>

        <FormSection title="Why">
          <Select
            label="Cause"
            required
            options={[{ label: "Select a cause", value: "" }, ...reasons.map((r) => ({ label: r.category, value: r.category }))]}
            value={category}
            onChange={(e) => {
              setError(null);
              setCategory(e.target.value);
              setSubCategory("");
            }}
            error={errorFor("category")}
          />
          {category && category !== "Unknown" && (
            <Select
              label="What exactly"
              required
              options={[{ label: "Select one", value: "" }, ...details.map((d) => ({ label: d, value: d }))]}
              value={subCategory}
              onChange={(e) => {
                setError(null);
                setSubCategory(e.target.value);
              }}
              error={errorFor("subCategory")}
            />
          )}
          <Input label="Notes" placeholder="e.g. Found near the drinkers" value={reason} onChange={(e) => setReason(e.target.value)} />
        </FormSection>

        <FormActions>
          <Button variant="outline" onClick={onDone}>
            Cancel
          </Button>
          <Button type="submit" variant="accent" isLoading={saving} loadingText={isSick ? "Moving birds" : "Saving"}>
            {isSick ? "Move to isolation" : "Record deaths"}
          </Button>
        </FormActions>
      </fieldset>
    </form>
    <DeathSourceDialog
      isOpen={askSource}
      count={Number(count) || 0}
      activeCount={batch.currentCount}
      quarantineCount={quarantined}
      saving={saving}
      onChoose={(source) => void save(source)}
      onCancel={() => setAskSource(false)}
    />
    </>
  );
}

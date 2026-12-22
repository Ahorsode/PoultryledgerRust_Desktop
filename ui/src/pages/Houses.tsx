// Port of poultry-pms src/app/dashboard/houses/HousesContent.tsx.

import { useState } from "react";
import { Edit2, Home, Loader2, Plus, Trash2 } from "lucide-react";
import type { HouseView } from "../bindings/HouseView";
import { api, asCommandError } from "../lib/commands";
import { formatCount } from "../lib/format";
import { Button, ConfirmDialog, Dialog, FormActions, Input, QUICK_ICON, quickButtonClass } from "../components/ui";
import { useToast } from "../components/toast";

export default function HousesPage({
  houses,
  canEdit,
  onChanged,
  openAddOnLoad = false,
}: {
  houses: HouseView[];
  canEdit: boolean;
  onChanged: () => void;
  /** The dashboard's "Add house". */
  openAddOnLoad?: boolean;
}) {
  const toast = useToast();
  const [isAdding, setIsAdding] = useState(openAddOnLoad && canEdit);
  const [editingHouse, setEditingHouse] = useState<HouseView | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const [deletingHouseId, setDeletingHouseId] = useState<string | null>(null);
  const [confirmingHouse, setConfirmingHouse] = useState<HouseView | null>(null);
  const [fieldError, setFieldError] = useState<{ field: string; message: string } | null>(null);

  async function save(e: React.FormEvent<HTMLFormElement>, id: string | null) {
    e.preventDefault();
    if (isSaving) return;
    const form = new FormData(e.currentTarget);
    const name = String(form.get("name") ?? "");
    const capacity = parseInt(String(form.get("capacity") ?? ""), 10);
    setIsSaving(true);
    setFieldError(null);
    try {
      await api.houseSave({ id, name, capacity: Number.isNaN(capacity) ? 0 : capacity });
      toast.success(id ? "House updated" : "House added");
      setIsAdding(false);
      setEditingHouse(null);
      onChanged();
    } catch (err) {
      const e = asCommandError(err);
      if (e.field) setFieldError({ field: e.field, message: e.message });
      else toast.error(e.message || (id ? "The house could not be updated. Try again." : "The house could not be added. Try again."));
    } finally {
      setIsSaving(false);
    }
  }

  async function handleDelete(id: string) {
    if (deletingHouseId === id) return;
    setConfirmingHouse(null);
    setDeletingHouseId(id);
    try {
      await api.houseDelete(id);
      toast.success("House deleted successfully");
      onChanged();
    } catch (err) {
      toast.error(asCommandError(err).message || "Failed to delete house");
    } finally {
      setDeletingHouseId(null);
    }
  }

  const errorFor = (field: string) => (fieldError?.field === field ? fieldError.message : null);

  return (
    <div className="mx-auto max-w-7xl space-y-5 px-3 py-7">
      <div className="flex flex-col items-start justify-between gap-4 rounded-md border border-fg/[0.08] bg-card p-5 shadow-sm sm:flex-row sm:items-center">
        <div>
          <h1 className="text-3xl font-semibold leading-tight text-fg">Houses</h1>
          <p className="mt-2 text-sm text-fg-2">The houses your flocks live in</p>
        </div>
        {canEdit && (
          <Button variant="accent" onClick={() => { setFieldError(null); setIsAdding(true); }}>
            <Plus className="h-4 w-4" />
            Add house
          </Button>
        )}
      </div>

      <Dialog
        isOpen={isAdding}
        onOpenChange={(open) => !isSaving && setIsAdding(open)}
        busy={isSaving}
        title="Add a house"
        description="A place on your farm where a flock lives."
      >
        <form onSubmit={(e) => save(e, null)} className="space-y-5">
          <Input label="House name" name="name" placeholder="e.g. House 1" required error={errorFor("name")} />
          <Input
            label="How many it holds"
            name="capacity"
            type="number"
            min="0"
            unit="birds"
            placeholder="e.g. 2000"
            required
            error={errorFor("capacity")}
          />
          <FormActions>
            <Button variant="outline" onClick={() => setIsAdding(false)} disabled={isSaving}>
              Cancel
            </Button>
            <Button type="submit" variant="accent" isLoading={isSaving} loadingText="Saving">
              Add house
            </Button>
          </FormActions>
        </form>
      </Dialog>

      <Dialog
        isOpen={Boolean(editingHouse)}
        onOpenChange={(open) => !open && !isSaving && setEditingHouse(null)}
        busy={isSaving}
        title="Edit house"
        description={editingHouse?.name}
      >
        {editingHouse ? (
          <form key={editingHouse.id} onSubmit={(e) => save(e, editingHouse.id)} className="space-y-5">
            <Input label="House name" name="name" defaultValue={editingHouse.name} required error={errorFor("name")} />
            <Input
              label="How many it holds"
              name="capacity"
              type="number"
              min="0"
              unit="birds"
              defaultValue={editingHouse.capacity}
              required
              error={errorFor("capacity")}
            />
            <FormActions>
              <Button variant="outline" onClick={() => setEditingHouse(null)} disabled={isSaving}>
                Cancel
              </Button>
              <Button type="submit" variant="accent" isLoading={isSaving} loadingText="Saving">
                Save changes
              </Button>
            </FormActions>
          </form>
        ) : null}
      </Dialog>

      <ConfirmDialog
        isOpen={Boolean(confirmingHouse)}
        onClose={() => setConfirmingHouse(null)}
        onConfirm={() => confirmingHouse && handleDelete(confirmingHouse.id)}
        title={`Delete ${confirmingHouse?.name ?? "house"}?`}
        message="Are you sure you want to delete this house? This cannot be undone."
        confirmLabel="Delete"
      />

      <div className="grid grid-cols-1 gap-5 md:grid-cols-3">
        {houses.map((house) => (
          <div
            key={house.id}
            className="group rounded-xl border border-dashed border-fg/[0.08] bg-card shadow-sm transition-colors hover:border-fg/[0.12] hover:shadow-md"
          >
            <div className="flex flex-row items-center justify-between p-5 pb-2">
              <h2 className="flex items-center gap-2 text-lg font-medium text-fg">
                <Home className="h-4 w-4 text-fg-3" />
                {house.name}
              </h2>
              {canEdit && (
                <div className="flex items-center gap-2">
                  <button
                    aria-label="Edit house"
                    title="Edit house"
                    onClick={() => { setFieldError(null); setEditingHouse(house); }}
                    disabled={deletingHouseId === house.id}
                    className={quickButtonClass("edit")}
                  >
                    <Edit2 {...QUICK_ICON} />
                  </button>
                  <button
                    aria-label="Delete house"
                    title="Delete house"
                    onClick={() => setConfirmingHouse(house)}
                    disabled={deletingHouseId === house.id}
                    className={quickButtonClass("delete")}
                  >
                    {deletingHouseId === house.id ? <Loader2 className="h-5 w-5 animate-spin" /> : <Trash2 {...QUICK_ICON} />}
                  </button>
                </div>
              )}
            </div>
            <div className="p-5 pt-2">
              <div className="flex justify-between text-sm">
                <span className="font-medium text-fg-3">Capacity</span>
                <span className="font-medium text-fg">{formatCount(house.capacity)} livestock</span>
              </div>
            </div>
          </div>
        ))}

        {houses.length === 0 && (
          <div className="col-span-full rounded-lg border-2 border-dashed border-fg/[0.08] py-16 text-center">
            <p className="font-medium text-fg-3">No houses yet. Add your first house so you can keep flocks in it.</p>
          </div>
        )}
      </div>
    </div>
  );
}

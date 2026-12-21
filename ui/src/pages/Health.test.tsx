// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { FlockView } from "../bindings/FlockView";
import type { HealthItemView } from "../bindings/HealthItemView";
import type { ScheduleView } from "../bindings/ScheduleView";
import { HealthScheduleManager, usageLabel } from "./Health";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const flock = { id: "b1", batchName: "Layers", typeLabel: "Layer", status: "active" } as FlockView;
const gumboro: HealthItemView = { id: "g", itemName: "Gumboro", stockLevel: "1", unit: "dose", usageType: "ONE_TIME" };
const amoxil: HealthItemView = { id: "a", itemName: "Amoxil", stockLevel: "500", unit: "ml", usageType: "QUANTITY" };
const schedule = (over: Partial<ScheduleView>): ScheduleView => ({
  id: "s1",
  name: "Gumboro",
  scheduledDate: "2020-01-01T00:00:00.000Z",
  status: "PENDING",
  notes: null,
  quantity: "1",
  usageType: "ONE_TIME",
  unit: "dose",
  batchId: "b1",
  batchName: "Layers",
  ...over,
});

beforeEach(() => {
  invoke.mockReset().mockResolvedValue(null);
});
afterEach(cleanup);

function manager(props: Partial<Parameters<typeof HealthScheduleManager>[0]> = {}) {
  const onChanged = vi.fn();
  const utils = render(
    <HealthScheduleManager
      vaccinations={[]}
      medications={[]}
      activeBatches={[flock]}
      vaccineInventory={[gumboro]}
      medicineInventory={[amoxil]}
      canEdit
      onChanged={onChanged}
      {...props}
    />,
  );
  return { user: userEvent.setup(), onChanged, ...utils };
}

describe("HealthScheduleManager", () => {
  it("stages several schedules and saves them together", async () => {
    const { user, onChanged } = manager();
    await user.selectOptions(screen.getByLabelText("Flock"), "b1");
    await user.selectOptions(screen.getByLabelText("Vaccine"), "Gumboro");
    expect(screen.getByText("Used once, with no amount to measure.")).toBeTruthy();
    expect(screen.queryByLabelText("Amount")).toBeNull();
    await user.click(screen.getByRole("button", { name: /Add another/ }));
    expect(screen.getByText("Layers · Layer · Used once")).toBeTruthy();

    await user.click(screen.getByRole("radio", { name: /Medicine/ }));
    await user.selectOptions(screen.getByLabelText("Medicine"), "Amoxil");
    expect((screen.getByLabelText("Measured in") as HTMLInputElement).value).toBe("ml");
    await user.type(screen.getByLabelText("Amount"), "250");
    await user.click(screen.getByRole("button", { name: "Save 2 schedules" }));

    expect(invoke).toHaveBeenCalledWith("health_schedules_create", {
      entries: [
        expect.objectContaining({ type: "VACCINATION", batchId: "b1", name: "Gumboro", usageType: "ONE_TIME", quantity: "1", unit: "dose" }),
        expect.objectContaining({ type: "MEDICATION", batchId: "b1", name: "Amoxil", usageType: "QUANTITY", quantity: "250", unit: "ml" }),
      ],
    });
    expect(onChanged).toHaveBeenCalledOnce();
  });

  it("saves a new item to stock, then picks it", async () => {
    invoke.mockResolvedValueOnce({ itemName: "Lasota", message: '"Lasota" added to inventory — select it below to schedule.' });
    const { user, rerender, onChanged } = manager();
    await user.selectOptions(screen.getByLabelText("Vaccine"), "__custom__");
    await user.type(screen.getByLabelText("Name of the new vaccine"), "Lasota");
    await user.click(screen.getByRole("button", { name: "Save “Lasota” to stock" }));
    expect(invoke).toHaveBeenCalledWith("health_item_register", {
      input: { type: "VACCINATION", name: "Lasota", usageType: "ONE_TIME", quantity: null, unit: "dose" },
    });
    expect(await screen.findByText('"Lasota" added to inventory — select it below to schedule.')).toBeTruthy();

    const lasota = { ...gumboro, id: "l", itemName: "Lasota" };
    rerender(
      <HealthScheduleManager
        vaccinations={[]}
        medications={[]}
        activeBatches={[flock]}
        vaccineInventory={[gumboro, lasota]}
        medicineInventory={[amoxil]}
        canEdit
        onChanged={onChanged}
      />,
    );
    expect((screen.getByLabelText("Vaccine") as HTMLSelectElement).value).toBe("Lasota");
  });

  it("shows the action's stock message", async () => {
    invoke.mockRejectedValueOnce({ message: '"Gumboro" is one-time use and has already been used.', field: null });
    const { user } = manager();
    await user.selectOptions(screen.getByLabelText("Flock"), "b1");
    await user.selectOptions(screen.getByLabelText("Vaccine"), "Gumboro");
    await user.click(screen.getByRole("button", { name: "Add schedule" }));
    expect((await screen.findByRole("alert")).textContent).toContain('"Gumboro" is one-time use and has already been used.');
  });

  it("changes status, deletes and flags overdue schedules", async () => {
    const { user } = manager({ vaccinations: [schedule({})] });
    const list = screen.getByRole("region", { name: "Vaccination schedule" });
    expect(within(list).getByText("· Overdue")).toBeTruthy();
    expect(within(list).getByText("One-time")).toBeTruthy();
    await user.selectOptions(within(list).getByLabelText("Status"), "COMPLETED");
    expect(invoke).toHaveBeenCalledWith("health_schedule_status", { kind: "VACCINATION", id: "s1", status: "COMPLETED" });
    await user.click(within(list).getByRole("button", { name: "Delete schedule" }));
    expect(invoke).toHaveBeenCalledWith("health_schedule_delete", { kind: "VACCINATION", id: "s1" });
  });

  it("is read-only without health edit", () => {
    manager({ canEdit: false, medications: [schedule({ id: "m", status: "COMPLETED" })] });
    expect(screen.getByText("You have read-only access to health schedules.")).toBeTruthy();
    expect(screen.getByText("COMPLETED")).toBeTruthy();
    expect(screen.getByText("No vaccinations scheduled yet.")).toBeTruthy();
  });
});

describe("usageLabel", () => {
  it("labels amounts and one-time use", () => {
    expect(usageLabel({ quantity: "2.50", usageType: "QUANTITY", unit: null })).toBe("2.5 units");
    expect(usageLabel({ quantity: "1", usageType: "ONE_TIME", unit: "dose" })).toBe("One-time");
    expect(usageLabel({ quantity: null, usageType: null, unit: null })).toBeNull();
  });
});

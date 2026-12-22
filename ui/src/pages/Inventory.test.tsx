// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import type { InventoryItemView } from "../bindings/InventoryItemView";
import type { InventoryPageView } from "../bindings/InventoryPageView";
import type { InventoryUsageView } from "../bindings/InventoryUsageView";
import { ToastProvider } from "../components/toast";
import { formatCurrency } from "../lib/format";
import InventoryPage, { eggDisplay } from "./Inventory";
import InventoryUsagePage from "./InventoryUsage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => {
  cleanup();
  mockInvoke.mockReset();
});

function stock(over: Partial<InventoryItemView>): InventoryItemView {
  return {
    id: "i1",
    itemName: "Layer mash",
    stockLevel: "12.5",
    unit: "bags",
    category: "FEED",
    costPerUnit: "250",
    usageType: null,
    supplierId: null,
    user: { initials: "AO", fullName: "Ama Owusu", role: "OWNER" },
    ...over,
  };
}

const active: InventoryPageView = {
  items: [
    stock({}),
    stock({ id: "i2", itemName: "Gumboro", stockLevel: "3", unit: "doses", category: "VACCINE", costPerUnit: null }),
    stock({ id: "i3", itemName: "Trays", stockLevel: "1200", unit: "units", category: "OTHER" }),
  ],
  usedUpCount: 2,
  eggStock: { totalEggs: 95, batches: [{ batchId: "b1", batchName: "Layers A", eggsRemaining: 95 }] },
  suppliers: [{ id: "s1", name: "Agro Ltd" }],
};

function respond(page: InventoryPageView, used?: InventoryPageView) {
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    if (cmd === "inventory_page") return (args as { usedUp: boolean }).usedUp ? used : page;
    return undefined;
  });
}

function show(canEdit = true) {
  const onChanged = vi.fn();
  const onOpenItem = vi.fn();
  render(
    <ToastProvider>
      <InventoryPage canEdit={canEdit} currency="GHS" eggsPerCrate={30} onChanged={onChanged} onOpenItem={onOpenItem} />
    </ToastProvider>,
  );
  return { onChanged, onOpenItem };
}

describe("the stock list", () => {
  it("shows eggs in crates, counts by type and groups the tables", async () => {
    respond(active);
    show();
    expect(await screen.findByText("Egg inventory (active batches)")).toBeTruthy();
    expect(screen.getByText("+ 5 eggs remaining")).toBeTruthy();
    expect(screen.getByText("3 crates / 5 eggs")).toBeTruthy();
    expect(screen.getByText("Total SKUs").previousElementSibling?.textContent).toBe("3");
    expect(screen.getByText("Feed items").previousElementSibling?.textContent).toBe("1");
    expect(screen.getByText("12.5")).toBeTruthy();
    expect(screen.getByText("1,200")).toBeTruthy();
    expect(screen.getAllByText(formatCurrency(250, "GHS"))).toHaveLength(2);
    expect(eggDisplay(61, 30)).toEqual({ crates: 2, remainder: 1 });
  });

  it("switches to used-up stock and opens an item's history", async () => {
    respond(active, { items: [stock({ id: "u1", itemName: "Old mash", stockLevel: "0" })], usedUpCount: 2, eggStock: { totalEggs: 0, batches: [] }, suppliers: [] });
    const { onOpenItem } = show();
    await screen.findByText("Gumboro");
    await userEvent.click(screen.getByRole("button", { name: /Used up/ }));
    expect(await screen.findByText("Old mash")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Edit item" })).toBeNull();
    await userEvent.click(screen.getByText("Old mash"));
    expect(onOpenItem).toHaveBeenCalledWith("u1");
  });

  it("hides changes from people who cannot edit stock", async () => {
    respond(active);
    show(false);
    await screen.findByText("Gumboro");
    expect(screen.queryByRole("button", { name: /Add item/ })).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete item" })).toBeNull();
  });
});

describe("adding and changing stock", () => {
  it("adds feed bought part-paid from a supplier", async () => {
    respond(active);
    const { onChanged } = show();
    await screen.findByText("Gumboro");
    await userEvent.click(screen.getByRole("button", { name: /Add item/ }));
    const dialog = screen.getByRole("dialog", { name: "Add to stock" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Add to stock" }));
    expect(await screen.findByText("Enter a name for the item")).toBeTruthy();
    await userEvent.type(within(dialog).getByLabelText(/Item name/), "Broiler starter");
    await userEvent.click(within(dialog).getByRole("button", { name: "+ 1 bag" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "+ ½ bag" }));
    expect((within(dialog).getByLabelText(/Bags in stock/) as HTMLInputElement).value).toBe("1.50");
    await userEvent.type(within(dialog).getByLabelText(/Cost for one bag/), "200");
    expect(within(dialog).getByText("Value of this stock").nextElementSibling?.textContent).toBe(formatCurrency(300, "GHS"));
    await userEvent.selectOptions(within(dialog).getByLabelText(/Supplier/), "s1");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Part paid" }));
    await userEvent.type(within(dialog).getByLabelText(/Paid so far/), "100");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add to stock" }));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expect(mockInvoke).toHaveBeenCalledWith("inventory_create", {
      input: {
        itemName: "Broiler starter",
        stockLevel: "1.5",
        unit: "bags",
        category: "FEED",
        costPerUnit: "200",
        supplierId: "s1",
        paymentPlan: "installments",
        amountPaid: "100",
      },
    });
  });

  it("keeps a vaccine used once at one, and a one-time supplier paid in full", async () => {
    respond(active);
    show();
    await screen.findByText("Gumboro");
    await userEvent.click(screen.getByRole("button", { name: /Add item/ }));
    const dialog = screen.getByRole("dialog", { name: "Add to stock" });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Vaccine" }));
    expect((within(dialog).getByLabelText(/Counted in/) as HTMLInputElement).value).toBe("doses");
    await userEvent.type(within(dialog).getByLabelText(/Item name/), "Newcastle");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Used once" }));
    expect((within(dialog).getByLabelText(/In stock/) as HTMLInputElement).value).toBe("1");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Not paid" }));
    await userEvent.selectOptions(within(dialog).getByLabelText(/Supplier/), "onetime");
    expect(within(dialog).getByText("A one-time supplier is always paid in full.")).toBeTruthy();
    expect((within(dialog).getByRole("radio", { name: "Paid in full" }) as HTMLButtonElement).disabled).toBe(true);
    await userEvent.click(within(dialog).getByRole("button", { name: "Add to stock" }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("inventory_create", expect.anything()));
    const call = mockInvoke.mock.calls.find(([c]) => c === "inventory_create")!;
    expect(call[1]).toEqual({
      input: { itemName: "Newcastle", stockLevel: "1", unit: "doses", category: "VACCINE", usageType: "ONE_TIME", paymentPlan: "full" },
    });
  });

  it("edits an item and deletes one with a reason", async () => {
    respond(active);
    show();
    await screen.findByText("Gumboro");
    await userEvent.click(screen.getAllByRole("button", { name: "Edit item" })[0]);
    const dialog = screen.getByRole("dialog", { name: "Edit item" });
    expect((within(dialog).getByLabelText(/Item name/) as HTMLInputElement).value).toBe("Layer mash");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save changes" }));
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("inventory_update", {
        id: "i1",
        input: { itemName: "Layer mash", stockLevel: "12.5", unit: "bags", category: "FEED", costPerUnit: "250" },
      }),
    );

    await userEvent.click(screen.getAllByRole("button", { name: "Delete item" })[1]);
    const del = screen.getByRole("dialog", { name: "Delete this item?" });
    await userEvent.type(within(del).getByLabelText(/Reason for deleting/), "Expired stock");
    await userEvent.click(within(del).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("inventory_delete", { id: "i2", reason: "Expired stock" }));
  });
});

describe("an item's usage", () => {
  const usage: InventoryUsageView = {
    item: stock({ id: "v1", itemName: "Gumboro", stockLevel: "0", unit: "doses", category: "VACCINE", costPerUnit: "0.5" }),
    usageHistory: [
      {
        id: "s2",
        date: "2026-12-15T08:00:00.000Z",
        quantity: "1",
        unit: "doses",
        batchId: "b1",
        batchName: "Layers A",
        kind: "VACCINATION",
        status: "PENDING",
        recordedBy: null,
      },
      {
        id: "f1",
        date: "2026-12-10T08:00:00.000Z",
        quantity: "1500",
        unit: "doses",
        batchId: null,
        batchName: null,
        kind: "MEDICATION",
        status: null,
        recordedBy: "Kofi Mensah",
      },
    ],
    isUsedUp: true,
  };

  it("lists each use with its flock and totals them", async () => {
    mockInvoke.mockResolvedValue(usage);
    const onOpenFlock = vi.fn();
    render(<InventoryUsagePage id="v1" currency="GHS" onBack={() => {}} onOpenFlock={onOpenFlock} />);
    expect(await screen.findByText("Fully used up")).toBeTruthy();
    expect(screen.getByText("1,501 doses")).toBeTruthy();
    expect(screen.getByText(`${formatCurrency(0.5, "GHS")} / doses`)).toBeTruthy();
    expect(screen.getByText("(batch not linked)", { exact: false })).toBeTruthy();
    expect(screen.getByText("Logged by Kofi Mensah")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Layers A" }));
    expect(onOpenFlock).toHaveBeenCalledWith("b1");
  });

  it("says so when the item is gone", async () => {
    mockInvoke.mockResolvedValue(null);
    render(<InventoryUsagePage id="v1" currency="GHS" onBack={() => {}} onOpenFlock={() => {}} />);
    expect(await screen.findByText(/This item was not found/)).toBeTruthy();
  });
});

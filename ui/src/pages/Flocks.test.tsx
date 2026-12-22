// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { FlockView } from "../bindings/FlockView";
import type { HouseView } from "../bindings/HouseView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import { ToastProvider } from "../components/toast";
import FlocksPage from "./Flocks";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
afterEach(cleanup);

const flock = {
  id: "b1",
  batchName: "Layers",
  houseName: "House 1",
  kind: "POULTRY_LAYER",
  typeLabel: "Layer",
  breedLabel: "ISA Brown",
  status: "active",
  statusLabel: "Active",
  isActive: true,
  arrivalDate: "2026-12-01T00:00:00.000Z",
  initialCount: 100,
  currentCount: 100,
  isolationCount: 0,
  alive: 100,
  dead: 0,
  start: 100,
  recordedBy: null,
} as unknown as FlockView;
const catalog: LivestockCatalog = { categories: [], growthTargets: [], statuses: [] };

function show(canEdit: boolean, houses: HouseView[] = []) {
  const onOpen = vi.fn();
  const onSell = vi.fn();
  render(
    <ToastProvider>
      <FlocksPage
        flocks={[flock]}
        houses={houses}
        catalog={catalog}
        reasons={[]}
        rooms={[]}
        canEdit={canEdit}
        canManageHouses={false}
        currency="GHS"
        onChanged={vi.fn()}
        onOpen={onOpen}
        onSell={onSell}
        onOpenReports={vi.fn()}
      />
    </ToastProvider>,
  );
  return { user: userEvent.setup(), onOpen, onSell };
}

describe("FlocksPage", () => {
  it("offers Quick sell to people who can edit flocks", async () => {
    const { user, onSell, onOpen } = show(true);
    await user.click(screen.getByRole("button", { name: "Quick sell" }));
    expect(onSell).toHaveBeenCalledWith("b1");
    expect(onOpen).not.toHaveBeenCalled();
    cleanup();
    show(false);
    expect(screen.queryByRole("button", { name: "Quick sell" })).toBeNull();
  });

  it("opens a unit's page from Manage, even without edit rights", async () => {
    const { user, onOpen } = show(false);
    expect(screen.queryByRole("button", { name: "Edit unit" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Manage" }));
    expect(onOpen).toHaveBeenCalledWith("b1");
  });

  it("opens on a double-click of the row but not of its buttons", () => {
    const { onOpen } = show(true);
    fireEvent.doubleClick(screen.getByRole("button", { name: "Edit unit" }));
    expect(onOpen).not.toHaveBeenCalled();
    fireEvent.doubleClick(screen.getByText("ISA Brown"));
    expect(onOpen).toHaveBeenCalledWith("b1");
  });

  it("asks what a new flock cost right after adding it", async () => {
    const mockInvoke = vi.mocked(invoke);
    mockInvoke.mockImplementation(async (cmd) => (cmd === "flock_create" ? { id: "new" } : undefined));
    const { user } = show(true, [{ id: "h1", name: "House 1" } as HouseView]);
    await user.click(screen.getByRole("button", { name: "Add unit" }));
    const form = screen.getByRole("dialog", { name: "Add a flock" });
    await user.type(within(form).getByLabelText(/Flock name/), "Broilers March");
    await user.selectOptions(within(form).getByLabelText(/^House/), "h1");
    await user.type(within(form).getByLabelText(/Number at arrival/), "200");
    await user.click(within(form).getByRole("button", { name: "Add flock and continue" }));

    const costs = await screen.findByRole("dialog", { name: "What did this flock cost?" });
    expect(screen.queryByRole("dialog", { name: "Add a flock" })).toBeNull();
    const price = within(costs).getByLabelText(/Price for one/);
    await user.clear(price);
    await user.type(price, "12.5");
    await user.click(within(costs).getByRole("button", { name: "Add another cost" }));
    await user.type(within(costs).getByLabelText(/What for/), "Agent fee");
    await user.type(within(costs).getByLabelText(/^Amount/), "40");
    expect(within(costs).getByText("GH₵2,540.00")).toBeTruthy();
    await user.click(within(costs).getByRole("button", { name: "Save costs" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(mockInvoke).toHaveBeenCalledWith("batch_financials", {
      input: { batchId: "new", actualCost: "2500", carriageInward: "0", otherExpenses: [{ label: "Agent fee", amount: "40" }] },
    });
  });
});

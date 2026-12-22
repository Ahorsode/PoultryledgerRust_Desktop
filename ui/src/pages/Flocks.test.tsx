// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { FlockView } from "../bindings/FlockView";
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

function show(canEdit: boolean) {
  const onOpen = vi.fn();
  const onSell = vi.fn();
  render(
    <ToastProvider>
      <FlocksPage
        flocks={[flock]}
        houses={[]}
        catalog={catalog}
        reasons={[]}
        rooms={[]}
        canEdit={canEdit}
        canManageHouses={false}
        onChanged={vi.fn()}
        onOpen={onOpen}
        onSell={onSell}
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
});

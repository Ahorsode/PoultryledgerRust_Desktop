// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { FlockView } from "../bindings/FlockView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import { ToastProvider } from "../components/toast";
import { HealthEventForm } from "./HealthEventForm";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

beforeEach(() => {
  invoke.mockReset().mockResolvedValue({ id: "m1" });
});
afterEach(cleanup);

function show(batch: Partial<FlockView>, defaultKind: "DEAD" | "SICK" = "DEAD") {
  const onDone = vi.fn();
  render(
    <ToastProvider>
      <HealthEventForm
        batch={{ id: "b1", type: "POULTRY_BROILER", currentCount: 100, isolationCount: 0, ...batch } as unknown as FlockView}
        catalog={{ categories: [] } as unknown as LivestockCatalog}
        reasons={[
          { category: "Disease", details: ["Gumboro"] },
          { category: "Unknown", details: ["Unknown cause yet"] },
        ]}
        rooms={[]}
        defaultKind={defaultKind}
        onDone={onDone}
        onRoomAdded={() => {}}
      />
    </ToastProvider>,
  );
  return { user: userEvent.setup(), onDone };
}

it("asks where the birds died and saves the answer", async () => {
  const { user, onDone } = show({ isolationCount: 6 });
  expect(screen.getByText("100 in this flock, 6 in quarantine")).toBeTruthy();
  await user.type(screen.getByLabelText(/Birds that died/), "5");
  await user.click(screen.getByRole("button", { name: "Record deaths" }));
  expect(invoke).not.toHaveBeenCalled();
  expect(screen.getByText("Recording 5 birds as dead")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: /^Quarantine/ }));
  expect(invoke).toHaveBeenCalledWith("quarantine_death_log", {
    input: expect.objectContaining({ batchId: "b1", count: 5, category: "Unknown", subCategory: "Unknown cause yet" }),
  });
  expect(await screen.findByText("Deaths in quarantine recorded")).toBeTruthy();
  expect(onDone).toHaveBeenCalledOnce();
});

it("keeps the flock's own deaths as they were, with no quarantine to choose", async () => {
  const { user } = show({});
  await user.type(screen.getByLabelText(/Birds that died/), "5");
  await user.click(screen.getByRole("button", { name: "Record deaths" }));
  expect(screen.getByRole<HTMLButtonElement>("button", { name: /^Quarantine\s*No birds in quarantine/ }).disabled).toBe(true);
  await user.click(screen.getByRole("button", { name: /^Active flock/ }));
  expect(invoke).toHaveBeenCalledWith("health_event_log", { input: expect.objectContaining({ type: "DEAD", count: 5 }) });
});

it("asks for what is missing first, and never asks about sick birds", async () => {
  const { user } = show({});
  await user.click(screen.getByRole("button", { name: "Record deaths" }));
  expect(screen.getByText("Enter how many birds")).toBeTruthy();
  expect(screen.queryByRole("dialog")).toBeNull();
  cleanup();
  const sick = show({}, "SICK");
  await sick.user.type(screen.getByLabelText(/Sick birds/), "2");
  await sick.user.click(screen.getByRole("button", { name: "Move to isolation" }));
  expect(invoke).toHaveBeenCalledWith("health_event_log", { input: expect.objectContaining({ type: "SICK", count: 2 }) });
});

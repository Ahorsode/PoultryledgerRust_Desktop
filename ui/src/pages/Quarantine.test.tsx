// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { FlockView } from "../bindings/FlockView";
import { ToastProvider } from "../components/toast";
import { Infirmary } from "./Quarantine";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const flock = { id: "b1", batchName: "Broilers", isolationCount: 5 } as FlockView;

beforeEach(() => {
  invoke.mockReset().mockResolvedValue(null);
});
afterEach(cleanup);

function show() {
  const onChanged = vi.fn();
  render(
    <ToastProvider>
      <Infirmary flocks={[flock]} canEdit onChanged={onChanged} />
    </ToastProvider>,
  );
  return { user: userEvent.setup(), onChanged };
}

describe("Infirmary", () => {
  it("returns every isolated bird when the count is left empty", async () => {
    const { user, onChanged } = show();
    await user.click(screen.getByRole("button", { name: "Recovered" }));
    expect(invoke).toHaveBeenCalledWith("isolation_return", { batchId: "b1", count: 5 });
    expect(await screen.findByText("5 birds returned to the house")).toBeTruthy();
    expect(onChanged).toHaveBeenCalledOnce();
  });

  it("records only the typed number of deaths", async () => {
    const { user } = show();
    await user.type(screen.getByLabelText("How many"), "2");
    await user.click(screen.getByRole("button", { name: "Died" }));
    expect(invoke).toHaveBeenCalledWith("isolation_death", { batchId: "b1", count: 2 });
  });

  it("refuses 0 instead of reading it as all, and never accepts more than are isolated", async () => {
    const { user } = show();
    const input = screen.getByLabelText<HTMLInputElement>("How many");
    await user.type(input, "0");
    await user.click(screen.getByRole("button", { name: "Died" }));
    expect(screen.getByRole("status").textContent).toBe("Enter a count from 1 to 5");
    await user.clear(input);
    await user.type(input, "9");
    expect(input.value).toBe("");
    expect(invoke).not.toHaveBeenCalled();
  });
});

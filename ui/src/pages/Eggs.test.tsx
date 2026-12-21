// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { EggLogView } from "../bindings/EggLogView";
import type { EggSettingsView } from "../bindings/EggSettingsView";
import type { FlockView } from "../bindings/FlockView";
import { ToastProvider } from "../components/toast";
import { EggForm } from "./EggForm";
import { collectionTotals, formatCratesAndEggs } from "./Eggs";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const layers = { id: "b1", batchName: "Layers A", typeLabel: "Poultry layer", type: "POULTRY_LAYER" } as FlockView;
const settings: EggSettingsView = {
  defaultEggUnit: "crate",
  allowEggUnitChange: false,
  defaultEggSortMode: "unsorted",
  allowEggSortModeChange: true,
  eggsPerCrate: 30,
};

beforeEach(() => {
  invoke.mockReset().mockResolvedValue({ id: "e1" });
});
afterEach(cleanup);

function show(log?: EggLogView) {
  const onSaved = vi.fn();
  render(
    <ToastProvider>
      <EggForm batches={[layers]} settings={settings} log={log} onClose={() => {}} onSaved={onSaved} />
    </ToastProvider>,
  );
  return { user: userEvent.setup(), onSaved };
}

describe("EggForm", () => {
  it("counts crates and loose eggs as good eggs, unusable on top", async () => {
    const { user, onSaved } = show();
    await user.type(screen.getByLabelText(/Full crates/), "3");
    await user.type(screen.getByLabelText("Loose eggs"), "4");
    await user.type(screen.getByLabelText("Unusable eggs"), "2");
    expect(screen.getByText("96 eggs")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Save eggs" }));
    expect(invoke).toHaveBeenCalledWith("egg_create", {
      batchId: "b1",
      input: expect.objectContaining({ eggsCollected: 94, unusableCount: 2, qualityGrade: "MEDIUM", isSorted: false }),
    });
    expect(onSaved).toHaveBeenCalledOnce();
  });

  it("caps loose eggs below a full crate", async () => {
    const { user } = show();
    const loose = screen.getByLabelText<HTMLInputElement>("Loose eggs");
    await user.type(loose, "45");
    expect(loose.value).toBe("29");
  });

  it("will not let sorted sizes pass the good eggs", async () => {
    const { user } = show();
    await user.type(screen.getByLabelText(/Full crates/), "1");
    await user.click(screen.getByRole("radio", { name: "Sorted" }));
    await user.type(screen.getByLabelText("Small"), "20");
    const medium = screen.getByLabelText<HTMLInputElement>("Medium");
    await user.type(medium, "11");
    expect(medium.value).toBe("1");
    expect(screen.getByText("21 of 30 sorted")).toBeTruthy();
  });

  it("edits the good eggs of a saved collection", async () => {
    const log = {
      id: "e9",
      batchId: "b1",
      eggsCollected: 66,
      unusableCount: 6,
      cratesCollected: null,
      eggsRemaining: 60,
      logDate: "2026-12-20T00:00:00.000Z",
      isSorted: false,
      qualityGrade: "LARGE",
    } as EggLogView;
    const { user } = show(log);
    expect(screen.queryByLabelText("Flock")).toBeNull();
    expect(screen.getByLabelText<HTMLInputElement>(/Good eggs/).value).toBe("60");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    expect(invoke).toHaveBeenCalledWith("egg_update", {
      id: "e9",
      input: expect.objectContaining({ eggsCollected: 60, unusableCount: 6, qualityGrade: "LARGE", logDate: "2026-12-20" }),
    });
  });
});

describe("egg totals", () => {
  it("formats crates like the web", () => {
    expect(formatCratesAndEggs(0, 30)).toBe("0 crates");
    expect(formatCratesAndEggs(94, 30)).toBe("3 crates / 4 eggs");
    expect(formatCratesAndEggs(30, 30)).toBe("1 crate");
  });

  it("sums today and the last 7 days", () => {
    const now = new Date(2026, 11, 21, 15, 0);
    const at = (d: Date) => ({ logDate: d.toISOString(), eggsCollected: 10 }) as EggLogView;
    const logs = [at(new Date(2026, 11, 21, 6)), at(new Date(2026, 11, 18)), at(new Date(2026, 11, 1))];
    expect(collectionTotals(logs, now)).toEqual({ todayTotal: 10, weekTotal: 20 });
  });
});

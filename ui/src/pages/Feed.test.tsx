// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { FeedingLogView } from "../bindings/FeedingLogView";
import type { FlockView } from "../bindings/FlockView";
import type { StockItemView } from "../bindings/StockItemView";
import { ToastProvider } from "../components/toast";
import { FeedFormulationForm, feedingTotals, mixableItems } from "./Feed";
import { FeedForm, parseFeedSource } from "./FeedForm";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const flock = { id: "b1", batchName: "Broilers", breedLabel: "Ross 308", status: "active" } as FlockView;
const item = (id: string, itemName: string, stockLevel: string, category = "FEED") =>
  ({ id, itemName, stockLevel, unit: "bags", category, eggCategoryId: null, isFeed: true, isLowStock: true }) as StockItemView;
const maize = item("maize", "Maize", "10");
const soya = item("soya", "Soya meal", "4");

beforeEach(() => {
  invoke.mockReset().mockResolvedValue({ id: "x" });
});
afterEach(cleanup);

function wrap(ui: React.ReactNode) {
  render(<ToastProvider>{ui}</ToastProvider>);
  return userEvent.setup();
}

describe("FeedForm", () => {
  it("records a quick amount from stock", async () => {
    const onSaved = vi.fn();
    const user = wrap(
      <FeedForm
        batches={[flock]}
        inventory={[maize]}
        formulations={[]}
        onClose={() => {}}
        onSaved={onSaved}
        onCreateMix={() => {}}
        onAddStock={() => {}}
      />,
    );
    await user.click(screen.getByRole("button", { name: "½ bag" }));
    await user.click(screen.getByRole("button", { name: "Save feeding" }));
    expect(invoke).toHaveBeenCalledWith("feeding_create", {
      input: expect.objectContaining({ batchId: "b1", feedTypeId: "maize", formulationId: null, amountConsumed: "0.5" }),
    });
    expect(onSaved).toHaveBeenCalledOnce();
  });

  it("shows the server's stock message", async () => {
    invoke.mockRejectedValueOnce({ message: "Insufficient stock for Maize (2 bags available)", field: null });
    const user = wrap(
      <FeedForm
        batches={[flock]}
        inventory={[maize]}
        formulations={[]}
        onClose={() => {}}
        onSaved={() => {}}
        onCreateMix={() => {}}
        onAddStock={() => {}}
      />,
    );
    await user.type(screen.getByLabelText(/Bags used/), "3");
    await user.click(screen.getByRole("button", { name: "Save feeding" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Insufficient stock for Maize (2 bags available)");
  });

  it("offers stock or a mix when there is no feed", async () => {
    const onAddStock = vi.fn();
    const user = wrap(
      <FeedForm
        batches={[flock]}
        inventory={[]}
        formulations={[]}
        onClose={() => {}}
        onSaved={() => {}}
        onCreateMix={() => {}}
        onAddStock={onAddStock}
      />,
    );
    expect(screen.getByText("No feed to record yet")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Add feed stock" }));
    expect(onAddStock).toHaveBeenCalledOnce();
  });

  it("keeps the flock, feed and date of a saved feeding", () => {
    const log = {
      id: "f1",
      batchId: "b1",
      feedTypeId: null,
      formulationId: "m1",
      amountConsumed: "2",
      logDate: "2026-12-20T00:00:00.000Z",
    } as FeedingLogView;
    wrap(
      <FeedForm
        log={log}
        batches={[flock]}
        inventory={[]}
        formulations={[{ id: "m1", name: "Starter mix", type: "STARTER", stockLevel: "3", ingredients: [] }]}
        onClose={() => {}}
        onSaved={() => {}}
        onCreateMix={() => {}}
        onAddStock={() => {}}
      />,
    );
    expect(screen.getByLabelText<HTMLSelectElement>(/^Feed/).disabled).toBe(true);
    expect(screen.getByText("The date of a saved feeding cannot be changed.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Save changes" })).toBeTruthy();
  });
});

describe("FeedFormulationForm", () => {
  it("caps bags at the stock and sends the mix", async () => {
    const onSuccess = vi.fn();
    const user = wrap(
      <FeedFormulationForm
        inventoryItems={[maize, soya]}
        feedTypes={[{ label: "Starter", value: "STARTER" }]}
        onSuccess={onSuccess}
        onClose={() => {}}
        onAddStock={() => {}}
      />,
    );
    await user.type(screen.getByLabelText(/Mix name/), "Starter mix");
    await user.click(screen.getByRole("button", { name: /Add ingredient/ }));
    await user.type(screen.getByLabelText("Bags"), "12");
    expect(await screen.findByText("You only have 10 bags in stock")).toBeTruthy();
    expect(screen.getByLabelText<HTMLInputElement>("Bags").value).toBe("10");
    await user.click(screen.getByRole("button", { name: /Add ingredient/ }));
    expect(screen.getByRole("button", { name: /Add ingredient/ }).hasAttribute("disabled")).toBe(true);
    await user.click(screen.getByRole("button", { name: "Save feed mix" }));
    expect(invoke).toHaveBeenCalledWith("formulation_create", {
      input: {
        name: "Starter mix",
        type: "STARTER",
        ingredients: [
          { inventoryId: "maize", bags: "10" },
          { inventoryId: "soya", bags: "" },
        ],
      },
    });
  });
});

describe("feed helpers", () => {
  it("parses feed sources", () => {
    expect(parseFeedSource("inv_a")).toEqual({ feedTypeId: "a", formulationId: null });
    expect(parseFeedSource("form_b")).toEqual({ feedTypeId: null, formulationId: "b" });
    expect(parseFeedSource("")).toEqual({ feedTypeId: null, formulationId: null });
  });

  it("mixes only plain feed items", () => {
    const egg = { ...item("e", "Egg feed", "2"), eggCategoryId: null };
    const lower = item("l", "Grower", "2", "feed");
    expect(mixableItems([maize, egg, lower, item("v", "Vaccine", "1", "MEDICINE")]).map((i) => i.id)).toEqual(["maize", "l"]);
  });

  it("sums bags fed today and this week", () => {
    const now = new Date(2026, 11, 21, 15);
    const at = (d: Date, bags: string) => ({ logDate: d.toISOString(), amountConsumed: bags }) as FeedingLogView;
    expect(feedingTotals([at(new Date(2026, 11, 21, 7), "1.5"), at(new Date(2026, 11, 17), "2"), at(new Date(2026, 11, 1), "9")], now)).toEqual({
      todayTotal: 1.5,
      weekTotal: 3.5,
    });
  });
});

// @vitest-environment jsdom
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { BatchFinance } from "../bindings/BatchFinance";
import type { FlockDetailView } from "../bindings/FlockDetailView";
import type { FlockLogs } from "../bindings/FlockLogs";
import type { FlockView } from "../bindings/FlockView";
import { ToastProvider } from "../components/toast";
import { lifetimeBars } from "./FlockCharts";
import { expenseShares } from "./FlockQuickLog";
import { buildBatchLogEntries } from "../lib/batch-log";
import FlockDetailPage, { eggLine, recentActivity } from "./FlockDetail";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

beforeAll(() => {
  // recharts measures its box; jsdom has no ResizeObserver.
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

/** Text split across spans, like "Showing <n> of <m> entries". */
const fullText = (text: string) => (_: string, el: Element | null) => el?.tagName === "P" && el.textContent === text;

const owner = { initials: "AO", fullName: "Ama Owusu", role: "OWNER" };

const batch = {
  id: "b1",
  batchName: "Layers",
  houseId: "h1",
  houseName: "House 1",
  kind: "POULTRY_LAYER",
  typeLabel: "Layer",
  breedType: "isa_brown",
  breedLabel: "ISA Brown",
  status: "active",
  statusLabel: "Active",
  isActive: true,
  arrivalDate: "2026-12-01T00:00:00.000Z",
  growthTargetOverride: null,
  initialCount: 1000,
  currentCount: 965,
  isolationCount: 20,
  alive: 965,
  dead: 15,
  start: 1000,
  recordedBy: owner,
} as unknown as FlockView;

const emptyLogs: FlockLogs = {
  feedingLogs: [],
  mortalityRecords: [],
  eggProduction: [],
  weightRecords: [],
  vaccinations: [],
  medications: [],
  salesRecords: [],
};

const logs: FlockLogs = {
  feedingLogs: [{ id: "f1", amountConsumed: "2.5", logDate: "2026-12-10T00:00:00.000Z", itemName: "Layer mash", unit: "bags", user: owner }],
  mortalityRecords: [
    { id: "m1", type: "DEAD", count: 1, logDate: "2026-12-12T00:00:00.000Z", user: owner },
    { id: "m2", type: "SICK", count: 20, logDate: "2026-12-12T00:00:00.000Z", user: null },
  ],
  eggProduction: [{ id: "e1", eggsCollected: 64, logDate: "2026-12-11T00:00:00.000Z", user: owner }],
  weightRecords: [{ id: "w1", averageWeight: "1.235", logDate: "2026-12-09T00:00:00.000Z", user: owner }],
  vaccinations: [
    {
      id: "v1",
      name: "Gumboro",
      scheduledDate: "2026-12-13T00:00:00.000Z",
      status: "PENDING",
      notes: "In water",
      quantity: "1",
      usageType: "ONE_TIME",
      unit: null,
      batchId: "b1",
      batchName: "Layers",
    },
  ],
  medications: [],
  salesRecords: [
    { id: "s1", description: "Layers — Kofi", quantity: 3, unitPrice: 50, totalPrice: 150, logDate: "2026-12-08T00:00:00.000Z" },
  ],
};

const finance: BatchFinance = {
  initialInvestment: 230,
  directExpenseTotal: 0,
  allocatedExpenseTotal: 60,
  generalPoolTotal: 394,
  generalAllocatedTotal: 194,
  consumptionAllocatedTotal: 0,
  operatingExpenses: 254,
  totalExpenses: 484,
  totalRevenue: 150,
  netProfit: -334,
  headcountSharePct: 49.24,
  financeMonthly: [],
  financeSummary: [
    { label: "Initial Investment", key: "initial", amount: 230 },
    { label: "Operating", key: "operating", amount: 60 },
    { label: "Feed & Med (by usage)", key: "consumption", amount: 0 },
    { label: "General Share", key: "general", amount: 194 },
    { label: "Revenue", key: "revenue", amount: 150 },
  ],
  expenseBreakdown: [
    { id: "x1", date: "2026-12-07T00:00:00.000Z", category: "SALARY", description: "Wages", amount: 194, kind: "General", percentage: 49.24 },
  ],
  revenueBreakdown: [
    { id: "s1", date: "2026-12-08T00:00:00.000Z", description: "Layers — Kofi", amount: 150, quantity: 3, kind: "Direct", percentage: null },
  ],
};

function detail(over: Partial<FlockDetailView> = {}): FlockDetailView {
  return {
    batch,
    logs: emptyLogs,
    metrics: {
      ageInDays: 20,
      totalFeed: 15.5,
      totalEggs: 0,
      totalMortality: 15,
      mortalityRate: 1.5,
      latestWeight: 1.6,
      fcr: 0.01,
      isLayer: true,
    },
    eggDaily: [],
    mortalityDaily: [],
    feedInventory: [],
    vaccineInventory: [],
    medicineInventory: [],
    finance: null,
    canEditFinance: false,
    salesDaily: [],
    initialCosts: { actual: 0, carriage: 0, other: [] },
    allocationBatches: [],
    ...over,
  };
}

beforeEach(() => {
  invoke.mockReset();
});
afterEach(cleanup);

async function open(view: FlockDetailView | null, canEditHealth = true) {
  invoke.mockImplementation(async (cmd: string) => (cmd === "flock_detail" ? view : { id: "new" }));
  const onBack = vi.fn();
  const onChanged = vi.fn();
  render(
    <ToastProvider>
      <FlockDetailPage id="b1" currency="GHS" canEditHealth={canEditHealth} onHome={vi.fn()} onBack={onBack} onChanged={onChanged} />
    </ToastProvider>,
  );
  if (view) await screen.findByRole("heading", { level: 1 });
  else await screen.findByText("This unit could not be found.");
  return { user: userEvent.setup(), onBack, onChanged };
}

describe("FlockDetailPage", () => {
  it("shows the unit, its numbers and the empty panels", async () => {
    const { user, onBack } = await open(detail());
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Layers");
    expect(screen.getByText("ISA Brown · House 1")).toBeTruthy();
    expect(screen.getByText("20 days")).toBeTruthy();
    expect(screen.getByText("0.01")).toBeTruthy();
    expect(screen.getByText("15.5 bags fed")).toBeTruthy();
    expect(screen.getByText("1.5%")).toBeTruthy();
    expect(screen.getByText("15 deaths in total")).toBeTruthy();
    expect(screen.getByText("20 in isolation")).toBeTruthy();
    expect(screen.getByText("No egg production logged yet")).toBeTruthy();
    expect(screen.getByText("No deaths recorded")).toBeTruthy();
    expect(screen.getByText("No activity logged yet")).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "Vaccinations" })).getByText("Nothing scheduled")).toBeTruthy();

    await user.click(within(screen.getByRole("navigation", { name: "Breadcrumb" })).getByRole("button", { name: "Livestock" }));
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("hides eggs for a flock that does not lay and shows a dash with no weighing", async () => {
    await open(detail({ metrics: { ...detail().metrics, isLayer: false, fcr: 0 } }));
    const quick = screen.getByRole("region", { name: "Quick log" });
    expect(within(quick).queryByRole("button", { name: "Eggs" })).toBeNull();
    expect(screen.queryByText("No egg production logged yet")).toBeNull();
    expect(screen.getByText("—")).toBeTruthy();
  });

  it("records a weight from the quick log and reloads", async () => {
    const { user, onChanged } = await open(detail());
    await user.click(within(screen.getByRole("region", { name: "Quick log" })).getByRole("button", { name: "Weight" }));
    const dialog = screen.getByRole("dialog", { name: "Record weight" });
    await user.type(within(dialog).getByLabelText(/Average weight of one bird/), "1.85");
    await user.click(within(dialog).getByRole("button", { name: "Save weight" }));
    await waitFor(() => expect(onChanged).toHaveBeenCalledOnce());
    expect(invoke).toHaveBeenCalledWith("weight_log", {
      batchId: "b1",
      averageWeight: "1.85",
      logDate: new Date().toISOString().split("T")[0],
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("keeps the dialog open with the error when saving fails", async () => {
    const { user } = await open(detail());
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "flock_detail") return detail();
      throw { kind: "failed", message: "Failed to log weight" };
    });
    await user.click(within(screen.getByRole("region", { name: "Quick log" })).getByRole("button", { name: "Weight" }));
    const dialog = screen.getByRole("dialog", { name: "Record weight" });
    await user.type(within(dialog).getByLabelText(/Average weight of one bird/), "2");
    await user.click(within(dialog).getByRole("button", { name: "Save weight" }));
    expect(await within(dialog).findByText("Failed to log weight")).toBeTruthy();
  });

  it("says so when there is no feed, and logs deaths with the typed cause", async () => {
    const { user } = await open(detail());
    const quick = screen.getByRole("region", { name: "Quick log" });
    await user.click(within(quick).getByRole("button", { name: "Feed" }));
    expect(screen.getByText("There is no feed in stock. Add feed under Inventory first, then record feedings here.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Close" }));

    await user.click(within(quick).getByRole("button", { name: "Deaths / sick" }));
    const dialog = screen.getByRole("dialog", { name: "Record deaths or sick birds" });
    await user.type(within(dialog).getByLabelText(/Birds that died/), "3");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await user.click(within(screen.getByRole("dialog", { name: "Where did they die?" })).getByRole("button", { name: /Active flock/ }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("health_event_quick_log", {
        input: expect.objectContaining({ batchId: "b1", type: "DEAD", count: 3, category: "Unknown", subCategory: "Unknown cause yet" }),
      }),
    );
  });

  it("takes deaths in quarantine off the isolated birds, never more than there are", async () => {
    const { user } = await open(detail());
    await user.click(within(screen.getByRole("region", { name: "Quick log" })).getByRole("button", { name: "Deaths / sick" }));
    const dialog = screen.getByRole("dialog", { name: "Record deaths or sick birds" });
    const count = within(dialog).getByLabelText(/Birds that died/);
    await user.type(count, "21");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    const ask = screen.getByRole("dialog", { name: "Where did they die?" });
    expect(within(ask).getByRole<HTMLButtonElement>("button", { name: /^Quarantine\s*Only 20 birds here/ }).disabled).toBe(true);
    await user.click(within(ask).getByRole("button", { name: "Go back" }));
    await user.clear(count);
    await user.type(count, "4");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await user.click(screen.getByRole("button", { name: /^Quarantine\s*20 birds in quarantine now/ }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("quarantine_death_log", { input: expect.objectContaining({ batchId: "b1", count: 4 }) }),
    );
    expect(invoke).not.toHaveBeenCalledWith("health_event_quick_log", expect.anything());
  });

  it("lists recent activity and the full history", async () => {
    const { user } = await open(detail({ logs }));
    const activity = screen.getByRole("region", { name: "Recent activity" });
    const lines = within(activity)
      .getAllByRole("listitem")
      .map((li) => li.querySelector("p")?.textContent);
    expect(lines).toEqual([
      "Recorded 1 deaths",
      "Recorded 20 sick",
      "Collected 2 crates and 4 eggs",
      "Logged 2.5 bags of feed",
      "Average weight 1.235 kg",
    ]);

    await user.click(screen.getByRole("button", { name: /Logs history/ }));
    const dialog = screen.getByRole("dialog", { name: "Batch logs history" });
    expect(within(dialog).getByText(fullText("Showing 6 of 6 entries"))).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: /Health/ }));
    expect(within(dialog).getByText("Vaccination · Gumboro")).toBeTruthy();
    expect(within(dialog).getByText("PENDING · 1 doses · In water")).toBeTruthy();
    expect(within(dialog).getByText(fullText("Showing 1 of 6 entries"))).toBeTruthy();
  });

  it("changes a schedule's status from its own panel", async () => {
    const { user } = await open(detail({ logs }));
    await user.selectOptions(screen.getByLabelText("Status of Gumboro"), "COMPLETED");
    expect(invoke).toHaveBeenCalledWith("health_schedule_status", { kind: "VACCINATION", id: "v1", status: "COMPLETED" });
    // The form opens from the + button and has no flock picker.
    await user.click(screen.getByRole("button", { name: "Add health schedule" }));
    expect(screen.getByLabelText("Vaccine")).toBeTruthy();
    expect(screen.queryByLabelText("Flock")).toBeNull();
  });

  it("is read-only for those who cannot edit health", async () => {
    await open(detail({ logs }), false);
    expect(screen.queryByRole("button", { name: "Add health schedule" })).toBeNull();
    expect(screen.queryByLabelText("Status of Gumboro")).toBeNull();
    expect(within(screen.getByRole("region", { name: "Vaccinations" })).getByText("Pending")).toBeTruthy();
  });

  it("shows the money to those who may see finance", async () => {
    const { user } = await open(
      detail({ logs, finance, initialCosts: { actual: 200, carriage: 25, other: [{ label: "Permit", amount: 5 }] } }),
    );
    expect(screen.getByText("GH₵230.00 initial · 49.24% general")).toBeTruthy();
    expect(screen.getByText("In loss")).toBeTruthy();
    const revenue = screen.getByRole("region", { name: "Revenue breakdown" });
    expect(within(revenue).getByText(/3 units · Direct/)).toBeTruthy();
    const costs = screen.getByRole("region", { name: "Expense breakdown" });
    expect(within(costs).getByText(/^Salary · .* · General 49.24%$/)).toBeTruthy();
    const initial = screen.getByRole("region", { name: "Initial investment" });
    expect(within(initial).getByText("Permit")).toBeTruthy();
    expect(within(initial).getByText("GH₵230.00")).toBeTruthy();
    expect(screen.getByRole("region", { name: "Sales" })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: /Logs history/ }));
    const dialog = screen.getByRole("dialog", { name: "Batch logs history" });
    expect(within(dialog).getByText(fullText("Showing 8 of 8 entries"))).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: /^Sales/ }));
    expect(within(dialog).getByText("3 units @ GH₵50.00")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: /^Expenses/ }));
    expect(within(dialog).getByText("SALARY · General · 49.24%")).toBeTruthy();
  });

  it("hides the money from everyone else", async () => {
    const { user } = await open(detail({ logs: { ...logs, salesRecords: [] } }));
    expect(screen.getByText("You need finance access to see revenue and expenses")).toBeTruthy();
    expect(screen.queryByText("Net profit")).toBeNull();
    expect(screen.queryByRole("region", { name: "Revenue breakdown" })).toBeNull();
    expect(within(screen.getByRole("region", { name: "Quick log" })).queryByRole("button", { name: "Expense" })).toBeNull();
    await user.click(screen.getByRole("button", { name: /Logs history/ }));
    expect(within(screen.getByRole("dialog")).queryByRole("button", { name: /^Expenses/ })).toBeNull();
  });

  it("records a sale paid in full from the quick log", async () => {
    const { user, onChanged } = await open(detail());
    await user.click(within(screen.getByRole("region", { name: "Quick log" })).getByRole("button", { name: "Sale" }));
    const dialog = screen.getByRole("dialog", { name: "Record a sale" });
    await user.type(within(dialog).getByLabelText(/Birds sold/), "3");
    await user.type(within(dialog).getByLabelText(/Price for one bird/), "50");
    await user.type(within(dialog).getByLabelText(/Customer/), "Kofi");
    expect(within(dialog).getByText("GH₵150.00")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Record sale" }));
    await waitFor(() => expect(onChanged).toHaveBeenCalledOnce());
    expect(invoke).toHaveBeenCalledWith("order_create", {
      input: expect.objectContaining({
        totalCashReceived: "150",
        paymentMethod: "CASH",
        items: [expect.objectContaining({ description: "Layers — Kofi", quantity: "3", unitPrice: "50", livestockId: "b1" })],
      }),
    });
  });

  it("shares an expense across all flocks by number of birds", async () => {
    const flocks = [
      { id: "b1", name: "Layers", currentCount: 100 },
      { id: "b2", name: "Broilers", currentCount: 200 },
    ];
    const { user } = await open(detail({ finance, canEditFinance: true, allocationBatches: flocks }));
    await user.click(within(screen.getByRole("region", { name: "Quick log" })).getByRole("button", { name: "Expense" }));
    const dialog = screen.getByRole("dialog", { name: "Add an expense" });
    expect(within(dialog).getByText("The full amount is charged to this flock.")).toBeTruthy();
    await user.type(within(dialog).getByLabelText(/Amount/), "90");
    await user.click(within(dialog).getByRole("radio", { name: "All flocks" }));
    expect(within(dialog).getByText("GH₵30.00")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Save expense" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("expense_quick_log", {
        input: expect.objectContaining({
          amount: "90",
          category: "FEED",
          allocations: [
            { batchId: "b1", percentage: "33.33" },
            { batchId: "b2", percentage: "66.67" },
          ],
        }),
      }),
    );
  });

  it("shows a missing unit", async () => {
    await open(null);
    expect(screen.getByText("Unit details")).toBeTruthy();
  });
});

describe("log helpers", () => {
  it("words egg collections in crates", () => {
    expect(eggLine(64, 30)).toBe("Collected 2 crates and 4 eggs");
    expect(eggLine(30, 30)).toBe("Collected 1 crate");
    expect(eggLine(10, 0)).toBe("Collected 0 crates and 10 eggs");
  });

  it("keeps fifteen activities, newest first", () => {
    const many: FlockLogs = {
      ...emptyLogs,
      weightRecords: Array.from({ length: 20 }, (_, i) => ({
        id: `w${i}`,
        averageWeight: "1",
        logDate: new Date(Date.UTC(2026, 0, i + 1)).toISOString(),
        user: null,
      })),
    };
    const items = recentActivity(many);
    expect(items).toHaveLength(15);
    expect(items[0].key).toBe("w-w19");
  });

  it("orders history newest first, then by id", () => {
    const entries = buildBatchLogEntries(logs, null, "GHS");
    expect(entries.map((e) => e.id)).toEqual(["vaccine-v1", "mortality-m2", "mortality-m1", "eggs-e1", "feed-f1", "weight-w1"]);
    expect(entries.find((e) => e.id === "weight-w1")?.detail).toBe("Average weight 1.24 kg");
    expect(entries.find((e) => e.id === "feed-f1")?.detail).toBe("2.5 bags consumed");
  });

  it("always shares exactly 100%", () => {
    const flocks = ["a", "b", "c"].map((id) => ({ id, name: id, currentCount: 10 }));
    expect(expenseShares("general", "a", flocks).map((s) => s.percentage)).toEqual(["33.33", "33.33", "33.34"]);
    expect(expenseShares("direct", "a", flocks)).toEqual([{ batchId: "a", percentage: "100" }]);
    expect(expenseShares("general", "a", [])).toEqual([{ batchId: "a", percentage: "100" }]);
  });

  it("uses a log scale only when the costs are far apart", () => {
    expect(lifetimeBars(finance.financeSummary).logScale).toBe(false);
    const wide = finance.financeSummary.map((p) => (p.key === "initial" ? { ...p, amount: 6000 } : p));
    expect(lifetimeBars(wide).logScale).toBe(true);
    expect(lifetimeBars(wide).bars.find((b) => b.key === "consumption")?.chartAmount).toBeNull();
  });
});

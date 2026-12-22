// @vitest-environment jsdom
// The dashboard, analytics, comparison and reports pages.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { BatchReportView } from "../bindings/BatchReportView";
import type { DashboardView } from "../bindings/DashboardView";
import type { FarmReportView } from "../bindings/FarmReportView";
import type { FlockDetailView } from "../bindings/FlockDetailView";
import type { FlockView } from "../bindings/FlockView";
import type { OrderView } from "../bindings/OrderView";
import type { Session } from "../bindings/Session";
import { ToastProvider } from "../components/toast";
import { batchReportPdf, buildBatchReportHtml, buildReportFromSources, pdfText, resolveDateRange, ALL_REPORT_SECTIONS } from "../lib/batch-report";
import { buildCsv } from "../lib/csv";
import { buildFarmReportPdf } from "../lib/farm-report-pdf";
import { buildTablePdf } from "../lib/table-pdf";
import { EggAnalyticsPage, FeedAnalyticsPage, PerformancePanel, SalesAnalyticsPage } from "./Analytics";
import ComparePage from "./Compare";
import DashboardPage, { priorityDetail } from "./Dashboard";
import { ReportMaker } from "./ReportMaker";
import ReportsPage from "./Reports";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

beforeAll(() => {
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
});
beforeEach(() => {
  invoke.mockReset();
});
afterEach(cleanup);

// Loading jsPDF is slow while every test file starts at once; do it before the clock runs.
beforeAll(async () => {
  await import("jspdf");
}, 60_000);

const isPdf = (bytes: Uint8Array | number[]) => String.fromCharCode(...Array.from(bytes).slice(0, 5)) === "%PDF-";
const answer = (replies: Record<string, unknown>) =>
  invoke.mockImplementation(async (cmd: string) => {
    if (cmd in replies) return replies[cmd];
    throw { message: `no reply for ${cmd}`, field: null };
  });
const sent = (cmd: string) => invoke.mock.calls.filter(([name]) => name === cmd).map(([, args]) => args);

// ---------------------------------------------------------------- dashboard

const session = {
  role: "OWNER",
  canViewFlocks: true,
  canViewEggs: true,
  canViewMortality: true,
  canViewInventory: true,
  canEditFeeding: true,
  canEditSales: true,
} as Session;

const dashboard: DashboardView = {
  totalBirds: 1290,
  mortalityRate: 2,
  overallDead: 6,
  todayDead: 2,
  eggStock: 125,
  todayEggs: 65,
  feedWeek: 54,
  eggWeek: ["16", "17", "18", "19", "20", "21", "22"].map((d, i) => ({ date: `2026-12-${d}`, count: i === 6 ? 65 : 30 })),
  alerts: [{ type: "VACCINE", title: "Upcoming Vaccination", message: "Gumboro for Layers A", severity: "warning" }],
  lowFeedItems: [{ name: "Grower", stockLevel: 6 }],
  activeUnits: [
    {
      id: "b1",
      batchName: "Layers A",
      typeLabel: "Poultry Layer",
      breedLabel: "ISA Brown",
      houseName: "House 1",
      quantity: 196,
      unit: "kg",
      started: "2026-06-01T00:00:00.000Z",
      ageLabel: "Day 204",
      progress: 29.1,
    },
  ],
  summary: { revenue: 500, expenses: 620.5, eggs: 185 },
  executive: {
    totalProfit: 379.75,
    profitTrend: 100,
    globalFcr: 0.89,
    totalDebt: 1400,
    supplierDebt: 1334.5,
    customerDebt: 65.5,
    activeLivestock: 1290,
    priorities: [{ title: "Supplier Payment Due", detail: "Debt to Agro 10.00 Ltd — 1234.50 outstanding", type: "finance" }],
    revenue: [{ date: "2026-12-22", revenue: 0, target: 0 }],
  },
  recentOrders: [{ orderDate: "2026-12-21T10:00:00.000Z", totalAmount: 150, customerName: "Ama", status: "COMPLETED" }],
  isPremium: false,
};

async function openDashboard(over: Partial<DashboardView> = {}, who: Partial<Session> = {}) {
  answer({ dashboard_data: { ...dashboard, ...over } });
  const calls = { onRegister: vi.fn(), onOpenFlock: vi.fn(), onOpenInventory: vi.fn(), onQuick: vi.fn() };
  render(<DashboardPage session={{ ...session, ...who }} currency="GHS" eggsPerCrate={30} version={1} {...calls} />);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  return { user: userEvent.setup(), ...calls };
}

describe("DashboardPage", () => {
  it("shows the owner the overview and the farm summary", async () => {
    const { user, onOpenFlock, onRegister } = await openDashboard();
    expect(screen.getByText("1,290")).toBeTruthy();
    expect(screen.getByText("+ 5 loose · 65 eggs")).toBeTruthy();
    expect(screen.getByText("2.00%")).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "Alerts and reminders" })).getByText("Low stock: Grower")).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "Net loss this month" })).getByText("-GH₵120.50")).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "Egg stock" })).getByText("4 crates")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Open unit" }));
    expect(onOpenFlock).toHaveBeenCalledWith("b1");
    await user.click(screen.getByRole("button", { name: "Register unit" }));
    expect(onRegister).toHaveBeenCalledOnce();

    await user.click(screen.getByRole("tab", { name: "Farm summary" }));
    expect(screen.getByText("GH₵379.75")).toBeTruthy();
    expect(screen.getByText("+100.0% revenue vs the previous period")).toBeTruthy();
    expect(screen.getByText("Debt to Agro 10.00 Ltd — GH₵1,234.50 outstanding")).toBeTruthy();
    expect(screen.getByText("No sales or orders in the last 7 days")).toBeTruthy();
  });

  it("starts premium owners on the summary, and managers have only the overview", async () => {
    await openDashboard({ isPremium: true });
    expect(screen.getByRole("heading", { name: "Farm summary" })).toBeTruthy();
    cleanup();
    await openDashboard({ executive: null, summary: null }, { role: "MANAGER" });
    expect(screen.getByRole("heading", { name: "Farm overview" })).toBeTruthy();
    expect(screen.queryByRole("tab")).toBeNull();
  });

  it("asks a farm with no units to add one", async () => {
    await openDashboard({ activeUnits: [] });
    expect(screen.getByText("No units yet")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Register unit" })).toHaveLength(1);
  });

  it("gives workers only the shortcuts they may use", async () => {
    const { user, onQuick } = await openDashboard({ executive: null, summary: null }, { role: "WORKER" });
    expect(screen.queryByRole("button", { name: "Log eggs" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Log feed" }));
    expect(onQuick).toHaveBeenCalledWith("feed");
    expect(screen.getByText("Gumboro for Layers A")).toBeTruthy();
  });

  it("shows the finance roles the month and the latest orders", async () => {
    await openDashboard({ executive: null }, { role: "ACCOUNTANT" });
    expect(screen.getByText("Order · Ama")).toBeTruthy();
    expect(screen.getByText("GH₵150.00")).toBeTruthy();
  });

  it("only puts a currency on the amount owed", () => {
    expect(priorityDetail({ type: "stock", detail: "Mash 12.50 left" }, "GHS")).toBe("Mash 12.50 left");
  });
});

// ---------------------------------------------------------------- analytics

const report = (over: Partial<BatchReportView>): BatchReportView => ({
  id: "b1",
  name: "Layers A",
  status: "active",
  type: "POULTRY_LAYER",
  houseName: "House 1",
  initialCount: 200,
  currentCount: 196,
  totalFeed: 70,
  totalEggs: 185,
  totalDead: 4,
  fcr: 0.38,
  mortalityRate: 2,
  initialInvestment: 100,
  directExpenses: 20,
  allocatedExpenses: 0,
  consumptionShare: 50,
  generalShare: 10,
  totalExpenses: 180,
  totalRevenue: 500,
  netProfitability: 320,
  fcrTrend: [],
  ...over,
});
const broilers = report({ id: "b2", name: "Broilers Dec", type: "POULTRY_BROILER", mortalityRate: 6, totalDead: 12, totalEggs: 0, netProfitability: -40, fcr: 1.5 });

describe("flock performance", () => {
  it("switches between flocks and warns above 5% deaths", async () => {
    const user = userEvent.setup();
    render(<PerformancePanel reports={{ batches: [report({}), broilers], selectedBatchId: "b1", canViewFinance: true }} currency="GHS" />);
    expect(screen.getByText("GH₵320.00")).toBeTruthy();
    expect(screen.getByText("Threshold stable")).toBeTruthy();
    await user.click(screen.getByRole("combobox", { name: "Flock" }));
    await user.click(screen.getByRole("option", { name: /Broilers Dec/ }));
    expect(screen.getByText("Threshold exceeded")).toBeTruthy();
    expect(screen.getByText("12 deaths")).toBeTruthy();
  });

  it("keeps the money from people without finance access", () => {
    render(<PerformancePanel reports={{ batches: [report({ netProfitability: 0 })], selectedBatchId: "b1", canViewFinance: false }} currency="GHS" />);
    expect(screen.queryByText(/GH₵/)).toBeNull();
    expect(screen.getByText(/Finance permission is required/)).toBeTruthy();
  });
});

describe("ComparePage", () => {
  it("names the leader and leaves out flocks that are switched off", async () => {
    answer({ batch_reports: { batches: [broilers, report({})], selectedBatchId: "b1", canViewFinance: true } });
    const user = userEvent.setup();
    render(<ComparePage currency="GHS" onHome={vi.fn()} />);
    expect(await screen.findByRole("heading", { name: "Layers A", level: 2 })).toBeTruthy();
    expect(screen.getByText("Highest net profit of the 2 batches shown")).toBeTruthy();
    expect(screen.getByText("2 of 2")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /^Layers A/ }));
    expect(screen.getByText("1 of 2")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Broilers Dec", level: 2 })).toBeTruthy();
    await user.click(screen.getByRole("tab", { name: "Mortality" }));
    expect(screen.getByRole("switch", { name: /Show benchmark/ })).toBeTruthy();
  });

  it("hides money metrics without finance access", async () => {
    answer({ batch_reports: { batches: [report({})], selectedBatchId: "b1", canViewFinance: false } });
    render(<ComparePage currency="GHS" onHome={vi.fn()} />);
    expect(await screen.findByRole("tab", { name: "Eggs" })).toBeTruthy();
    expect(screen.queryByRole("tab", { name: "Profit" })).toBeNull();
    expect(screen.queryByText("Revenue and costs")).toBeNull();
  });
});

describe("egg, feed and sales analytics", () => {
  const nav = { onHome: vi.fn(), onBack: vi.fn() };

  it("totals the eggs", async () => {
    answer({
      egg_stats: {
        totalEggs: 95,
        collections: 2,
        recent: [{ id: "e1", logDate: "2026-12-20T00:00:00.000Z", breedLabel: "ISA Brown", batchName: "Layers A", cracked: 5, quantity: 65 }],
      },
    });
    render(<EggAnalyticsPage eggsPerCrate={30} {...nav} />);
    expect(await screen.findByText("3 crates / 5 eggs")).toBeTruthy();
    expect(screen.getByText("1 crate / 17 eggs")).toBeTruthy();
    expect(screen.getAllByRole("cell").map((c) => c.textContent)).toEqual(["Dec 20, 2026", "ISA BrownLayers A", "5", "2 crates / 5 eggs"]);
  });

  it("counts feed that is running low", async () => {
    answer({
      feed_stats: {
        items: [
          { id: "i1", itemName: "Mash", stockLevel: "530", unit: "bags", isLow: false, percent: 100 },
          { id: "i2", itemName: "Grower", stockLevel: "6", unit: "bags", isLow: true, percent: 1.2 },
        ],
        recent: [{ id: "f1", breedLabel: "Ross 308", itemName: "Grower", amountConsumed: "14" }],
      },
    });
    render(<FeedAnalyticsPage {...nav} />);
    expect(await screen.findByText("6 bags left")).toBeTruthy();
    expect(screen.getByText("Low stock alerts").nextSibling?.textContent).toBe("1");
    expect(screen.getByText("14 bags")).toBeTruthy();
  });

  it("opens an order from the sales list", async () => {
    const order = {
      id: "o1",
      totalAmount: "150",
      status: "COMPLETED",
      orderDate: "2026-12-21T10:00:00.000Z",
      customer: { name: "Ama", phone: null, address: null, balanceOwed: "0" },
      items: [{ id: "l1", description: "Eggs (Unsorted)", quantity: 90, unitPrice: "1.5", totalPrice: "135", inventoryId: "i", livestockId: null }],
    } as unknown as OrderView;
    answer({ sales_history: [order, { ...order, id: "o2", customer: null, totalAmount: "50" }] });
    const user = userEvent.setup();
    render(<SalesAnalyticsPage currency="GHS" {...nav} />);
    expect(await screen.findByText("GH₵200.00")).toBeTruthy();
    expect(screen.getByText("GH₵100.00")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "View order 1" }));
    expect(screen.getByRole("heading", { name: "Sale details" })).toBeTruthy();
    expect(screen.getByText("Eggs (Unsorted)")).toBeTruthy();
    expect(screen.getByText("Completed")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Back to sales analytics" }));
    expect(await screen.findByText("Walk-in Customer")).toBeTruthy();
  });

  it("draws long order lists in parts but totals all of them", async () => {
    const orders = Array.from({ length: 120 }, (_, i) => ({ id: `o${i}`, totalAmount: "10", orderDate: "2026-12-21T10:00:00.000Z", customer: null, items: [] }));
    answer({ sales_history: orders });
    const user = userEvent.setup();
    render(<SalesAnalyticsPage currency="GHS" {...nav} />);
    expect(await screen.findByText("GH₵1,200.00")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: /^View order/ })).toHaveLength(50);
    await user.click(screen.getByRole("button", { name: "Show 50 more" }));
    await user.click(screen.getByRole("button", { name: "Show 20 more" }));
    expect(screen.getAllByRole("button", { name: /^View order/ })).toHaveLength(120);
    expect(screen.queryByRole("button", { name: /^Show/ })).toBeNull();
  });

  it("says so when the figures cannot be read", async () => {
    answer({});
    render(<EggAnalyticsPage eggsPerCrate={30} {...nav} />);
    expect(await screen.findByText("no reply for egg_stats")).toBeTruthy();
  });
});

// ---------------------------------------------------------------- reports

const flock = (id: string, batchName: string) =>
  ({ id, batchName, breedType: "isa_brown", houseName: "House 1", status: "active", arrivalDate: "2026-12-01T00:00:00.000Z", currentCount: 98, initialCount: 100 }) as FlockView;

const source = (id: string, name: string, withFinance = true) =>
  ({
    batch: flock(id, name),
    metrics: { ageInDays: 21, totalFeed: 5 },
    initialCosts: { actual: 200, carriage: 25, other: [{ label: "Permit", amount: 5 }] },
    finance: withFinance
      ? { expenseBreakdown: [{ id: "x", date: "2026-12-10T00:00:00.000Z", category: "FEED", description: "Mash → Mash", amount: 70, kind: "Consumption", percentage: 50 }] }
      : null,
    logs: {
      feedingLogs: [],
      mortalityRecords: [
        { id: "m1", type: "DEAD", count: 2, logDate: "2026-12-12T00:00:00.000Z", user: null },
        { id: "m2", type: "SICK", count: 9, logDate: "2026-12-12T00:00:00.000Z", user: null },
      ],
      eggProduction: [{ id: "e1", eggsCollected: 64, logDate: "2026-12-11T00:00:00.000Z", user: null }],
      weightRecords: [],
      vaccinations: [],
      medications: [],
      salesRecords: [{ id: "s1", description: "<b>Eggs</b>", quantity: 60, unitPrice: 2.5, totalPrice: 150, logDate: "2026-12-13T00:00:00.000Z" }],
    },
  }) as unknown as FlockDetailView;

describe("batch report", () => {
  const range = { start: new Date("2026-12-01T00:00:00.000Z"), end: new Date("2026-12-31T23:59:59.999Z"), label: "Lifetime" };

  it("adds up one flock, buying costs included over its lifetime", () => {
    const doc = buildReportFromSources([source("b1", "Layers A")], range, ALL_REPORT_SECTIONS, "GHS");
    expect(doc.finance).toEqual({ totalRevenue: 150, totalExpenses: 300, netProfit: -150, initialInvestment: 230 });
    expect(doc.metrics).toMatchObject({ totalEggs: 64, totalMortality: 2, mortalityRate: 2 });
    const later = buildReportFromSources([source("b1", "Layers A")], { ...range, start: new Date("2026-12-12T12:00:00Z"), label: "Last 7 days" }, ALL_REPORT_SECTIONS, "GHS");
    expect(later.finance).toEqual({ totalRevenue: 150, totalExpenses: 0, netProfit: 150, initialInvestment: 0 });
  });

  it("joins several flocks and names each entry's flock", () => {
    const doc = buildReportFromSources([source("b1", "Layers A"), source("b2", "Layers B")], range, ALL_REPORT_SECTIONS, "GHS");
    expect(doc.batchName).toBe("All batches (2)");
    expect(doc.metrics).toMatchObject({ initialCount: 200, totalMortality: 4, mortalityRate: 2 });
    expect(doc.entries[0].title).toMatch(/^\[Layers [AB]\]/);
  });

  it("escapes what people typed and leaves money out without finance access", () => {
    const html = buildBatchReportHtml(buildReportFromSources([source("b1", "Layers A")], range, ALL_REPORT_SECTIONS, "GHS"));
    expect(html).toContain("&lt;b&gt;Eggs&lt;/b&gt;");
    expect(html).not.toContain("<b>Eggs");
    const doc = buildReportFromSources([source("b1", "Layers A", false)], range, ALL_REPORT_SECTIONS, "GHS");
    expect(doc.finance).toBeUndefined();
    expect(doc.entries.every((e) => e.type !== "SALES" && e.type !== "EXPENSE")).toBe(true);
  });

  it("draws PDFs with text the built-in font has", async () => {
    expect(pdfText("60 units @ GH₵2.50 → sold", "GHS")).toBe("60 units @ GHS 2.50 -> sold");
    expect(isPdf(await batchReportPdf(buildReportFromSources([source("b1", "Layers A")], range, ALL_REPORT_SECTIONS, "GHS")))).toBe(true);
    expect(isPdf(await buildTablePdf({ title: "Eggs", columns: [{ label: "Date" }], rows: [["Dec 1"]] }))).toBe(true);
  });

  it("works out custom dates to the end of the last day", () => {
    const custom = resolveDateRange("custom", "2026-12-01", "2026-12-05", "2026-12-06");
    expect(custom.end.getTime() - custom.start.getTime()).toBe(2 * 86_400_000 - 1);
  });
});

describe("ReportMaker", () => {
  it("walks through the steps and saves the file", async () => {
    answer({ flock_detail: source("b1", "Layers A"), download_save: "C:\\Downloads\\report.pdf", whatsapp_open: null });
    const user = userEvent.setup();
    render(
      <ToastProvider>
        <ReportMaker flocks={[flock("b1", "Layers A"), flock("b2", "Layers B")]} currency="GHS" />
      </ToastProvider>,
    );
    await user.click(screen.getByRole("button", { name: "Make a report" }));
    await user.click(screen.getByRole("radio", { name: /One flock/ }));
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(sent("flock_detail")).toEqual([{ id: "b1" }]);
    await user.click(await screen.findByRole("button", { name: /Next: what to include/ }));
    await user.click(screen.getByRole("checkbox", { name: /Everything/ }));
    await user.click(screen.getByRole("checkbox", { name: /^Operational logs/ }));
    await user.click(screen.getByRole("button", { name: /Next: file type/ }));
    await user.click(screen.getByRole("button", { name: "Preview" }));
    const preview = screen.getByRole("document", { name: "Report preview" });
    expect(within(preview).getByText("Finance summary")).toBeTruthy();
    expect(within(preview).queryByText("Egg production")).toBeNull();
    await user.click(screen.getByRole("button", { name: "WhatsApp" }));
    expect((sent("whatsapp_open")[0] as { url: string }).url).toMatch(/^https:\/\/web\.whatsapp\.com\/send\?text=/);
    await user.click(screen.getByRole("button", { name: "Download PDF" }));
    await waitFor(() => expect(sent("download_save")).toHaveLength(1), { timeout: 5000 });
    const file = sent("download_save")[0] as { fileName: string; data: number[] };
    expect(file.fileName).toBe("Layers_A_report.pdf");
    expect(isPdf(file.data)).toBe(true);
  });
});

const farmReport: FarmReportView = {
  startDate: "2026-12-20T00:00:00.000Z",
  endDate: "2026-12-22T23:59:59.999Z",
  kpis: {
    totalRevenue: 500,
    totalExpense: 620.25,
    netIncome: -120.25,
    totalFeedConsumed: 54,
    totalEggsCollected: 95,
    totalMortality: 5,
    mortalityRate: 2.5,
    averageFcr: 1.65,
  },
  financials: [
    { id: "t1", type: "REVENUE", category: "EGG_SALE", amount: 500, paymentStatus: "PAID", paymentMethod: "CASH", transactionDate: "2026-12-20T10:00:00.000Z", referenceNum: null },
  ],
  revenueByCategory: [{ category: "EGG_SALE", amount: 500 }],
  expenseByCategory: [{ category: "FEED", amount: 620.25 }],
  dailyTrends: [
    { date: "2026-12-20", revenue: 500, expense: 0 },
    { date: "2026-12-21", revenue: 0, expense: 620.25 },
  ],
  batches: [{ id: "b1", batchName: "Layers A", initialCount: 100, currentCount: 98, status: "active", mortalityCount: 2, feedConsumed: 54 }],
  auditTimeline: [{ id: "a1", actionType: "LEDGER_CREATE", description: "Added income", createdAt: "2026-12-20T10:00:00.000Z", userName: "Local user" }],
};

describe("ReportsPage", () => {
  it("shows the period's figures and saves them as a PDF", async () => {
    answer({ farm_report: farmReport, download_save: "C:\\Downloads\\r.pdf" });
    const user = userEvent.setup();
    const onOpenFlock = vi.fn();
    render(
      <ToastProvider>
        <ReportsPage flocks={[flock("b1", "Layers A")]} eggsPerCrate={30} currency="GHS" onOpenFlock={onOpenFlock} />
      </ToastProvider>,
    );
    expect(await screen.findByText("-GH₵120.25")).toBeTruthy();
    expect(screen.getByText("3 crates / 5 eggs")).toBeTruthy();
    expect(screen.getByText("LEDGER CREATE")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Layers A" }));
    expect(onOpenFlock).toHaveBeenCalledWith("b1");

    await user.click(screen.getByRole("button", { name: "7 days" }));
    await waitFor(() => expect(sent("farm_report")).toHaveLength(2));
    const { startDate, endDate } = sent("farm_report")[1] as { startDate: string; endDate: string };
    expect(new Date(endDate).getTime() - new Date(startDate).getTime()).toBe(7 * 86_400_000);
    await user.click(await screen.findByRole("button", { name: "Download PDF" }));
    await waitFor(() => expect(sent("download_save")).toHaveLength(1), { timeout: 5000 });
    expect((sent("download_save")[0] as { fileName: string }).fileName).toBe(`Poultry_Performance_Report_${startDate}_to_${endDate}.pdf`);
  });

  it("runs the PDF onto more pages when there are many flocks", async () => {
    const batches = Array.from({ length: 60 }, (_, i) => ({ ...farmReport.batches[0], id: `b${i}`, batchName: `A very long flock name that would run over ${i}` }));
    expect(isPdf(await buildFarmReportPdf({ ...farmReport, batches }, "2026-12-20", "2026-12-22", "GHS"))).toBe(true);
  });
});

describe("buildCsv", () => {
  it("starts with a BOM and quotes commas, quotes and line breaks", () => {
    const text = new TextDecoder("utf-8", { ignoreBOM: true }).decode(buildCsv(["Name", "Note"], [["Ama, Kofi", 'said "hi"'], [1, null]]));
    expect(text).toBe('\uFEFFName,Note\r\n"Ama, Kofi","said ""hi"""\r\n1,');
  });
});

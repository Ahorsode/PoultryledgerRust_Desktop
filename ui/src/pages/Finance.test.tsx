// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import type { FinanceData } from "../bindings/FinanceData";
import type { LedgerEntryView } from "../bindings/LedgerEntryView";
import { ToastProvider } from "../components/toast";
import { formatCurrency } from "../lib/format";
import FinancePage, { statusLabel } from "./Finance";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => {
  cleanup();
  mockInvoke.mockReset();
});

const g = (v: number) => formatCurrency(v, "GHS");

function line(over: Partial<LedgerEntryView>): LedgerEntryView {
  return {
    id: "t1",
    type: "REVENUE",
    category: "Broiler Sales",
    amount: "1200",
    paymentStatus: "PAID",
    paymentMethod: "Cash",
    referenceNum: null,
    transactionDate: "2026-12-20T10:00:00.000Z",
    description: null,
    source: "LEDGER",
    ...over,
  };
}

const empty: FinanceData = { ledger: [], missingCostBatches: [], missingHealthCosts: [], allocationBatches: [] };

function show(data: Partial<FinanceData>, canEdit = true) {
  const onChanged = vi.fn();
  render(
    <ToastProvider>
      <FinancePage data={{ ...empty, ...data }} currency="GHS" canEdit={canEdit} onChanged={onChanged} />
    </ToastProvider>,
  );
  return { onChanged };
}

describe("the ledger", () => {
  const ledger = [
    line({ id: "t1", amount: "1200", paymentStatus: "UNPAID", referenceNum: "INV-7" }),
    line({ id: "t2", type: "EXPENSE", category: "Utilities", amount: "200", paymentStatus: "PARTIALLY_PAID" }),
    line({ id: "e1", type: "EXPENSE", category: "Feed Purchases", amount: "300", paymentMethod: "Operational", source: "EXPENSE" }),
  ];

  it("adds up money in and out and lists what is still owed", () => {
    show({ ledger });
    expect(screen.getByText("Net profit").nextElementSibling?.textContent).toBe(g(700));
    expect(screen.getByText("2 open")).toBeTruthy();
    expect(screen.getByText("3 entries")).toBeTruthy();
    expect(screen.getByText("Receivable")).toBeTruthy();
    expect(screen.getByText("Payable")).toBeTruthy();
    expect(screen.getAllByText("Auto-logged")).toHaveLength(1);
    expect(screen.getByText(`-${g(300)}`)).toBeTruthy();
    expect(statusLabel("PARTIALLY_PAID")).toBe("Partially paid");
  });

  it("filters by search, type and status", async () => {
    show({ ledger });
    await userEvent.type(screen.getByLabelText("Search entries"), "inv-7");
    expect(screen.getByText("1 entry")).toBeTruthy();
    await userEvent.clear(screen.getByLabelText("Search entries"));
    await userEvent.click(screen.getByRole("radio", { name: "Money out" }));
    expect(screen.getByText("2 entries")).toBeTruthy();
    await userEvent.selectOptions(screen.getByLabelText("Paid status"), "PAID");
    expect(screen.getByText("1 entry")).toBeTruthy();
  });

  it("hides changes from people who cannot edit finance", () => {
    show({ ledger }, false);
    expect(screen.queryByRole("button", { name: /New entry/ })).toBeNull();
    expect(screen.queryByText("Auto-logged")).toBeNull();
  });

  it("settles an entry with its payment reference", async () => {
    mockInvoke.mockResolvedValue(undefined);
    const { onChanged } = show({ ledger });
    await userEvent.click(screen.getAllByRole("button", { name: /Settle/ })[0]);
    const dialog = screen.getByRole("dialog", { name: "Mark as paid" });
    await userEvent.type(within(dialog).getByLabelText(/Payment reference/), "MM55");
    await userEvent.click(within(dialog).getByRole("button", { name: "Mark as paid" }));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expect(mockInvoke).toHaveBeenCalledWith("ledger_settle", { id: "t1", referenceNum: "MM55", currency: "GHS" });
  });

  it("needs a reason of five letters to delete", async () => {
    mockInvoke.mockResolvedValue(undefined);
    show({ ledger });
    await userEvent.click(screen.getAllByRole("button", { name: "Delete transaction (soft)" })[0]);
    const dialog = screen.getByRole("dialog", { name: "Delete this entry?" });
    const del = within(dialog).getByRole("button", { name: "Delete" });
    await userEvent.type(within(dialog).getByLabelText(/Reason for deleting/), "oops");
    expect((del as HTMLButtonElement).disabled).toBe(true);
    await userEvent.type(within(dialog).getByLabelText(/Reason for deleting/), " twice");
    await userEvent.click(del);
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("ledger_delete", { id: "t1", reason: "oops twice" }));
  });
});

describe("adding an entry", () => {
  it("checks the amount, then sends money in with its category", async () => {
    mockInvoke.mockResolvedValue({ id: "new" });
    const { onChanged } = show({});
    await userEvent.click(screen.getByRole("button", { name: /New entry/ }));
    const dialog = screen.getByRole("dialog", { name: "Add money in or out" });
    expect((within(dialog).getByLabelText(/What it was for/) as HTMLSelectElement).value).toBe("Feed Purchases");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Money in" }));
    expect((within(dialog).getByLabelText(/Where it came from/) as HTMLSelectElement).value).toBe("Egg Wholesale Revenue");
    await userEvent.type(within(dialog).getByLabelText(/^Amount/), "250.5");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Not paid" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    const [, args] = mockInvoke.mock.calls[0] as [string, { input: Record<string, unknown> }];
    expect(args.input).toMatchObject({
      type: "REVENUE",
      category: "Egg Wholesale Revenue",
      amount: "250.5",
      paymentStatus: "UNPAID",
      paymentMethod: "Cash",
      currency: "GHS",
      allocations: undefined,
    });
  });

  it("splits money out evenly across the active flocks", async () => {
    mockInvoke.mockResolvedValue({ id: "new" });
    show({
      allocationBatches: [
        { id: "b1", name: "Layers", currentCount: 1000, houseName: "House 1" },
        { id: "b2", name: "Broilers", currentCount: 500, houseName: "House 2" },
      ],
    });
    await userEvent.click(screen.getByRole("button", { name: /New entry/ }));
    const dialog = screen.getByRole("dialog", { name: "Add money in or out" });
    await userEvent.type(within(dialog).getByLabelText(/^Amount/), "90");
    await userEvent.click(within(dialog).getByRole("button", { name: "Reference, notes and split across flocks" }));
    await userEvent.click(within(dialog).getByRole("button", { name: /Split across flocks/ }));
    const split = screen.getByRole("dialog", { name: "Split across flocks" });
    await userEvent.click(within(split).getByRole("radio", { name: /By number of birds/ }));
    expect(within(split).getByText("Worked out for 2 flocks")).toBeTruthy();
    expect(within(split).getByText(g(60))).toBeTruthy();
    await userEvent.click(within(split).getByRole("button", { name: "Use this split" }));
    expect(within(dialog).getByText("By number of birds · 2 flocks")).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalled());
    const [, args] = mockInvoke.mock.calls[0] as [string, { input: Record<string, unknown> }];
    expect(args.input).toMatchObject({
      type: "EXPENSE",
      allocationMode: "AMOUNT",
      allocations: [
        { batchId: "b1", amount: "60" },
        { batchId: "b2", amount: "30" },
      ],
    });
  });
});

describe("costs nobody entered", () => {
  it("asks what each flock cost before anything else", async () => {
    mockInvoke.mockResolvedValue(undefined);
    const { onChanged } = show({
      missingCostBatches: [{ id: "b1", batchName: "Layers", initialCount: 100, type: "POULTRY_LAYER" }],
      missingHealthCosts: [{ id: "v", itemName: "Gumboro", unit: "doses", stockLevel: "10", kind: "VACCINE" }],
    });
    const dialog = screen.getByRole("dialog", { name: "What did this flock cost?" });
    expect(screen.queryByRole("dialog", { name: "What did this cost?" })).toBeNull();
    await userEvent.type(within(dialog).getByLabelText(/Price for one/), "12.5");
    await userEvent.type(within(dialog).getByLabelText(/What for/), "Loading");
    await userEvent.type(within(dialog).getByLabelText(/^Amount/), "20");
    await userEvent.click(within(dialog).getByRole("button", { name: /Add this cost/ }));
    expect(within(dialog).getByText("Total paid").nextElementSibling?.textContent).toBe(g(1270));
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expect(mockInvoke).toHaveBeenCalledWith("batch_financials", {
      input: { batchId: "b1", actualCost: "1250", carriageInward: "0", otherExpenses: [{ label: "Loading", amount: "20" }] },
    });
  });

  it("prices health stock and can be skipped", async () => {
    mockInvoke.mockRejectedValueOnce('Could not log expense for "Gumboro" — no stock or scheduled doses to price.');
    show({ missingHealthCosts: [{ id: "v", itemName: "Gumboro", unit: "doses", stockLevel: "0", kind: "VACCINE" }] });
    const dialog = screen.getByRole("dialog", { name: "What did this cost?" });
    expect(within(dialog).getByText("Vaccine · 0 doses in stock")).toBeTruthy();
    expect(within(dialog).getByText("None left in stock, but the cost is still recorded.")).toBeTruthy();
    await userEvent.type(within(dialog).getByLabelText(/Price for one dose/), "3");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(await within(dialog).findByText(/no stock or scheduled doses/)).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Skip for now" }));
    expect(screen.queryByRole("dialog", { name: "What did this cost?" })).toBeNull();
  });
});

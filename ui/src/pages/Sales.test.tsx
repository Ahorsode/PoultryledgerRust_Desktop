// @vitest-environment jsdom
import { beforeAll, afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import type { OrderInput } from "../bindings/OrderInput";
import type { OrderView } from "../bindings/OrderView";
import type { SalesPageView } from "../bindings/SalesPageView";
import { ToastProvider } from "../components/toast";
import { formatCurrency } from "../lib/format";
import {
  buildInvoicePdf,
  buildWhatsAppInvoiceUrl,
  formatInvoiceNumber,
  invoiceFileName,
  invoiceLine,
  normalizeWhatsAppPhone,
} from "../lib/invoice";
import { formatEggStockCrateLabel, validateSalePaymentFields } from "../lib/sales";
import SalesPage, { salesFigures } from "./Sales";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);
// Loading jsPDF is slow while every test file starts at once; do it before the clock runs.
beforeAll(async () => {
  await import("jspdf");
}, 60_000);

afterEach(() => {
  cleanup();
  mockInvoke.mockReset();
});

const money = (n: number) => formatCurrency(n, "GHS");

function order(over: Partial<OrderView> = {}): OrderView {
  return {
    id: "0198-abcdef",
    customerId: "c1",
    invoiceNumber: null,
    subtotalAmount: "100",
    taxAmount: "0",
    totalAmount: "90",
    discountAmount: "10",
    status: "PENDING",
    orderDate: "2026-12-10T10:00:00.000Z",
    paidAt: null,
    customer: { name: "Ama Owusu", phone: "024 123 4567", address: null, balanceOwed: "90" },
    items: [
      { id: "l1", description: "Eggs (Large)", quantity: 75, unitPrice: "1.33", totalPrice: "100", inventoryId: "i1", livestockId: null },
    ],
    user: { initials: "AO", fullName: "Ama Owusu", role: "OWNER" },
    ...over,
  };
}

const page: SalesPageView = {
  orders: [
    order(),
    order({
      id: "o2",
      status: "COMPLETED",
      customerId: null,
      customer: null,
      totalAmount: "50",
      subtotalAmount: "50",
      orderDate: "2026-11-20T10:00:00.000Z",
      items: [{ id: "l2", description: "Layers A", quantity: 1, unitPrice: "50", totalPrice: "50", inventoryId: null, livestockId: "b1" }],
    }),
  ],
  orderCount: 72,
  customers: [{ id: "c1", name: "Ama Owusu", phone: "024 123 4567" }],
  eggItems: [
    { id: "i1", itemName: "Eggs (Large)", stockLevel: "95", sellingPrice: "45", categoryId: "cat1", categoryName: "Large" },
    { id: "i2", itemName: "Eggs (Unsorted)", stockLevel: "300", sellingPrice: "40", categoryId: "cat2", categoryName: "Unsorted" },
  ],
  eggStock: { totalEggs: 395, batches: [{ batchId: "b1", batchName: "Layers A", eggsRemaining: 95 }] },
  eggsByCategory: { cat1: 95, cat2: 300 },
  flocks: [
    { id: "b1", batchName: "Layers A", currentCount: 97, basePrice: "20" },
    { id: "b2", batchName: "Broilers B", currentCount: 10, basePrice: "0" },
  ],
  eggsPerCrate: 30,
  allowBatchOverride: false,
  allowWorkerDiscounts: true,
  defaultDiscountType: "item",
  canOverridePrice: true,
  canRecordPayment: true,
};

/** Answers each command; `sales_data` with the page. */
function show(over: Partial<SalesPageView> = {}, props: { sellFlockId?: string; canEdit?: boolean } = {}) {
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === "sales_data") return { ...page, ...over };
    if (cmd === "partner_create") return { id: "c9" };
    if (cmd === "download_save") return "C:\\Downloads\\invoice.pdf";
    return { id: "new" };
  });
  const onChanged = vi.fn();
  const onOpenCustomers = vi.fn();
  render(
    <ToastProvider>
      <SalesPage
        canEdit={props.canEdit ?? true}
        canViewCustomers
        currency="GHS"
        sellFlockId={props.sellFlockId}
        onChanged={onChanged}
        onOpenCustomers={onOpenCustomers}
        onOpenAnalytics={vi.fn()}
      />
    </ToastProvider>,
  );
  return { onChanged, onOpenCustomers };
}

const sent = (cmd: string) => mockInvoke.mock.calls.filter(([name]) => name === cmd).map(([, args]) => args);
const sentOrder = () => (sent("order_create")[0] as { input: OrderInput }).input;
const button = (name: string | RegExp) => screen.getByRole("button", { name });

async function type(label: RegExp | string, value: string) {
  const box = screen.getByLabelText(label);
  await userEvent.clear(box);
  if (value) await userEvent.type(box, value);
}

describe("sales page", () => {
  it("works out the figures like the web", () => {
    const f = salesFigures(page.orders, new Date(2026, 11, 22));
    expect(f).toMatchObject({ totalRevenue: 150, netRevenue: 140, pending: 1, thisMonth: 90, byCustomer: { c1: 90 } });
    expect(f.monthChange).toBeCloseTo(80);
    // 20 days between the first and last order.
    expect(f.avgDaily).toBeCloseTo(7.5);
    expect(salesFigures([]).monthChange).toBeNull();
  });

  it("numbers orders from the full count and marks what was sold", async () => {
    const { onOpenCustomers } = show();
    expect(await screen.findByText("72 TOTAL")).toBeTruthy();
    const first = screen.getByText("Order 72").closest("tr")!;
    expect(within(first).getByText("Eggs")).toBeTruthy();
    expect(within(first).getByText(money(90))).toBeTruthy();
    const second = screen.getByText("Order 71").closest("tr")!;
    expect(within(second).getByText("Birds")).toBeTruthy();
    expect(within(second).getByText("Walk-in Customer")).toBeTruthy();
    // A completed sale only offers its invoice.
    expect(within(second).getAllByRole("button")).toHaveLength(2);
    await userEvent.click(button("View all customers"));
    expect(onOpenCustomers).toHaveBeenCalled();
  });

  it("shows nothing to edit without the right to", async () => {
    show({ orders: [order()] }, { canEdit: false });
    await screen.findByText("Order 72");
    for (const name of ["Record a sale", "Record payment", "Mark as completed", "Cancel order"]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
    expect(button("Download invoice")).toBeTruthy();
  });

  it("completes, cancels and takes payments", async () => {
    const { onChanged } = show();
    await userEvent.click(await screen.findByRole("button", { name: "Mark as completed" }));
    expect(await screen.findByText("Order completed successfully")).toBeTruthy();
    await userEvent.click(button("Cancel order"));
    await waitFor(() => expect(sent("order_status")).toHaveLength(2));
    expect(sent("order_status")).toEqual([
      { id: "0198-abcdef", status: "COMPLETED" },
      { id: "0198-abcdef", status: "CANCELLED" },
    ]);

    await userEvent.click(button("Record payment"));
    expect((screen.getByLabelText(/Amount paid/) as HTMLInputElement).value).toBe("90");
    await type(/Amount paid/, "40.5");
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Record payment" }));
    await waitFor(() => expect(sent("payment_record")).toHaveLength(1));
    expect(sent("payment_record")[0]).toMatchObject({ customerId: "c1", orderId: "0198-abcdef", amount: "40.5" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(onChanged).toHaveBeenCalledTimes(3);
  });

  it("saves the invoice and opens WhatsApp", async () => {
    show();
    await userEvent.click((await screen.findAllByRole("button", { name: "Download and share to WhatsApp web" }))[0]);
    await waitFor(() => expect(sent("whatsapp_open")).toHaveLength(1), { timeout: 5000 });
    const saved = sent("download_save")[0] as { fileName: string; data: number[] };
    expect(saved.fileName).toBe("HL-2026-ABCDEF_Ama_Owusu.pdf");
    expect(String.fromCharCode(...saved.data.slice(0, 5))).toBe("%PDF-");
    expect((sent("whatsapp_open")[0] as { url: string }).url).toMatch(/^https:\/\/web\.whatsapp\.com\/send\?phone=233241234567&text=/);
  });
});

describe("recording a sale", () => {
  it("sells crates to a walk-in customer with a line and a sale discount", async () => {
    const { onChanged } = show();
    await userEvent.click(await screen.findByRole("button", { name: "Record a sale" }));
    // Starts on the unsorted eggs at the set price.
    expect((screen.getByLabelText(/Price per crate/) as HTMLInputElement).value).toBe("40");
    await type(/Crates sold/, "2");
    await userEvent.click(screen.getByRole("radio", { name: "Free crates" }));
    await type(/Free crates on top/, "1");
    expect(screen.getByText("1 crate")).toBeTruthy();
    await userEvent.click(button(/Continue to payment/));

    await userEvent.type(screen.getByRole("spinbutton", { name: "Discount" }), "5");
    const received = screen.getByLabelText(/Money received/) as HTMLInputElement;
    await waitFor(() => expect(received.value).toBe("75"));
    expect(received.readOnly).toBe(true);
    await userEvent.click(button("Record sale"));
    expect(await screen.findByText("Sale recorded")).toBeTruthy();
    expect(sentOrder()).toMatchObject({
      discountAmount: "5",
      totalCashReceived: "75",
      paymentMethod: "CASH",
      currency: "GHS",
      items: [
        {
          description: "Eggs (Unsorted)",
          // Two paid and one free leave the stock.
          quantity: "3",
          unitPrice: "40",
          inventoryId: "i2",
          eggAllocationMode: "fifo",
          lineDiscountAmount: "40",
          lineDiscountType: "item",
        },
      ],
    });
    expect(sentOrder().customerId).toBeUndefined();
    expect(sentOrder().completeNow).toBeUndefined();
    expect(onChanged).toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("asks about handing over the goods when money is still owed", async () => {
    show({}, { sellFlockId: "b1" });
    // Quick sell opens the form on the flock.
    expect(((await screen.findByLabelText(/Price for one/)) as HTMLInputElement).value).toBe("20");
    await userEvent.click(screen.getByRole("combobox", { name: /Customer/ }));
    await userEvent.click(screen.getByRole("option", { name: /Ama Owusu/ }));
    await userEvent.click(button(/Continue to payment/));
    await userEvent.click(screen.getByRole("radio", { name: "Credit" }));
    await type(/Money received/, "5");
    await userEvent.click(button("Record sale"));
    expect(screen.getByRole("dialog", { name: "Hand over the goods now?" })).toBeTruthy();
    expect(sent("order_create")).toHaveLength(0);
    await userEvent.click(button("Save for later"));
    expect(await screen.findByText("Sale saved. Complete it later from the sales list.")).toBeTruthy();
    expect(sentOrder()).toMatchObject({
      customerId: "c1",
      completeNow: false,
      paymentMethod: "CREDIT",
      totalCashReceived: "5",
      items: [{ livestockId: "b1", quantity: "1", unitPrice: "20" }],
    });
  });

  it("says what stops a sale", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Record a sale" }));
    const next = button(/Continue to payment/) as HTMLButtonElement;
    // Unsorted eggs come from every layer flock's stock.
    await type(/Crates sold/, "14");
    expect(screen.getByText("Eggs (Unsorted) only has 13 crates (+5 eggs) available")).toBeTruthy();
    expect(next.disabled).toBe(true);
    await userEvent.click(button("Egg size"));
    await userEvent.click(screen.getByRole("radio", { name: /Large/ }));
    expect(screen.getByText("Eggs (Large) only has 3 crates (+5 eggs) available")).toBeTruthy();
    await userEvent.click(screen.getByRole("radio", { name: "Birds" }));
    expect(screen.getByText("Select a product")).toBeTruthy();
    await userEvent.click(screen.getByRole("combobox", { name: /Flock/ }));
    await userEvent.click(screen.getByRole("option", { name: /Broilers B/ }));
    await type(/How many/, "11");
    expect(screen.getByText("Broilers B only has 10 birds available")).toBeTruthy();
  });

  it("locks the price for workers and uses the farm's discount", async () => {
    show({ canOverridePrice: false, canRecordPayment: false });
    await userEvent.click(await screen.findByRole("button", { name: "Record a sale" }));
    expect((screen.getByLabelText(/Price per crate/) as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByText("Prices are set by the farm.")).toBeTruthy();
    expect(screen.queryByRole("radio", { name: "Other" })).toBeNull();
    expect(screen.queryByRole("radio", { name: "One flock" })).toBeNull();
    expect(screen.getByLabelText(/Free crates on top/)).toBeTruthy();
    await userEvent.click(button(/Continue to payment/));
    expect(screen.queryByText("Discount on the whole sale")).toBeNull();
    await userEvent.click(screen.getByRole("radio", { name: "MoMo" }));
    expect(screen.getByText("MoMo phone number is required")).toBeTruthy();
    await userEvent.click(screen.getByRole("radio", { name: "Credit" }));
    expect(screen.getByText("Credit sales require a saved customer")).toBeTruthy();
    expect((button("Record sale") as HTMLButtonElement).disabled).toBe(true);
  });

  it("adds a customer without leaving the sale", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Record a sale" }));
    await type(/Crates sold/, "3");
    await userEvent.click(button("Add a new customer"));
    await userEvent.type(screen.getByLabelText(/^Name/), " Yaw ");
    await userEvent.click(button("Save customer"));
    expect(await screen.findByText("Yaw added")).toBeTruthy();
    expect(sent("partner_create")[0]).toEqual({
      kind: "CUSTOMER",
      input: { name: "Yaw", phone: "", email: "", address: "", balanceOwed: "0" },
    });
    expect(screen.getByRole("combobox", { name: /Customer/ }).textContent).toBe("Yaw");
    expect((screen.getByLabelText(/Crates sold/) as HTMLInputElement).value).toBe("3");
  });

  it("closes only the list on Escape", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Record a sale" }));
    await userEvent.click(screen.getByRole("combobox", { name: /Customer/ }));
    expect(screen.getByRole("listbox")).toBeTruthy();
    await userEvent.keyboard("{ArrowDown}{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(screen.getByRole("dialog", { name: "Record a sale" })).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("invoice", () => {
  it("shows egg lines by the crate and names the file", () => {
    const [eggs] = order().items;
    expect(invoiceLine(eggs, 30, "GHS")).toEqual({ qty: "2 crates + 15 eggs", unit: "GHS 39.90 / crate" });
    expect(invoiceLine({ ...eggs, inventoryId: null, quantity: 3 }, 30, "GHS")).toEqual({ qty: "3", unit: "GHS 1.33" });
    expect(formatInvoiceNumber(order({ invoiceNumber: 1234 }))).toBe("HL-2026-001234");
    expect(invoiceFileName(order({ customer: null }))).toBe("HL-2026-ABCDEF_WalkIn.pdf");
  });

  it("draws a PDF, over several pages when the sale is long", async () => {
    const one = await buildInvoicePdf(order(), 30, "GHS");
    const long = await buildInvoicePdf(order({ items: Array.from({ length: 40 }, () => order().items[0]) }), 30, "GHS");
    const pages = (pdf: Uint8Array) => new TextDecoder("latin1").decode(pdf).match(/\/Type \/Page\b(?!s)/g)?.length;
    expect(pages(one)).toBe(1);
    expect(pages(long)!).toBeGreaterThan(1);
  });

  it("writes WhatsApp numbers the international way", () => {
    expect(normalizeWhatsAppPhone("024 123 4567")).toBe("233241234567");
    expect(normalizeWhatsAppPhone("+234 80 1234")).toBe("234801234");
    expect(buildWhatsAppInvoiceUrl(order({ customer: null }), "GHS")).toContain("send?text=Poultry%20Ledger%20invoice");
  });
});

describe("sale helpers", () => {
  it("labels egg stock in crates", () => {
    expect(formatEggStockCrateLabel(0)).toBe("0 crates");
    expect(formatEggStockCrateLabel(31)).toBe("1 crate (+1 egg)");
    expect(formatEggStockCrateLabel(65)).toBe("2 crates (+5 eggs)");
  });

  it("checks payment details", () => {
    expect(validateSalePaymentFields({ paymentMethod: "CASH" })).toEqual([]);
    expect(validateSalePaymentFields({ paymentMethod: "MOBILE_MONEY", paymentReference: "024", paymentAccountName: " " })).toEqual([
      "MoMo account holder name is required",
    ]);
  });
});

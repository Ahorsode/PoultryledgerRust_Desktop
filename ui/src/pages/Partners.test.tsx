// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import type { PartnerStatView } from "../bindings/PartnerStatView";
import type { StatementView } from "../bindings/StatementView";
import { ToastProvider } from "../components/toast";
import { farmCurrency } from "../lib/countries";
import { formatCurrency } from "../lib/format";
import PartnersPage, { type PartnerKind } from "./Partners";
import PartnerStatementPage, { entryDetails } from "./PartnerStatement";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => {
  cleanup();
  mockInvoke.mockReset();
});

const ama: PartnerStatView = {
  id: "c1",
  name: "Ama Owusu",
  phone: "",
  email: "",
  address: null,
  createdAt: "2026-12-01T00:00:00.000Z",
  balanceOwed: "120",
  orderCount: 2,
  totalSpent: "1050.5",
};
const kofi: PartnerStatView = { ...ama, id: "c2", name: "Kofi", balanceOwed: "0", orderCount: 0, totalSpent: "0" };

function show(kind: PartnerKind, canEdit = true) {
  const onOpenStatement = vi.fn();
  const onChanged = vi.fn();
  render(
    <ToastProvider>
      <PartnersPage
        kind={kind}
        partners={[ama, kofi]}
        currency="GHS"
        canEdit={canEdit}
        onChanged={onChanged}
        onOpenStatement={onOpenStatement}
        onHome={vi.fn()}
      />
    </ToastProvider>,
  );
  return { onOpenStatement, onChanged };
}

describe("currency", () => {
  it("follows the farm's country, then its settings, then GHS", () => {
    expect(farmCurrency("NG", "USD")).toBe("NGN");
    expect(farmCurrency(null, "USD")).toBe("USD");
    expect(farmCurrency(null, null)).toBe("GHS");
  });
});

describe("customers", () => {
  it("shows the totals and marks who owes money", () => {
    show("CUSTOMER");
    expect(screen.getByText("Total profiles")).toBeTruthy();
    expect(screen.getByText("VIP clients").previousElementSibling?.textContent).toBe("1");
    expect(screen.getByText("Portfolio value").previousElementSibling?.textContent).toBe(formatCurrency(1050.5, "GHS"));
    expect(screen.getByText("Total outstanding").previousElementSibling?.textContent).toBe(formatCurrency(120, "GHS"));
    expect(screen.getAllByText("DEBTOR")).toHaveLength(1);
    expect(screen.getByText("2 Sales")).toBeTruthy();
  });

  it("opens the statement from the card, and the call dialog without it", async () => {
    const { onOpenStatement } = show("CUSTOMER");
    await userEvent.click(screen.getAllByRole("button", { name: "Call" })[0]);
    expect(screen.getByText("No Number Saved")).toBeTruthy();
    expect(screen.getByText("Partner: Ama Owusu")).toBeTruthy();
    expect(onOpenStatement).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("link", { name: "Kofi" }));
    expect(onOpenStatement).toHaveBeenCalledWith("c2");
  });

  it("adds a customer with every field as typed and the old balance as a number", async () => {
    mockInvoke.mockResolvedValue({ id: "c3" });
    const { onChanged } = show("CUSTOMER");
    await userEvent.click(screen.getAllByRole("button", { name: "Add customer" })[0]);
    expect(screen.getByRole("dialog", { name: "Add a customer" })).toBeTruthy();
    await userEvent.type(screen.getByLabelText(/Name or company/), "Yaw");
    await userEvent.click(screen.getByRole("button", { name: "Address and money already owed" }));
    const owed = screen.getByLabelText(/They already owe you/) as HTMLInputElement;
    await userEvent.type(owed, "-5");
    expect(owed.value).toBe("");
    await userEvent.type(owed, "5");
    expect(owed.value).toBe("5");
    await userEvent.click(screen.getAllByRole("button", { name: "Add customer" }).at(-1)!);
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expect(mockInvoke).toHaveBeenCalledWith("partner_create", {
      kind: "CUSTOMER",
      input: { name: "Yaw", phone: "", email: "", address: "", balanceOwed: "5" },
    });
    expect(screen.getByText("Customer added")).toBeTruthy();
  });

  it("hides adding from people who cannot edit customers", () => {
    show("CUSTOMER", false);
    expect(screen.queryByRole("button", { name: /Add customer/ })).toBeNull();
  });
});

describe("suppliers", () => {
  it("uses the supplier words", async () => {
    mockInvoke.mockRejectedValue("Unauthorized");
    show("SUPPLIER");
    expect(screen.getByText("Total vendors")).toBeTruthy();
    expect(screen.getByText("CREDITOR")).toBeTruthy();
    expect(screen.getByText("2 Orders")).toBeTruthy();
    expect(screen.getAllByText("Add supplier")).toHaveLength(2);
    await userEvent.click(screen.getAllByRole("button", { name: /Add supplier/ })[0]);
    await userEvent.type(screen.getByLabelText(/Supplier or company name/), "Agro");
    await userEvent.click(screen.getAllByRole("button", { name: "Add supplier" }).at(-1)!);
    expect(await screen.findByText("Unauthorized")).toBeTruthy();
  });
});

describe("statements", () => {
  const base: StatementView = {
    id: "c1",
    name: "Ama Owusu",
    phone: null,
    email: null,
    address: null,
    balanceOwed: "120",
    orders: [],
    entries: [],
  };

  it("lists a customer's orders, numbered newest first", async () => {
    mockInvoke.mockResolvedValue({
      ...base,
      orders: [
        {
          id: "o2",
          status: "PENDING",
          orderDate: "2026-12-05T10:00:00.000Z",
          createdAt: "2026-12-05T10:00:00.000Z",
          totalAmount: "450",
          discountAmount: "50",
          items: [{ description: "Eggs", quantity: 15, totalPrice: "500" }],
        },
      ],
    } satisfies StatementView);
    render(<PartnerStatementPage kind="CUSTOMER" id="c1" currency="GHS" onBack={vi.fn()} />);
    expect(await screen.findByText("Order 1")).toBeTruthy();
    expect(screen.getByText("Balance owed (by customer)")).toBeTruthy();
    expect(screen.getAllByText("N/A")).toHaveLength(3);
    expect(screen.getByText(`-${formatCurrency(50, "GHS")} Off`)).toBeTruthy();
    expect(screen.getByText("x15")).toBeTruthy();
  });

  it("goes back when the profile is not found, and shows the empty supplier history", async () => {
    mockInvoke.mockResolvedValueOnce(null);
    const onBack = vi.fn();
    render(<PartnerStatementPage kind="SUPPLIER" id="gone" currency="GHS" onBack={onBack} />);
    await waitFor(() => expect(onBack).toHaveBeenCalled());
    cleanup();
    mockInvoke.mockResolvedValueOnce(base);
    render(<PartnerStatementPage kind="SUPPLIER" id="s1" currency="GHS" onBack={vi.fn()} />);
    expect(await screen.findByText("No transactions recorded yet.")).toBeTruthy();
    expect(screen.getByText("Balance owed (to vendor)")).toBeTruthy();
  });

  it("describes stock items by level and unit cost, and expenses by category", () => {
    const entry = {
      id: "inv-1",
      type: "Inventory",
      name: "Layer mash",
      date: "",
      amount: "2505",
      stockLevel: "10",
      unit: "bags",
      costPerUnit: "250.5",
      category: null,
    };
    expect(entryDetails(entry, "GHS")).toBe(`10 bags @ ${formatCurrency(250.5, "GHS")}/unit`);
    expect(entryDetails({ ...entry, type: "Expense", category: "TRANSPORT" }, "GHS")).toBe("TRANSPORT");
  });
});

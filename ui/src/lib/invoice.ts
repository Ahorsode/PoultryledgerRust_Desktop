// The sales invoice: a port of poultry-pms src/lib/invoices/browser-invoice.ts.
// The drawing is the web's, line for line. What differs is the delivery: Rust
// saves the file to the Downloads folder and opens WhatsApp Web in the
// person's own browser.

import type { OrderView } from "../bindings/OrderView";
import logoUrl from "../assets/invoice-logo.png?inline";
import { localeForCurrency } from "./countries";

/** The web's NEXT_PUBLIC_INVOICE_TAX_RATE default. */
const TAX_RATE = 0.15;

export type InvoiceOrder = Pick<
  OrderView,
  "id" | "invoiceNumber" | "orderDate" | "status" | "totalAmount" | "subtotalAmount" | "taxAmount" | "discountAmount"
> & {
  customer: { name: string; phone: string | null; address?: string | null } | null;
  items: Array<Pick<OrderView["items"][number], "description" | "quantity" | "unitPrice" | "totalPrice" | "inventoryId">>;
};

/**
 * "GHS 1,200.00". jsPDF's built-in Helvetica has no cedi or naira sign, so the
 * currency code is spelled out.
 */
export function formatMoneyCode(value: number, currency: string) {
  return `${currency} ${value.toLocaleString(localeForCurrency(currency), {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })}`;
}

function plural(count: number, one: string, many: string) {
  return `${count} ${count === 1 ? one : many}`;
}

/** Egg lines are stored per egg but sold by the crate; show them that way. */
export function invoiceLine(item: InvoiceOrder["items"][number], eggsPerCrate: number, currency: string) {
  const quantity = Number(item.quantity || 0);
  const unitPrice = Number(item.unitPrice || 0);
  if (!item.inventoryId || eggsPerCrate <= 0) {
    return { qty: String(quantity), unit: formatMoneyCode(unitPrice, currency) };
  }
  const crates = Math.floor(quantity / eggsPerCrate);
  const loose = quantity % eggsPerCrate;
  const parts: string[] = [];
  if (crates > 0) parts.push(plural(crates, "crate", "crates"));
  if (loose > 0) parts.push(plural(loose, "egg", "eggs"));
  return {
    qty: parts.join(" + ") || "0 crates",
    unit: `${formatMoneyCode(unitPrice * eggsPerCrate, currency)} / crate`,
  };
}

/** `HL-2026-001234`; until the server gives a number, the end of the order's id. */
export function formatInvoiceNumber(order: Pick<InvoiceOrder, "id" | "invoiceNumber" | "orderDate">) {
  const year = new Date(order.orderDate).getFullYear();
  const number =
    order.invoiceNumber != null ? String(order.invoiceNumber).padStart(6, "0") : order.id.slice(-6).toUpperCase();
  return `HL-${year}-${number}`;
}

function fileSafe(value: string) {
  return value.replace(/[^a-z0-9_-]+/gi, "_").replace(/^_+|_+$/g, "") || "WalkIn";
}

export function invoiceFileName(order: InvoiceOrder) {
  return `${formatInvoiceNumber(order)}_${fileSafe(order.customer?.name || "WalkIn")}.pdf`;
}

/** Draws the invoice and returns the PDF's bytes. */
export async function buildInvoicePdf(order: InvoiceOrder, eggsPerCrate: number, currency: string): Promise<Uint8Array> {
  // Loaded only when someone asks for an invoice.
  const { jsPDF } = await import("jspdf");
  const doc = new jsPDF({ unit: "pt", format: "a4" });
  const pageWidth = doc.internal.pageSize.getWidth();
  const money = (value: number) => formatMoneyCode(value, currency);
  const isPaid = ["PAID", "COMPLETED"].includes(order.status.toUpperCase());

  const grossTotal = Number(order.totalAmount || 0);
  const storedTax = Number(order.taxAmount || 0);
  const taxAmount = storedTax > 0 ? storedTax : grossTotal - grossTotal / (1 + TAX_RATE);
  const taxableBase = grossTotal - taxAmount;
  const subtotal =
    Number(order.subtotalAmount) || order.items.reduce((sum, item) => sum + Number(item.totalPrice || 0), 0);
  const discount = Number(order.discountAmount || 0);

  doc.setFillColor(15, 23, 42);
  doc.rect(0, 0, pageWidth, 122, "F");
  doc.addImage(logoUrl, "PNG", 48, 34, 54, 54);

  doc.setTextColor(255, 255, 255);
  doc.setFont("helvetica", "bold");
  doc.setFontSize(24);
  doc.text("Poultry Ledger", 116, 54);
  doc.setFontSize(9);
  doc.setTextColor(148, 163, 184);
  doc.text("Farm-Gate Sales Invoice", 116, 74);

  doc.setFontSize(10);
  doc.setTextColor(226, 232, 240);
  const date = new Date(order.orderDate).toLocaleDateString("en-GH", { year: "numeric", month: "short", day: "numeric" });
  doc.text(`Invoice ${formatInvoiceNumber(order)}`, pageWidth - 48, 48, { align: "right" });
  doc.text(`Date ${date}`, pageWidth - 48, 66, { align: "right" });
  doc.text(`Status ${(order.status || "PENDING").toUpperCase()}`, pageWidth - 48, 84, { align: "right" });

  if (isPaid) {
    doc.setTextColor(209, 250, 229);
    doc.setFont("helvetica", "bold");
    doc.setFontSize(96);
    doc.text("PAID", pageWidth / 2, 360, { align: "center", angle: -24 });
  }

  doc.setTextColor(15, 23, 42);
  doc.setFont("helvetica", "bold");
  doc.setFontSize(11);
  doc.text("Bill To", 48, 166);
  doc.setFont("helvetica", "normal");
  doc.setFontSize(10);
  doc.setTextColor(71, 85, 105);
  doc.text(order.customer?.name || "Walk-in Customer", 48, 185);
  if (order.customer?.phone) doc.text(order.customer.phone, 48, 201);
  if (order.customer?.address) doc.text(order.customer.address, 48, 217);

  doc.setFillColor(240, 253, 244);
  doc.roundedRect(pageWidth - 216, 152, 168, 72, 6, 6, "F");
  doc.setTextColor(5, 150, 105);
  doc.setFont("helvetica", "bold");
  doc.setFontSize(9);
  doc.text("TOTAL RECEIPT", pageWidth - 132, 176, { align: "center" });
  doc.setFontSize(18);
  doc.text(money(grossTotal), pageWidth - 132, 200, { align: "center" });

  const tableTop = 266;
  doc.setFillColor(15, 23, 42);
  doc.roundedRect(48, tableTop - 24, pageWidth - 96, 30, 5, 5, "F");
  doc.setTextColor(255, 255, 255);
  doc.setFont("helvetica", "bold");
  doc.setFontSize(9);
  doc.text("Description", 62, tableTop - 5);
  doc.text("Qty", 352, tableTop - 5, { align: "right" });
  doc.text("Unit price", 452, tableTop - 5, { align: "right" });
  doc.text("Total", pageWidth - 62, tableTop - 5, { align: "right" });

  doc.setFont("helvetica", "normal");
  doc.setFontSize(9);
  doc.setTextColor(51, 65, 85);

  let y = tableTop + 18;
  order.items.forEach((item, index) => {
    if (y > 690) {
      doc.addPage();
      y = 72;
    }
    if (index % 2 === 0) {
      doc.setFillColor(248, 250, 252);
      doc.rect(48, y - 14, pageWidth - 96, 28, "F");
    }
    const line = invoiceLine(item, eggsPerCrate, currency);
    doc.text(item.description || "Sale Item", 62, y, { maxWidth: 200 });
    doc.text(line.qty, 352, y, { align: "right" });
    doc.text(line.unit, 452, y, { align: "right" });
    doc.text(money(Number(item.totalPrice || 0)), pageWidth - 62, y, { align: "right" });
    y += 30;
  });

  const totalsTop = Math.max(y + 24, 520);
  const labelX = pageWidth - 230;
  const valueX = pageWidth - 62;
  const row = (label: string, value: string, offset: number, bold = false) => {
    doc.setFont("helvetica", bold ? "bold" : "normal");
    doc.setTextColor(bold ? 15 : 71, bold ? 23 : 85, bold ? 42 : 105);
    doc.text(label, labelX, totalsTop + offset);
    doc.text(value, valueX, totalsTop + offset, { align: "right" });
  };

  doc.setDrawColor(226, 232, 240);
  doc.line(labelX, totalsTop - 18, valueX, totalsTop - 18);
  row("Line Subtotal", money(subtotal), 0);
  row("Discount", `-${money(discount)}`, 22);
  row(`Tax (${Math.round(TAX_RATE * 100)}% incl.)`, money(taxAmount), 44);
  row("Taxable Base", money(taxableBase), 66);
  row("Amount Paid", money(grossTotal), 94, true);

  doc.setFillColor(15, 23, 42);
  doc.rect(0, 776, pageWidth, 66, "F");
  doc.setTextColor(148, 163, 184);
  doc.setFont("helvetica", "normal");
  doc.setFontSize(8);
  doc.text(
    "Generated by Poultry Ledger. Keep this invoice as the official farm-gate transaction receipt.",
    pageWidth / 2,
    812,
    { align: "center" },
  );

  return new Uint8Array(doc.output("arraybuffer"));
}

export function normalizeWhatsAppPhone(phone?: string | null) {
  if (!phone) return "";
  const digits = phone.replace(/[^\d]/g, "");
  return digits.startsWith("0") ? `233${digits.slice(1)}` : digits;
}

export function buildWhatsAppInvoiceUrl(order: InvoiceOrder, currency: string) {
  const message = [
    `Poultry Ledger invoice ${formatInvoiceNumber(order)}`,
    `Customer: ${order.customer?.name || "Walk-in Customer"}`,
    `Amount: ${formatMoneyCode(Number(order.totalAmount || 0), currency)}`,
    `Status: ${(order.status || "PENDING").toUpperCase()}`,
    "The PDF invoice has been downloaded on this computer and is ready to attach.",
  ].join("\n");
  const phone = normalizeWhatsAppPhone(order.customer?.phone);
  return `https://web.whatsapp.com/send?${phone ? `phone=${phone}&` : ""}text=${encodeURIComponent(message)}`;
}

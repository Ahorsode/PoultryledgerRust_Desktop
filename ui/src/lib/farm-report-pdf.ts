// Port of poultry-pms src/app/api/reports/pdf/route.ts, drawn with jsPDF
// instead of PDFKit: same text, positions and colours. PDFKit places text by
// its top edge, so every line here uses that baseline too.

import type { FarmReportView } from "../bindings/FarmReportView";
import { formatMoneyCode } from "./invoice";

const day = (value: string) => new Date(value).toLocaleDateString(undefined, { timeZone: "UTC" });

export const farmReportFileName = (start: string, end: string) => `Poultry_Performance_Report_${start}_to_${end}.pdf`;

/** `start` and `end` are `YYYY-MM-DD`, as picked. */
export async function buildFarmReportPdf(report: FarmReportView, start: string, end: string, currency: string): Promise<Uint8Array> {
  const { jsPDF } = await import("jspdf");
  const doc = new jsPDF({ unit: "pt", format: "a4" });
  const money = (v: number) => formatMoneyCode(v, currency);
  const text = (
    value: string,
    x: number,
    y: number,
    { size = 8, color = "#0f172a", bold = false, right }: { size?: number; color?: string; bold?: boolean; right?: number } = {},
  ) => {
    doc.setFont("helvetica", bold ? "bold" : "normal");
    doc.setFontSize(size);
    doc.setTextColor(color);
    if (right) doc.text(value, x + right, y, { align: "right", baseline: "top" });
    else doc.text(value, x, y, { baseline: "top" });
  };
  const line = (y: number, color: string) => {
    doc.setDrawColor(color);
    doc.line(40, y, 550, y);
  };
  /** Shortens a cell that would run into the next column. */
  const fit = (value: string, width: number) => {
    let cut = value;
    while (cut.length > 1 && doc.getTextWidth(cut) > width) cut = cut.slice(0, -1);
    return cut;
  };

  text("POULTRY MANAGEMENT SYSTEM", 40, 40, { size: 20, color: "#1e293b", bold: true });
  text("Comprehensive Performance & GAAP Ledger Report", 40, 65, { size: 12, color: "#64748b" });
  line(85, "#e2e8f0");

  text(`Report Period: ${day(start)} to ${day(end)}`, 40, 100, { size: 10 });
  text(`Generated On: ${new Date().toLocaleString()}`, 40, 115, { size: 10 });
  text("Report generated for your active farm", 40, 130, { size: 10 });

  doc.setFillColor("#f8fafc");
  doc.rect(40, 155, 515, 80, "F");
  text("KEY PERFORMANCE INDICATORS (KPIs)", 50, 165, { size: 11, bold: true });
  const { kpis } = report;
  const grey = { size: 9, color: "#475569" };
  text("Financials", 50, 185, { ...grey, bold: true });
  text(`Total Revenue: ${money(kpis.totalRevenue)}`, 50, 198, grey);
  text(`Total Expense: ${money(kpis.totalExpense)}`, 50, 210, grey);
  text(`Net Income: ${money(kpis.netIncome)}`, 50, 222, { size: 9, bold: true, color: kpis.netIncome >= 0 ? "#16a34a" : "#dc2626" });
  text("Production Metrics", 220, 185, { ...grey, bold: true });
  text(`Eggs Collected: ${kpis.totalEggsCollected.toLocaleString()} pcs`, 220, 198, grey);
  text(`Feed Consumed: ${kpis.totalFeedConsumed.toLocaleString()} bags`, 220, 210, grey);
  text(`Average FCR: ${kpis.averageFcr.toFixed(2)}`, 220, 222, grey);
  text("Livestock Health", 390, 185, { ...grey, bold: true });
  text(`Total Mortality: ${kpis.totalMortality} birds`, 390, 198, grey);
  text(`Mortality Rate: ${kpis.mortalityRate.toFixed(2)}%`, 390, 210, grey);

  text("FINANCIAL LEDGER STATEMENTS", 40, 255, { size: 11, bold: true });
  line(270, "#cbd5e1");
  const ledgerHeader = (y: number) => {
    const head = { color: "#475569" };
    (["Date", "Type", "Category", "Method", "Status", "Reference"] as const).forEach((label, i) =>
      text(label, [40, 100, 160, 280, 350, 410][i], y, head),
    );
    text("Amount", 490, y, { ...head, right: 60 });
    line(y + 12, "#e2e8f0");
    return y + 18;
  };
  let y = ledgerHeader(275);
  for (const t of report.financials) {
    if (y > 750) {
      doc.addPage();
      y = ledgerHeader(40);
    }
    text(day(t.transactionDate), 40, y);
    text(t.type, 100, y, { color: t.type === "REVENUE" ? "#16a34a" : "#dc2626" });
    text(t.category.slice(0, 20), 160, y);
    text(fit(t.paymentMethod, 66), 280, y);
    text(t.paymentStatus, 350, y, {
      color: t.paymentStatus === "PAID" ? "#16a34a" : t.paymentStatus === "UNPAID" ? "#dc2626" : "#d97706",
    });
    text((t.referenceNum || "N/A").slice(0, 15), 410, y, { color: "#475569" });
    text(money(t.amount), 490, y, { right: 60 });
    y += 15;
  }

  if (y > 550) {
    doc.addPage();
    y = 40;
  } else {
    y += 20;
  }
  text("FLOCK PRODUCTION PERFORMANCE", 40, y, { size: 11, bold: true });
  line(y + 15, "#cbd5e1");
  y += 20;
  const head = { color: "#475569" };
  text("Flock Name", 40, y, head);
  text("Status", 160, y, head);
  text("Initial Count", 240, y, { ...head, right: 60 });
  text("Current Count", 320, y, { ...head, right: 60 });
  text("Mortality", 400, y, { ...head, right: 60 });
  text("Feed Consumed", 470, y, { ...head, right: 80 });
  line(y + 12, "#e2e8f0");
  y += 18;
  for (const b of report.batches) {
    if (y > 750) {
      doc.addPage();
      y = 40;
    }
    text(fit(b.batchName, 115), 40, y);
    text(b.status.toUpperCase(), 160, y, { color: b.status === "active" ? "#16a34a" : "#64748b" });
    text(b.initialCount.toLocaleString(), 240, y, { right: 60 });
    text(b.currentCount.toLocaleString(), 320, y, { right: 60 });
    text(String(b.mortalityCount), 400, y, { right: 60, color: b.mortalityCount > 0 ? "#dc2626" : "#0f172a" });
    text(`${b.feedConsumed.toLocaleString()} bags`, 470, y, { right: 80 });
    y += 15;
  }

  const pages = doc.getNumberOfPages();
  for (let page = 1; page <= pages; page++) {
    doc.setPage(page);
    doc.setFont("helvetica", "normal");
    doc.setFontSize(7);
    doc.setTextColor("#94a3b8");
    doc.text(`Poultry PMS Report System | Page ${page} of ${pages}`, 297.5, 800, { align: "center", baseline: "top" });
  }
  return new Uint8Array(doc.output("arraybuffer"));
}

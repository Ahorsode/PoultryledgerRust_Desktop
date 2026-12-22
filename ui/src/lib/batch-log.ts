// Port of poultry-pms src/lib/reports/batch-log-entries.ts: everything logged
// against a flock as one list, for the logs history and the batch report.

import type { ExpenseLine } from "../bindings/ExpenseLine";
import type { FlockLogs } from "../bindings/FlockLogs";
import type { PersonView } from "../bindings/PersonView";
import { formatCurrency } from "./format";

export type LogEntryType = "FEED" | "MORTALITY" | "EGGS" | "WEIGHT" | "HEALTH" | "SALES" | "EXPENSE";

export type BatchLogEntry = {
  id: string;
  type: LogEntryType;
  date: string;
  title: string;
  detail: string;
  amount?: number;
  user?: PersonView | null;
};

/** `compareNewestFirst`: later dates first, then the larger id. */
function compareNewestFirst(a: { date: string; id: string }, b: { date: string; id: string }) {
  const dateDiff = new Date(b.date).getTime() - new Date(a.date).getTime();
  if (dateDiff !== 0) return dateDiff;
  return b.id.localeCompare(a.id);
}

/** `buildBatchLogEntries`. `expenses` is null for those who may not see finance. */
export function buildBatchLogEntries(logs: FlockLogs, expenses: ExpenseLine[] | null, currency: string): BatchLogEntry[] {
  const entries: BatchLogEntry[] = [];
  for (const log of logs.feedingLogs) {
    entries.push({
      id: `feed-${log.id}`,
      type: "FEED",
      date: log.logDate,
      title: log.itemName || "Feed consumption",
      detail: `${Number(log.amountConsumed).toLocaleString()} ${log.unit || "bags"} consumed`,
      user: log.user,
    });
  }
  for (const record of logs.mortalityRecords) {
    entries.push({
      id: `mortality-${record.id}`,
      type: "MORTALITY",
      date: record.logDate,
      title: record.type === "SICK" ? "Sick birds recorded" : "Mortality recorded",
      detail: `${record.count} bird${record.count === 1 ? "" : "s"} · ${record.type === "SICK" ? "Sick" : "Dead"}`,
      user: record.user,
    });
  }
  for (const record of logs.eggProduction) {
    entries.push({
      id: `eggs-${record.id}`,
      type: "EGGS",
      date: record.logDate,
      title: "Egg collection",
      detail: `${record.eggsCollected.toLocaleString()} eggs collected`,
      user: record.user,
    });
  }
  for (const record of logs.weightRecords) {
    entries.push({
      id: `weight-${record.id}`,
      type: "WEIGHT",
      date: record.logDate,
      title: "Weight check",
      detail: `Average weight ${Number(record.averageWeight).toFixed(2)} kg`,
      user: record.user,
    });
  }
  const schedule = (prefix: string, label: string) => (s: FlockLogs["vaccinations"][number]) =>
    entries.push({
      id: `${prefix}-${s.id}`,
      type: "HEALTH",
      date: s.scheduledDate,
      title: `${label} · ${s.name}`,
      detail: [s.status, s.quantity != null ? `${Number(s.quantity)} ${s.unit || "doses"}` : null, s.notes].filter(Boolean).join(" · "),
    });
  logs.vaccinations.forEach(schedule("vaccine", "Vaccination"));
  logs.medications.forEach(schedule("med", "Medication"));
  if (expenses) {
    for (const sale of logs.salesRecords) {
      entries.push({
        id: `sale-${sale.id}`,
        type: "SALES",
        date: sale.logDate,
        title: sale.description || "Sale",
        detail: `${sale.quantity.toLocaleString()} units @ ${formatCurrency(sale.unitPrice, currency)}`,
        amount: sale.totalPrice,
      });
    }
    for (const expense of expenses) {
      entries.push({
        id: `expense-${expense.id}`,
        type: "EXPENSE",
        date: expense.date,
        title: expense.description || expense.category || "Expense",
        detail: [expense.category, expense.kind, expense.percentage != null ? `${expense.percentage}%` : null].filter(Boolean).join(" · "),
        amount: expense.amount,
      });
    }
  }
  return entries.sort((a, b) => compareNewestFirst(a, b));
}

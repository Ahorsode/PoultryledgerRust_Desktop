// Sale quantities, discounts, egg stock and payment checks for the sale form:
// a copy of poultry-pms src/lib/sales/{sale-quantity-utils,
// egg-sale-allocation-utils,sale-payment-utils}.ts. These only drive what the
// form shows; the sale itself is priced and checked again in Rust.

import type { SaleEggItemView } from "../bindings/SaleEggItemView";

export const DEFAULT_EGGS_PER_CRATE = 30;

export type LineDiscountType = "flat" | "percent" | "item";
export type EggAllocationMode = "fifo" | "batch";

/** `Math.round(value * 100) / 100`. */
export function toMoney(value: number) {
  return Math.round(value * 100) / 100;
}

export function cratesInEggs(crates: number, eggsPerCrate = DEFAULT_EGGS_PER_CRATE) {
  return crates <= 0 ? 0 : crates * eggsPerCrate;
}

/** Money value of free units given on top of the paid quantity. */
export function computeItemGiveawayDiscount(giveawayQty: number, unitPrice: number) {
  if (giveawayQty <= 0 || unitPrice <= 0) return 0;
  return Math.max(0, giveawayQty * unitPrice);
}

/** Stock leaving = paid units + free units. */
export function saleQuantityWithGiveaway(paidQuantity: number, giveawayQuantity: number) {
  return Math.max(0, paidQuantity) + Math.max(0, giveawayQuantity);
}

export function computeLineDiscount(lineSubtotal: number, amount: number, type: "flat" | "percent" = "flat") {
  if (lineSubtotal <= 0) return 0;
  const wanted = type === "percent" ? (lineSubtotal * amount) / 100 : amount;
  return Math.min(lineSubtotal, Math.max(0, wanted));
}

export function formatEggStockCrateLabel(eggsInStock: number, eggsPerCrate = DEFAULT_EGGS_PER_CRATE) {
  if (eggsInStock <= 0) return "0 crates";
  const crates = Math.floor(eggsInStock / eggsPerCrate);
  const remainder = eggsInStock % eggsPerCrate;
  const crateLabel = crates === 1 ? "crate" : "crates";
  if (remainder === 0) return `${crates} ${crateLabel}`;
  return `${crates} ${crateLabel} (+${remainder} ${remainder === 1 ? "egg" : "eggs"})`;
}

type EggRow = Pick<SaleEggItemView, "itemName" | "categoryName">;

export function isUnsortedEggInventory(row: EggRow | null | undefined) {
  if (!row) return false;
  const name = row.itemName.toLowerCase();
  return name.includes("unsorted") || (row.categoryName ?? "").toLowerCase().includes("unsorted") || name === "eggs";
}

/** "Eggs (Large)" → "Large". */
export function eggSizeLabelFromRow(row: EggRow | null | undefined) {
  const name = row?.itemName ?? "Eggs";
  return name.match(/\(([^)]+)\)/)?.[1] ?? name;
}

/** The item a new egg line starts on: unsorted eggs when there are any. */
export function defaultEggInventoryRow<T extends EggRow>(rows: T[]): T | null {
  return rows.find(isUnsortedEggInventory) ?? rows[0] ?? null;
}

export type SalePaymentMethod = "CASH" | "MOBILE_MONEY" | "BANK_TRANSFER" | "CREDIT";

export const SALE_PAYMENT_METHOD_OPTIONS: Array<{ value: SalePaymentMethod; label: string }> = [
  { value: "CASH", label: "Cash" },
  { value: "MOBILE_MONEY", label: "MoMo" },
  { value: "BANK_TRANSFER", label: "Bank" },
  { value: "CREDIT", label: "Credit" },
];

export function validateSalePaymentFields(input: {
  paymentMethod: SalePaymentMethod;
  paymentReference?: string;
  paymentAccountName?: string;
  customerId?: string;
}): string[] {
  const errors: string[] = [];
  if (input.paymentMethod === "MOBILE_MONEY") {
    if (!input.paymentReference?.trim()) errors.push("MoMo phone number is required");
    if (!input.paymentAccountName?.trim()) errors.push("MoMo account holder name is required");
  }
  if (input.paymentMethod === "CREDIT" && !input.customerId) errors.push("Credit sales require a saved customer");
  return errors;
}

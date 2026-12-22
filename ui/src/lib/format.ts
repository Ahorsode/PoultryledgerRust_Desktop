import { localeForCurrency } from "./countries";
// Display formatting only, copied from the web's flock-ui.tsx.

const number = new Intl.NumberFormat("en-US");

export function formatCount(value: number | null | undefined): string {
  return number.format(Number(value || 0));
}

export function formatShortDate(value: string | null | undefined): string {
  if (!value) return "—";
  return new Date(value).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

/** `new Date(x).toISOString().split('T')[0]`: the value for a date input. */
export function dateInputValue(value: string | null | undefined): string {
  return (value ? new Date(value) : new Date()).toISOString().split("T")[0];
}

export function cn(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

/** The web's `formatDate`: "Dec 21, 2026". */
export function formatDate(value: string | Date): string {
  return new Date(value).toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" });
}

/** `currencySymbol`: "GH₵" for GHS. */
export function currencySymbol(currency: string): string {
  try {
    const part = new Intl.NumberFormat(localeForCurrency(currency), { style: "currency", currency, currencyDisplay: "narrowSymbol" })
      .formatToParts(0)
      .find((item) => item.type === "currency");
    return part?.value ?? currency;
  } catch {
    return currency;
  }
}

/** Compact amount for chart axes, e.g. "GH₵12K". */
export function formatCompactMoney(amount: number | string, currency: string): string {
  return `${currencySymbol(currency)}${new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 }).format(Number(amount))}`;
}

/** The web's `formatCurrency`: "GH₵1,200.00", in the currency's home style. */
export function formatCurrency(amount: number | string, currency: string): string {
  return new Intl.NumberFormat(localeForCurrency(currency), { style: "currency", currency }).format(Number(amount));
}

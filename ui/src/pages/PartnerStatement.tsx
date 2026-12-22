// Port of poultry-pms src/app/dashboard/sales/customers/[id]/statement and
// src/app/dashboard/suppliers/[id]/statement: a customer's orders, or what a
// supplier sold the farm (stock items and expenses).

import { useEffect, useState } from "react";
import { ArrowLeft, Calendar, Download, Mail, MapPin, Phone, Receipt, ShoppingBag, ShoppingCart, Tag } from "lucide-react";
import type { StatementView } from "../bindings/StatementView";
import type { SupplierEntryView } from "../bindings/SupplierEntryView";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
import type { PartnerKind } from "./Partners";

/** The page's `details` line for a supplier entry. */
export function entryDetails(e: SupplierEntryView, currency: string): string | null {
  if (e.type === "Inventory") {
    return `${Number(e.stockLevel)} ${e.unit} @ ${formatCurrency(e.costPerUnit ?? 0, currency)}/unit`;
  }
  return e.category;
}

export default function PartnerStatementPage({
  kind,
  id,
  currency,
  onBack,
}: {
  kind: PartnerKind;
  id: string;
  currency: string;
  /** Back to the list; also where the web redirects an unknown id. */
  onBack: () => void;
}) {
  const [statement, setStatement] = useState<StatementView | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const isSupplier = kind === "SUPPLIER";

  useEffect(() => {
    let live = true;
    api
      .partnerStatement(kind, id)
      .then((s) => {
        if (!live) return;
        // `redirect('/dashboard/…')` when the profile is not found.
        if (s === null) onBack();
        else setStatement(s);
      })
      .catch((err) => live && setError(errorMessage(err)));
    return () => {
      live = false;
    };
  }, [kind, id, onBack]);

  if (error) {
    return (
      <div className="mx-auto max-w-[1200px] px-5 py-9">
        <div className="rounded-lg border border-neg/40 bg-card p-4 text-sm text-neg">{error}</div>
      </div>
    );
  }
  if (!statement) return <div className="mx-auto max-w-[1200px] px-5 py-9 text-fg-3">Loading…</div>;

  const iconTone = isSupplier ? "text-fg-3" : "text-fg-2";

  return (
    <div className="relative mx-auto max-w-[1200px] space-y-7 px-5 py-9">
      <div className="flex flex-col items-start justify-between gap-4 sm:flex-row sm:items-center">
        <div className="flex items-center gap-4">
          <button
            type="button"
            aria-label="Back"
            onClick={onBack}
            className="shrink-0 rounded-full border border-fg/10 bg-fg/5 p-3 transition-colors hover:bg-fg/10"
          >
            <ArrowLeft className={cn("h-6 w-6", isSupplier ? "text-fg-3" : "text-fg-2")} />
          </button>
          <div>
            <h1 className="text-3xl font-semibold leading-tight text-fg">Statement</h1>
            <p className="mt-2 text-sm text-fg-2">{statement.name}</p>
          </div>
        </div>
        <button
          type="button"
          disabled
          className="flex h-10 cursor-not-allowed items-center gap-2 rounded-lg border border-fg/[0.08] bg-raised px-4 text-sm text-fg-3 opacity-50 transition-colors"
        >
          <Download className="h-4 w-4" />
          PDF download coming soon
        </button>
      </div>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
        <div className="space-y-6">
          <div className="relative h-fit overflow-hidden rounded-xl border border-fg/10 bg-fg/10">
            <div className="space-y-6 p-6">
              <div className="flex items-center gap-4 border-b border-fg/5 pb-6">
                <div
                  className={cn(
                    "flex h-14 w-14 items-center justify-center rounded-lg text-xl font-medium",
                    isSupplier ? "bg-fg/[0.04] text-fg" : "bg-fg/[0.06] text-fg-2",
                  )}
                >
                  {statement.name.charAt(0)}
                </div>
                <div className="overflow-hidden">
                  <h3 className="truncate text-lg font-medium text-fg">{statement.name}</h3>
                  <p className={cn("text-xs font-medium", isSupplier ? "text-fg" : "text-fg-2")}>
                    {isSupplier ? "Supply partner" : "Customer account"}
                  </p>
                </div>
              </div>

              <div className="space-y-4">
                <div className="flex items-center gap-3 text-fg/70">
                  <Phone className={cn("h-4 w-4", iconTone)} />
                  <span className="text-sm font-medium">{statement.phone || "N/A"}</span>
                </div>
                <div className="flex items-center gap-3 text-fg/70">
                  <Mail className={cn("h-4 w-4", iconTone)} />
                  <span className="truncate text-sm font-medium">{statement.email || "N/A"}</span>
                </div>
                <div className="flex items-center gap-3 text-fg/70">
                  <MapPin className={cn("h-4 w-4", iconTone)} />
                  <span className="line-clamp-2 text-sm font-medium">{statement.address || "N/A"}</span>
                </div>
              </div>

              <div className="space-y-4 border-t border-fg/5 pt-6">
                <div className="rounded-md border border-fg/[0.08] bg-fg/[0.04] p-4">
                  <p className="mb-1 text-xs font-medium text-neg">{isSupplier ? "Balance owed (to vendor)" : "Balance owed (by customer)"}</p>
                  <p className="text-2xl font-medium text-neg">{formatCurrency(statement.balanceOwed, currency)}</p>
                </div>
              </div>
            </div>
          </div>
        </div>

        <div className="space-y-4 lg:col-span-2">
          <h2 className="mb-4 px-2 text-lg font-semibold text-fg">{isSupplier ? "Transaction history" : "Order history"}</h2>
          {isSupplier ? <SupplierEntries entries={statement.entries} currency={currency} /> : <CustomerOrders statement={statement} currency={currency} />}
        </div>
      </div>
    </div>
  );
}

function Empty({ text }: { text: string }) {
  return (
    <div className="flex flex-col items-center justify-center rounded-lg border border-dashed border-fg/10 bg-fg/5 py-20 text-fg/60">{text}</div>
  );
}

function CustomerOrders({ statement, currency }: { statement: StatementView; currency: string }) {
  if (statement.orders.length === 0) return <Empty text="No orders recorded yet." />;
  return (
    <>
      {statement.orders.map((order, index) => (
        <div key={order.id} className="lazy-row group relative rounded-lg border border-fg/10 bg-fg/5 p-5 transition-colors hover:bg-fg/[0.08]">
          <div className="mb-4 flex flex-col justify-between gap-4 border-b border-fg/5 pb-4 sm:flex-row sm:items-center">
            <div className="flex items-center gap-5">
              <div className="shrink-0 rounded-md bg-fg/[0.06] p-3 transition-transform">
                <ShoppingCart className="h-5 w-5 text-fg-2" />
              </div>
              <div>
                <p className="text-lg font-medium leading-tight text-fg">Order {index + 1}</p>
                <div className="mt-1 flex items-center gap-3">
                  <span className={cn("rounded px-2 py-0.5 text-xs font-medium bg-fg/[0.04]", order.status === "PAID" ? "text-accent" : "text-yolk")}>
                    {order.status}
                  </span>
                  <div className="flex items-center gap-1.5 text-xs font-medium text-fg/60">
                    <Calendar className="h-3 w-3" />
                    {new Date(order.orderDate || order.createdAt).toLocaleDateString()}
                  </div>
                </div>
              </div>
            </div>
            <div className="shrink-0 sm:text-right">
              <p className="text-xl font-medium text-fg">{formatCurrency(order.totalAmount, currency)}</p>
              {Number(order.discountAmount) > 0 ? (
                <p className="flex items-center justify-end gap-1 text-xs font-medium text-fg">
                  <Tag className="h-3 w-3" />-{formatCurrency(order.discountAmount, currency)} Off
                </p>
              ) : null}
            </div>
          </div>

          <div className="space-y-2">
            {order.items.map((item, idx) => (
              <div key={idx} className="flex items-center justify-between text-[11px] font-medium">
                <span className="max-w-[70%] truncate text-fg/60">
                  {item.description} <span className="font-normal text-fg/60">x{item.quantity}</span>
                </span>
                <span className="shrink-0 text-fg">{formatCurrency(item.totalPrice, currency)}</span>
              </div>
            ))}
          </div>
        </div>
      ))}
    </>
  );
}

function SupplierEntries({ entries, currency }: { entries: SupplierEntryView[]; currency: string }) {
  if (entries.length === 0) return <Empty text="No transactions recorded yet." />;
  return (
    <>
      {entries.map((tx) => (
        <div
          key={tx.id}
          className="lazy-row group relative flex flex-col justify-between gap-4 rounded-lg border border-fg/10 bg-fg/5 p-5 transition-colors hover:bg-fg/[0.08] sm:flex-row sm:items-center"
        >
          <div className="flex items-center gap-5">
            <div className={cn("shrink-0 rounded-md p-3 transition-transform", tx.type === "Inventory" ? "bg-fg/[0.04]" : "bg-fg/[0.06]")}>
              {tx.type === "Inventory" ? <ShoppingBag className="h-5 w-5 text-fg-3" /> : <Receipt className="h-5 w-5 text-fg-2" />}
            </div>
            <div>
              <p className="text-lg font-medium leading-tight text-fg">{tx.name}</p>
              <div className="mt-1 flex items-center gap-3">
                <span
                  className={cn(
                    "rounded px-2 py-0.5 text-xs font-medium",
                    tx.type === "Inventory" ? "bg-fg/[0.04] text-accent" : "bg-fg/[0.06] text-fg-2",
                  )}
                >
                  {tx.type}
                </span>
                <div className="flex items-center gap-1.5 text-xs font-medium text-fg/60">
                  <Calendar className="h-3 w-3" />
                  {new Date(tx.date).toLocaleDateString()}
                </div>
              </div>
              <p className="mt-2 text-xs font-medium text-fg/40">{entryDetails(tx, currency)}</p>
            </div>
          </div>
          <div className="border-t border-fg/5 pt-3 sm:border-t-0 sm:pt-0 sm:text-right">
            <p className="text-xl font-medium text-fg">{formatCurrency(tx.amount, currency)}</p>
            <p className="text-xs font-medium text-fg/60">Amount paid/cost</p>
          </div>
        </div>
      ))}
    </>
  );
}

// Port of poultry-pms src/app/dashboard/sales (page.tsx, SalesActions.tsx):
// sales figures, the 50 newest orders with their actions, and top customers.
//
// Not here: the narrow-screen card list (the desktop window always shows the
// table) and `?quick=sell` from the dashboard's quick actions (P5).

import { useCallback, useEffect, useState } from "react";
import type { FormEvent } from "react";
import { Banknote, BarChart3, CheckCircle2, Clock, CreditCard, FileDown, Loader2, MessageCircle, Plus, ShoppingCart, TrendingUp, Users, XCircle } from "lucide-react";
import type { OrderView } from "../bindings/OrderView";
import type { SalesPageView } from "../bindings/SalesPageView";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
import { buildInvoicePdf, buildWhatsAppInvoiceUrl, invoiceFileName } from "../lib/invoice";
import { toLocalDateTimeInputValue } from "../lib/ledger-allocation";
import { Button, Dialog, FormActions, FormSummary, FormSummaryRow, Input } from "../components/ui";
import { useToast } from "../components/toast";
import { WorkerStamp } from "./flock-ui";
import { SalesForm } from "./SalesForm";

export function orderTypeLabels(order: Pick<OrderView, "items">) {
  const labels: string[] = [];
  if (order.items.some((item) => item.inventoryId)) labels.push("Eggs");
  if (order.items.some((item) => item.livestockId)) labels.push("Birds");
  return labels.length ? labels : ["Custom"];
}

const headerLink =
  "flex items-center gap-2 rounded-md border border-fg/10 bg-fg/[0.04] px-4 py-2 text-[11px] font-medium text-fg-2 transition-colors hover:bg-fg/10 hover:text-fg";

const DAY = 1000 * 60 * 60 * 24;

/** The page's figures, worked out from the 50 newest orders as on the web. */
export function salesFigures(orders: OrderView[], now = new Date()) {
  const total = (order: OrderView) => Number(order.totalAmount);
  const date = (order: OrderView) => new Date(order.orderDate);
  const sum = (list: OrderView[]) => list.reduce((acc, order) => acc + total(order), 0);

  const totalRevenue = orders.reduce((acc, order) => acc + (Number(order.subtotalAmount) || total(order)), 0);
  const dates = orders.map((order) => date(order).getTime()).filter(Boolean);
  const daySpan = dates.length > 1 ? Math.max(1, Math.ceil((Math.max(...dates) - Math.min(...dates)) / DAY)) : 30;

  const thisMonthStart = new Date(now.getFullYear(), now.getMonth(), 1);
  const lastMonthStart = new Date(now.getFullYear(), now.getMonth() - 1, 1);
  const thisMonth = sum(orders.filter((order) => date(order) >= thisMonthStart));
  const lastMonth = sum(orders.filter((order) => date(order) >= lastMonthStart && date(order) < thisMonthStart));

  const byCustomer: Record<string, number> = {};
  for (const order of orders) {
    if (order.customerId) byCustomer[order.customerId] = (byCustomer[order.customerId] ?? 0) + total(order);
  }
  return {
    totalRevenue,
    netRevenue: sum(orders),
    pending: orders.filter((order) => order.status === "PENDING").length,
    avgDaily: totalRevenue / daySpan,
    thisMonth,
    /** Percent against last month; null when last month had no sales. */
    monthChange: lastMonth > 0 ? ((thisMonth - lastMonth) / lastMonth) * 100 : null,
    byCustomer,
  };
}

export default function SalesPage({
  canEdit,
  canViewCustomers,
  currency,
  sellFlockId,
  openSellOnLoad = false,
  onChanged,
  onOpenCustomers,
  onOpenAnalytics,
}: {
  canEdit: boolean;
  canViewCustomers: boolean;
  currency: string;
  /** Opened from a flock's "Quick sell": the form starts on that flock. */
  sellFlockId?: string | null;
  /** The dashboard's "Record a sale". */
  openSellOnLoad?: boolean;
  /** Stock, flocks, customers and the ledger change with a sale. */
  onChanged: () => void;
  onOpenCustomers: () => void;
  onOpenAnalytics: () => void;
}) {
  const toast = useToast();
  const [data, setData] = useState<SalesPageView | null>(null);
  const [isOpen, setIsOpen] = useState(Boolean(sellFlockId) || (openSellOnLoad && canEdit));

  const refresh = useCallback(async () => {
    try {
      setData(await api.salesData());
    } catch (err) {
      toast.error(errorMessage(err) || "Sales could not be loaded.");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const changed = () => {
    void refresh();
    onChanged();
  };

  if (!data) return <div className="mx-auto max-w-[1600px] px-6 py-10 text-sm text-fg-3">Loading sales…</div>;

  const money = (value: number) => formatCurrency(value, currency);
  const { orders, orderCount } = data;
  const f = salesFigures(orders);
  const topCustomers = data.customers
    .filter((customer) => f.byCustomer[customer.id])
    .sort((a, b) => f.byCustomer[b.id] - f.byCustomer[a.id])
    .slice(0, 5);

  // Ordered by what a farm owner checks first: this month, what needs action, then the long view.
  const stats = [
    {
      name: "This month",
      value: money(f.thisMonth),
      note:
        f.monthChange === null
          ? "No sales last month to compare"
          : `${f.monthChange >= 0 ? "+" : ""}${f.monthChange.toFixed(1)}% vs last month`,
      tone: f.monthChange === null ? "text-fg/60" : f.monthChange >= 0 ? "text-accent" : "text-neg",
      Icon: Banknote,
    },
    {
      name: "Pending orders",
      value: f.pending,
      note: f.pending === 1 ? "Needs payment or completion" : "Need payment or completion",
      tone: f.pending > 0 ? "text-yolk" : "text-fg/60",
      Icon: Clock,
    },
    {
      name: "Total revenue",
      value: money(f.totalRevenue),
      note: `${money(f.netRevenue)} net after discounts`,
      tone: "text-fg/60",
      Icon: ShoppingCart,
    },
    {
      name: "Avg daily revenue",
      value: money(f.avgDaily),
      note: `Across ${orders.length} ${orders.length === 1 ? "order" : "orders"}`,
      tone: "text-fg/60",
      Icon: TrendingUp,
    },
  ];

  return (
    <div className="relative mx-auto max-w-[1600px] space-y-7 px-6 py-10">
      <div className="flex flex-col items-start justify-between gap-3 md:flex-row md:items-center">
        <div>
          <h1 className="text-3xl font-semibold leading-tight text-fg">Sales</h1>
          <p className="mt-2 text-sm text-fg-2">Orders, payments and what customers still owe</p>
        </div>
        <div className="flex items-center gap-2">
          <button type="button" onClick={onOpenAnalytics} className={headerLink}>
            <BarChart3 className="h-4 w-4" />
            Sales analytics
          </button>
          {canViewCustomers ? (
            <button type="button" onClick={onOpenCustomers} className={headerLink}>
              <Users className="h-4 w-4" />
              Customers
            </button>
          ) : null}
          {canEdit ? (
            <Button variant="accent" onClick={() => setIsOpen(true)}>
              <Plus className="h-4 w-4" strokeWidth={1.75} />
              Record a sale
            </Button>
          ) : null}
        </div>
      </div>

      <div className="grid grid-cols-2 gap-6 lg:grid-cols-4">
        {stats.map(({ name, value, note, tone, Icon }) => (
          <div key={name} className="rounded-xl border border-fg/5 bg-fg/[0.04] p-6">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <p className="mb-1 break-words text-xs font-medium text-fg/70">{name}</p>
                <p className="break-words text-2xl font-medium tracking-tight text-fg">{value}</p>
                <p className={cn("mt-1 break-words text-xs font-medium", tone)}>{note}</p>
              </div>
              <div className="shrink-0 rounded-md border border-fg/10 bg-fg/[0.04] p-3">
                <Icon className="h-6 w-6 text-fg-2" />
              </div>
            </div>
          </div>
        ))}
      </div>

      <div className="grid grid-cols-1 gap-7 lg:grid-cols-3">
        <div className="overflow-hidden rounded-[2.5rem] border border-fg/10 bg-fg/10 lg:col-span-2">
          <div className="flex items-center justify-between border-b border-fg/5 p-8">
            <h3 className="flex items-center gap-2 text-xl font-medium tracking-normal text-fg">
              <Clock className="h-5 w-5 text-fg-3" /> Recent orders
            </h3>
            <span className="rounded-full border border-fg/[0.08] bg-fg/[0.04] px-2 py-1 text-xs font-medium text-fg">
              {orderCount} TOTAL
            </span>
          </div>
          <div className="custom-scrollbar overflow-x-auto">
            <table className="w-full text-left">
              <thead>
                <tr className="bg-fg/10">
                  {["Order", "Type", "Customer", "Amount", "Status"].map((heading) => (
                    <th key={heading} scope="col" className="px-7 py-4 text-xs font-semibold text-fg/70">
                      {heading}
                    </th>
                  ))}
                  <th scope="col" className="px-7 py-4 text-right text-xs font-semibold text-fg/70">
                    Action
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-fg/5">
                {orders.map((order, index) => (
                  <tr key={order.id} className="transition-colors hover:bg-fg/5">
                    <td className="whitespace-nowrap px-7 py-5 text-sm font-medium tabular-nums text-fg">Order {orderCount - index}</td>
                    <td className="px-7 py-5">
                      <div className="flex flex-wrap gap-1">
                        {orderTypeLabels(order).map((label) => (
                          <span
                            key={label}
                            className={cn(
                              "rounded-full border px-2 py-0.5 text-xs font-medium",
                              label === "Eggs"
                                ? "border-fg/[0.08] bg-fg/[0.04] text-yolk"
                                : label === "Birds"
                                  ? "border-fg/[0.08] bg-fg/[0.06] text-fg-2"
                                  : "border-fg/10 bg-fg/10 text-fg/60",
                            )}
                          >
                            {label}
                          </span>
                        ))}
                      </div>
                    </td>
                    <td className="px-7 py-5">
                      <div className="flex flex-col text-xs font-medium">
                        <span className="text-fg/90">{order.customer?.name || "Walk-in Customer"}</span>
                        <span className="mt-0.5 text-fg/70">{order.customer?.phone || "No Phone"}</span>
                      </div>
                    </td>
                    <td className="whitespace-nowrap px-7 py-5 text-sm font-medium text-fg">{money(Number(order.totalAmount))}</td>
                    <td className="px-7 py-5">
                      <span
                        className={cn(
                          "rounded-full border border-fg/[0.08] bg-fg/[0.04] px-2 py-1 text-xs font-medium",
                          order.status === "COMPLETED" || order.status === "PAID"
                            ? "text-accent"
                            : order.status === "PENDING"
                              ? "text-yolk"
                              : "text-neg",
                        )}
                      >
                        {order.status}
                      </span>
                    </td>
                    <td className="px-7 py-5">
                      <div className="flex items-center justify-end gap-2">
                        <WorkerStamp user={order.user} />
                        <SalesRowActions
                          order={order}
                          currency={currency}
                          eggsPerCrate={data.eggsPerCrate}
                          canEdit={canEdit}
                          canRecordPayment={data.canRecordPayment}
                          onChanged={changed}
                        />
                      </div>
                    </td>
                  </tr>
                ))}
                {orders.length === 0 ? (
                  <tr>
                    <td colSpan={6} className="py-16 text-center font-medium tracking-normal text-fg/70">
                      No sales records found.
                    </td>
                  </tr>
                ) : null}
              </tbody>
            </table>
          </div>
        </div>

        <aside className="self-start rounded-xl border border-fg/10 bg-fg/10 lg:sticky lg:top-6">
          <div className="flex items-center justify-between p-6 pb-3">
            <h3 className="text-lg font-semibold text-fg/80">Top customers</h3>
            <Users className="h-5 w-5 text-fg/20" />
          </div>
          <div className="space-y-3 p-6 pt-3">
            {topCustomers.length === 0 ? (
              <p className="py-4 text-center text-xs text-fg/40">No customer sales yet.</p>
            ) : (
              topCustomers.map((customer, index) => (
                <div key={customer.id} className="flex items-center justify-between gap-3 rounded-md border border-fg/5 bg-fg/[0.04] p-2">
                  <div className="flex min-w-0 items-center gap-2">
                    <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-fg/10 bg-fg/10 text-xs font-medium text-fg/70">
                      {index + 1}
                    </div>
                    <span className="truncate text-xs font-medium text-fg/90">{customer.name}</span>
                  </div>
                  <span className="shrink-0 text-xs font-medium text-fg">{money(f.byCustomer[customer.id])}</span>
                </div>
              ))
            )}
            {canViewCustomers ? (
              <button
                type="button"
                onClick={onOpenCustomers}
                className="mt-2 block w-full rounded-md border border-fg/10 bg-fg/10 py-2 text-center text-xs font-medium text-fg/70 transition-colors hover:bg-fg/20 hover:text-fg"
              >
                View all customers
              </button>
            ) : null}
          </div>
        </aside>
      </div>

      {canEdit || sellFlockId ? (
        <Dialog isOpen={isOpen} onOpenChange={setIsOpen} title="Record a sale" size="2xl">
          <SalesForm
            data={data}
            currency={currency}
            sellFlockId={sellFlockId}
            onSaved={() => {
              setIsOpen(false);
              changed();
            }}
            onCustomerAdded={changed}
          />
        </Dialog>
      ) : null}
    </div>
  );
}

const ROW_BUTTON =
  "flex min-h-[44px] min-w-[44px] items-center justify-center rounded-md border border-transparent p-2.5 transition-colors hover:border-fg/[0.08] hover:bg-fg/[0.06] disabled:cursor-not-allowed disabled:opacity-50";

type Busy = "invoice" | "whatsapp" | "completed" | "cancelled" | "payment";

/** `SalesRowActions`: invoice, WhatsApp, record payment, complete and cancel. */
function SalesRowActions({
  order,
  currency,
  eggsPerCrate,
  canEdit,
  canRecordPayment,
  onChanged,
}: {
  order: OrderView;
  currency: string;
  eggsPerCrate: number;
  canEdit: boolean;
  canRecordPayment: boolean;
  onChanged: () => void;
}) {
  const toast = useToast();
  const [busy, setBusy] = useState<Busy | null>(null);
  const [isPaymentOpen, setIsPaymentOpen] = useState(false);
  const [paymentAmount, setPaymentAmount] = useState("");
  const [paymentDate, setPaymentDate] = useState("");

  const run = async (action: Busy, work: () => Promise<void>, failed: string) => {
    if (busy) return;
    setBusy(action);
    try {
      await work();
    } catch (err) {
      toast.error(errorMessage(err) || failed);
    } finally {
      setBusy(null);
    }
  };

  const saveInvoice = async () => api.downloadSave(invoiceFileName(order), await buildInvoicePdf(order, eggsPerCrate, currency));

  const download = () =>
    run(
      "invoice",
      async () => {
        const path = await saveInvoice();
        toast.success(`Invoice downloaded: ${path}`);
      },
      "Unexpected error generating PDF",
    );

  const shareWhatsApp = () =>
    run(
      "whatsapp",
      async () => {
        await saveInvoice();
        await api.whatsappOpen(buildWhatsAppInvoiceUrl(order, currency));
        toast.success("Invoice downloaded. WhatsApp Web is opening.");
      },
      "Failed to prepare WhatsApp invoice",
    );

  const setStatus = (status: "COMPLETED" | "CANCELLED") =>
    run(
      status === "COMPLETED" ? "completed" : "cancelled",
      async () => {
        await api.orderStatus(order.id, status);
        toast.success(`Order ${status.toLowerCase()} successfully`);
        onChanged();
      },
      "Failed to update order status",
    );

  const recordPayment = (event: FormEvent) => {
    event.preventDefault();
    void run(
      "payment",
      async () => {
        await api.paymentRecord({ customerId: order.customerId ?? "", orderId: order.id, amount: paymentAmount || "0", paymentDate });
        toast.success("Payment recorded");
        setIsPaymentOpen(false);
        onChanged();
      },
      "The payment could not be saved. Try again.",
    );
  };

  const icon = (action: Busy, Icon: typeof FileDown) =>
    busy === action ? <Loader2 className="h-4 w-4 animate-spin" /> : <Icon className="h-4 w-4" />;

  return (
    <div className="flex items-center justify-end gap-2 px-2">
      <button type="button" onClick={download} disabled={busy !== null} aria-label="Download invoice" title="Download invoice" className={cn(ROW_BUTTON, "text-fg-2")}>
        {icon("invoice", FileDown)}
      </button>
      <button
        type="button"
        onClick={shareWhatsApp}
        disabled={busy !== null}
        aria-label="Download and share to WhatsApp web"
        title="Download and share to WhatsApp web"
        className={cn(ROW_BUTTON, "text-fg")}
      >
        {icon("whatsapp", MessageCircle)}
      </button>

      {canEdit ? (
        <>
          {canRecordPayment && order.customerId && order.status === "PENDING" ? (
            <button
              type="button"
              aria-label="Record payment"
              title="Record payment"
              disabled={busy !== null}
              onClick={() => {
                // As on the web, starts at the sale's full total.
                setPaymentAmount(String(Number(order.totalAmount)));
                setPaymentDate(toLocalDateTimeInputValue());
                setIsPaymentOpen(true);
              }}
              className={cn(ROW_BUTTON, "text-fg")}
            >
              <CreditCard className="h-4 w-4" />
            </button>
          ) : null}
          {order.status === "PENDING" || order.status === "PAID" ? (
            <button
              type="button"
              onClick={() => setStatus("COMPLETED")}
              disabled={busy !== null}
              aria-label="Mark as completed"
              title="Mark as completed"
              className={cn(ROW_BUTTON, "text-fg")}
            >
              {icon("completed", CheckCircle2)}
            </button>
          ) : null}
          {order.status === "PENDING" ? (
            <button
              type="button"
              onClick={() => setStatus("CANCELLED")}
              disabled={busy !== null}
              aria-label="Cancel order"
              title="Cancel order"
              className={cn(ROW_BUTTON, "text-neg")}
            >
              {icon("cancelled", XCircle)}
            </button>
          ) : null}
        </>
      ) : null}

      <Dialog isOpen={isPaymentOpen} onOpenChange={setIsPaymentOpen} busy={busy === "payment"} title="Record payment">
        <form onSubmit={recordPayment} className="space-y-6">
          <FormSummary>
            <FormSummaryRow label="This sale" value={formatCurrency(Number(order.totalAmount), currency)} />
            <FormSummaryRow
              label="Customer owes in total"
              value={formatCurrency(Number(order.customer?.balanceOwed || 0), currency)}
              strong
            />
          </FormSummary>
          <Input
            label="Amount paid"
            type="number"
            step="0.01"
            min="0"
            unit={currency}
            value={paymentAmount}
            onChange={(event) => setPaymentAmount(event.target.value)}
            required
          />
          <Input
            label="Date and time paid"
            type="datetime-local"
            value={paymentDate}
            onChange={(event) => setPaymentDate(event.target.value)}
            required
          />
          <FormActions>
            <Button variant="outline" onClick={() => setIsPaymentOpen(false)} disabled={busy === "payment"}>
              Cancel
            </Button>
            <Button type="submit" variant="accent" isLoading={busy === "payment"} loadingText="Saving">
              Record payment
            </Button>
          </FormActions>
        </form>
      </Dialog>
    </div>
  );
}

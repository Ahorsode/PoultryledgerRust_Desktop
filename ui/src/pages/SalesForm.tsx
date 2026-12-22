// Port of poultry-pms src/app/dashboard/sales/SalesForm.tsx and
// QuickAddCustomerButton.tsx: "Record a sale" in two steps, what was sold and
// how it was paid. The sums here are for the screen; Rust prices and checks
// the sale again when it is saved.

import { useEffect, useState } from "react";
import { Banknote, ChevronLeft, ChevronRight, Lock, Plus, ShoppingCart, Trash2, UserPlus } from "lucide-react";
import type { SaleCustomerView } from "../bindings/SaleCustomerView";
import type { SaleEggItemView } from "../bindings/SaleEggItemView";
import type { SalesPageView } from "../bindings/SalesPageView";
import { api, errorMessage } from "../lib/commands";
import { formatCurrency } from "../lib/format";
import { toLocalDateTimeInputValue } from "../lib/ledger-allocation";
import {
  SALE_PAYMENT_METHOD_OPTIONS,
  computeItemGiveawayDiscount,
  computeLineDiscount,
  cratesInEggs,
  defaultEggInventoryRow,
  eggSizeLabelFromRow,
  formatEggStockCrateLabel,
  isUnsortedEggInventory,
  saleQuantityWithGiveaway,
  toMoney,
  validateSalePaymentFields,
  type EggAllocationMode,
  type LineDiscountType,
  type SalePaymentMethod,
} from "../lib/sales";
import {
  Button,
  Dialog,
  FormActions,
  FormNote,
  FormRow,
  FormSection,
  FormSteps,
  FormSummary,
  FormSummaryRow,
  Input,
  OptionCards,
  SearchSelect,
  Segmented,
  fieldStyles,
} from "../components/ui";
import { useToast } from "../components/toast";

type ProductType = "inventory" | "livestock" | "custom";

const SALE_STEPS = [
  { id: "items", label: "What was sold" },
  { id: "payment", label: "Payment" },
];

/** What a number box holds: a number, or nothing. */
type NumberText = number | "";
const typed = (value: string): NumberText => (value === "" ? "" : Number(value));

type SaleItemState = {
  productType: ProductType;
  productId: string;
  description: string;
  quantity: NumberText;
  unitPrice: NumberText;
  eggAllocationMode?: EggAllocationMode;
  eggBatchId?: string;
  lineDiscountAmount?: NumberText;
  lineDiscountType?: LineDiscountType;
};

type Flock = { id: string; batchName: string; currentCount: number; basePrice: number };

function eggPrice(item: SaleEggItemView | null | undefined) {
  return Number(item?.sellingPrice ?? 0);
}

function initialItem(flocks: Flock[], eggs: SaleEggItemView[], sellFlockId?: string | null): SaleItemState {
  const flock = sellFlockId ? flocks.find((item) => item.id === sellFlockId) : null;
  const fromFlock = (entry: Flock): SaleItemState => ({
    productType: "livestock",
    productId: entry.id,
    description: entry.batchName || "Livestock Sale",
    quantity: 1,
    unitPrice: entry.basePrice,
  });
  if (flock) return fromFlock(flock);
  if (eggs.length > 0) {
    const entry = defaultEggInventoryRow(eggs);
    return {
      productType: "inventory",
      productId: entry?.id ?? "",
      description: entry?.itemName || "Eggs",
      quantity: 1,
      unitPrice: eggPrice(entry),
      eggAllocationMode: "fifo",
      lineDiscountAmount: 0,
      lineDiscountType: "flat",
    };
  }
  if (flocks.length === 1) return fromFlock(flocks[0]);
  return { productType: "inventory", productId: "", description: "", quantity: 1, unitPrice: 0 };
}

/** What a line becomes when its kind changes, or when it is added. */
function autoSelectedProduct(productType: ProductType, eggs: SaleEggItemView[], flocks: Flock[]): Partial<SaleItemState> {
  if (productType === "custom") return { productId: "", description: "Custom sale item", unitPrice: 0 };
  if (productType === "inventory") {
    const entry = defaultEggInventoryRow(eggs);
    return {
      // With several sizes the person picks one.
      productId: eggs.length > 1 ? "" : (entry?.id ?? ""),
      description: entry?.itemName || "Eggs",
      unitPrice: eggPrice(entry),
      eggAllocationMode: "fifo",
      eggBatchId: undefined,
    };
  }
  if (flocks.length !== 1) return { productId: "", description: "", unitPrice: 0 };
  return {
    productId: flocks[0].id,
    description: flocks[0].batchName || "Livestock Sale",
    unitPrice: flocks[0].basePrice,
  };
}

export function SalesForm({
  data,
  currency,
  sellFlockId,
  onSaved,
  onCustomerAdded,
}: {
  data: SalesPageView;
  currency: string;
  /** Opened from a flock's "Quick sell". */
  sellFlockId?: string | null;
  onSaved: () => void;
  onCustomerAdded: () => void;
}) {
  const toast = useToast();
  const money = (value: number) => formatCurrency(value, currency);
  const { eggItems, eggStock, eggsByCategory, eggsPerCrate, canOverridePrice, allowWorkerDiscounts } = data;
  const defaultDiscountType = data.defaultDiscountType as LineDiscountType;
  const flocks: Flock[] = data.flocks.map((f) => ({ ...f, basePrice: Number(f.basePrice) }));

  const [items, setItems] = useState<SaleItemState[]>(() => [initialItem(flocks, eggItems, sellFlockId)]);
  const [sizePickerIndex, setSizePickerIndex] = useState<number | null>(null);
  const [customers, setCustomers] = useState<SaleCustomerView[]>(data.customers);
  const [discountValue, setDiscountValue] = useState<NumberText>(0);
  const [discountType, setDiscountType] = useState<"flat" | "percent">("flat");
  const [cashReceived, setCashReceived] = useState<NumberText>("");
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [customerId, setCustomerId] = useState("");
  const [saleDate, setSaleDate] = useState(() => toLocalDateTimeInputValue());
  const [step, setStep] = useState<1 | 2>(1);
  const [paymentMethod, setPaymentMethod] = useState<SalePaymentMethod>("CASH");
  const [paymentReference, setPaymentReference] = useState("");
  const [paymentAccountName, setPaymentAccountName] = useState("");
  const [askCompletion, setAskCompletion] = useState(false);

  const isWalkIn = customerId === "";
  const isCreditSale = paymentMethod === "CREDIT";
  const showBatchToggle = data.allowBatchOverride || canOverridePrice;
  const showDiscounts = canOverridePrice || allowWorkerDiscounts;

  const eggRow = (item: SaleItemState) => eggItems.find((entry) => entry.id === item.productId);
  const flockRow = (item: SaleItemState) => flocks.find((entry) => entry.id === item.productId);
  const discountKind = (item: SaleItemState): LineDiscountType =>
    canOverridePrice ? (item.lineDiscountType ?? "flat") : defaultDiscountType;

  /** The farm's own price: per crate, or per bird. */
  const basePriceOf = (item: SaleItemState) => {
    if (item.productType === "inventory") return eggPrice(eggRow(item));
    if (item.productType === "livestock") return flockRow(item)?.basePrice ?? 0;
    return Number(item.unitPrice || 0);
  };
  const isLocked = (item: SaleItemState) =>
    !canOverridePrice && item.productType !== "custom" && basePriceOf(item) > 0;
  const priceOf = (item: SaleItemState) => {
    const base = basePriceOf(item);
    if (canOverridePrice) return Number(item.unitPrice || base || 0);
    return base > 0 ? base : Number(item.unitPrice || 0);
  };
  const subtotalOf = (item: SaleItemState) => Number(item.quantity || 0) * priceOf(item);
  const giveawayOf = (item: SaleItemState) =>
    showDiscounts && discountKind(item) === "item" ? Math.max(0, Number(item.lineDiscountAmount || 0)) : 0;
  const discountOf = (item: SaleItemState) => {
    const kind = discountKind(item);
    // Free crates come on top; they do not lower what is billed.
    if (kind === "item") return 0;
    return computeLineDiscount(subtotalOf(item), Number(item.lineDiscountAmount || 0), kind);
  };
  const totalOf = (item: SaleItemState) => toMoney(Math.max(subtotalOf(item) - discountOf(item), 0));

  const eggsAvailable = (item: SaleItemState) => {
    if (item.eggAllocationMode === "batch") {
      return eggStock.batches.find((row) => row.batchId === item.eggBatchId)?.eggsRemaining ?? 0;
    }
    const selected = eggRow(item);
    if (isUnsortedEggInventory(selected)) return eggStock.totalEggs;
    return (selected?.categoryId ? eggsByCategory[selected.categoryId] : undefined) ?? eggStock.totalEggs;
  };

  const updateItem = (index: number, patch: Partial<SaleItemState>) =>
    setItems((current) => current.map((item, i) => (i === index ? { ...item, ...patch } : item)));

  const selectFlock = (index: number, productId: string) => {
    const selected = flocks.find((entry) => entry.id === productId);
    updateItem(index, { productId, description: selected?.batchName || "", unitPrice: selected?.basePrice ?? 0 });
  };

  const addItem = () => {
    const eggLine = autoSelectedProduct("inventory", eggItems, flocks);
    setItems((current) => [
      ...current,
      eggLine.productId
        ? { productType: "inventory", productId: "", description: "", unitPrice: 0, quantity: 1, ...eggLine }
        : initialItem(flocks, eggItems, sellFlockId),
    ]);
  };

  const subtotal = toMoney(items.reduce((sum, item) => sum + totalOf(item), 0));
  const orderDiscount = canOverridePrice
    ? toMoney(discountType === "percent" ? subtotal * (Number(discountValue || 0) / 100) : Number(discountValue || 0))
    : 0;
  const total = toMoney(Math.max(subtotal - orderDiscount, 0));
  const cash = cashReceived === "" ? Number.NaN : Number(cashReceived);
  const cashBalances = Number.isFinite(cash) && Math.abs(toMoney(cash) - total) <= 0.01;
  const outstanding = Math.max(total - (Number.isFinite(cash) ? cash : 0), 0);

  useEffect(() => {
    if (isWalkIn || isCreditSale) setCashReceived(total);
  }, [isWalkIn, isCreditSale, total]);

  const step1Errors = items.flatMap((item) => {
    const errors: string[] = [];
    const quantity = Number(item.quantity || 0);
    if (!item.description.trim()) errors.push("Select a product");
    if (!Number.isInteger(quantity) || quantity <= 0) errors.push("Quantity must be a whole number");
    const giveaway = giveawayOf(item);
    if (giveaway > 0 && !Number.isInteger(giveaway)) errors.push("Giveaway quantity must be a whole number");
    const leaving = saleQuantityWithGiveaway(quantity, giveaway);

    if (item.productType === "inventory") {
      if (eggItems.length === 0) errors.push("No egg products available");
      if (!item.productId) errors.push("Select an egg size");
      if (showBatchToggle && item.eggAllocationMode === "batch" && !item.eggBatchId) {
        errors.push("Select a batch for egg sale");
      }
      const available = eggsAvailable(item);
      if (cratesInEggs(leaving, eggsPerCrate) > available) {
        const who = item.eggAllocationMode === "batch" ? "Selected batch" : item.description || "Eggs";
        errors.push(`${who} only has ${formatEggStockCrateLabel(available, eggsPerCrate)} available`);
      }
    }
    if (item.productType === "livestock") {
      const selected = flockRow(item);
      if (!selected) errors.push("Livestock batch is required");
      else if (leaving > selected.currentCount) {
        errors.push(`${selected.batchName} only has ${selected.currentCount} birds available`);
      }
    }
    if (!canOverridePrice && item.productType === "custom") errors.push("Custom items require manager access");
    if (priceOf(item) <= 0) {
      const base = basePriceOf(item);
      if (item.productType === "inventory" && base <= 0) errors.push("Enter a sale price for this egg item");
      else if (item.productType === "livestock" && base <= 0) {
        errors.push(`${item.description || "Livestock"} needs a configured base sale price before you can sell it`);
      } else errors.push("Unit price must be greater than zero");
    }
    return errors;
  });
  if (!saleDate || Number.isNaN(new Date(saleDate).getTime())) step1Errors.push("Choose a valid sale date and time");

  const cashMismatch = !isCreditSale && !isWalkIn && !canOverridePrice && cashReceived !== "" && !cashBalances;
  const step2Errors = validateSalePaymentFields({ paymentMethod, paymentReference, paymentAccountName, customerId });
  if (canOverridePrice && orderDiscount > subtotal) step2Errors.push("Discount cannot exceed the line subtotal");
  if (cashMismatch && total > 0) step2Errors.push("Cash received must equal the locked sale total");

  const needsCompletionPrompt = isCreditSale || toMoney(outstanding) > 0.01;
  const canSubmit =
    step2Errors.length === 0 &&
    total > 0 &&
    Number.isFinite(cash) &&
    cash >= 0 &&
    (isWalkIn ? cashBalances : isCreditSale || canOverridePrice || cashBalances) &&
    !isSubmitting;

  const submitOrder = async (completeNow?: boolean) => {
    setIsSubmitting(true);
    try {
      await api.orderCreate({
        customerId: customerId || undefined,
        discountAmount: String(orderDiscount),
        totalCashReceived: String(cash),
        orderDate: saleDate,
        paymentMethod,
        paymentReference,
        paymentAccountName,
        completeNow,
        currency,
        items: items.map((item) => {
          const kind = discountKind(item);
          const unitPrice = priceOf(item);
          const giveaway = giveawayOf(item);
          const isEggs = item.productType === "inventory";
          const discount =
            kind === "item" ? toMoney(computeItemGiveawayDiscount(giveaway, unitPrice)) : Number(item.lineDiscountAmount || 0);
          return {
            description: item.description,
            // Paid and free crates leave the stock; only the paid ones are billed.
            quantity: String(saleQuantityWithGiveaway(Number(item.quantity) || 0, giveaway)),
            unitPrice: String(unitPrice),
            inventoryId: isEggs ? item.productId : undefined,
            livestockId: item.productType === "livestock" ? item.productId : undefined,
            eggAllocationMode: isEggs ? (showBatchToggle ? item.eggAllocationMode : "fifo") : undefined,
            eggBatchId: isEggs && item.eggAllocationMode === "batch" ? item.eggBatchId : undefined,
            lineDiscountAmount: showDiscounts ? String(discount) : "0",
            lineDiscountType: showDiscounts ? kind : "flat",
          };
        }),
      });
      toast.success(
        completeNow === false && needsCompletionPrompt ? "Sale saved. Complete it later from the sales list." : "Sale recorded",
      );
      onSaved();
    } catch (err) {
      toast.error(errorMessage(err));
    } finally {
      setIsSubmitting(false);
      setAskCompletion(false);
    }
  };

  const onSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    if (step !== 2 || !canSubmit) return;
    if (needsCompletionPrompt) setAskCompletion(true);
    else void submitOrder();
  };

  return (
    <>
      <form onSubmit={onSubmit} noValidate className="min-w-0 space-y-6">
        <FormSteps steps={SALE_STEPS} current={step - 1} onStepClick={(index) => index === 0 && setStep(1)} />

        {step === 1 ? (
          <>
            <FormSection title="Who and when">
              <FormRow>
                <div className="min-w-0 space-y-2">
                  <SearchSelect
                    label="Customer"
                    value={customerId}
                    onChange={setCustomerId}
                    options={[
                      { value: "", label: "Walk-in customer", description: "Pays the full amount now" },
                      ...customers.map((customer) => ({ value: customer.id, label: customer.name })),
                    ]}
                    searchPlaceholder="Search customers"
                    emptyText="No customer matches"
                  />
                  <QuickAddCustomer
                    onCreated={(customer) => {
                      setCustomers((current) => [...current, customer].sort((a, b) => a.name.localeCompare(b.name)));
                      setCustomerId(customer.id);
                      onCustomerAdded();
                    }}
                  />
                </div>
                <Input
                  label="Date and time of sale"
                  type="datetime-local"
                  required
                  value={saleDate}
                  onChange={(event) => setSaleDate(event.target.value)}
                />
              </FormRow>
            </FormSection>

            <FormSection
              title="What was sold"
              hint={
                canOverridePrice
                  ? "You can change prices and give discounts."
                  : items.some(isLocked)
                    ? "Prices are set by the farm."
                    : undefined
              }
            >
              <ul className="space-y-3">
                {items.map((item, index) => {
                  const base = basePriceOf(item);
                  const price = priceOf(item);
                  const locked = isLocked(item);
                  const isEggs = item.productType === "inventory";
                  const giveaway = giveawayOf(item);
                  const kind = discountKind(item);
                  return (
                    <li key={index} className="min-w-0 space-y-4 rounded-xl border border-fg/[0.08] bg-tile p-4">
                      <div className="flex items-center justify-between gap-3">
                        <p className="text-sm font-semibold text-fg">Item {index + 1}</p>
                        {items.length > 1 ? (
                          <button
                            type="button"
                            aria-label={`Remove item ${index + 1}`}
                            onClick={() => setItems((current) => current.filter((_, i) => i !== index))}
                            className="-my-1 -mr-1 flex h-10 w-10 shrink-0 items-center justify-center rounded-lg text-fg-3 transition-colors duration-150 hover:bg-neg-solid/10 hover:text-neg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
                          >
                            <Trash2 className="h-4 w-4" strokeWidth={1.75} />
                          </button>
                        ) : null}
                      </div>

                      <Segmented<ProductType>
                        label="Selling"
                        value={item.productType}
                        onChange={(productType) =>
                          updateItem(index, { productType, ...autoSelectedProduct(productType, eggItems, flocks) })
                        }
                        options={[
                          { value: "inventory", label: "Eggs" },
                          { value: "livestock", label: "Birds" },
                          ...(canOverridePrice ? [{ value: "custom" as const, label: "Other" }] : []),
                        ]}
                      />

                      {item.productType === "custom" ? (
                        <Input
                          label="What is it"
                          placeholder="e.g. Manure, empty sacks"
                          value={item.description}
                          onChange={(event) => updateItem(index, { description: event.target.value })}
                        />
                      ) : isEggs && eggItems.length === 0 ? (
                        <FormNote tone="warning">No eggs in stock. Record egg collection first.</FormNote>
                      ) : isEggs ? (
                        <>
                          {showBatchToggle ? (
                            <Segmented<EggAllocationMode>
                              label="Take eggs from"
                              value={item.eggAllocationMode === "batch" ? "batch" : "fifo"}
                              onChange={(mode) =>
                                updateItem(
                                  index,
                                  mode === "batch" ? { eggAllocationMode: mode } : { eggAllocationMode: mode, eggBatchId: undefined },
                                )
                              }
                              options={[
                                { value: "fifo", label: "Oldest first" },
                                { value: "batch", label: "One flock" },
                              ]}
                            />
                          ) : null}
                          {showBatchToggle && item.eggAllocationMode === "batch" ? (
                            eggStock.batches.length === 0 ? (
                              <FormNote tone="warning">No layer flock has eggs in stock.</FormNote>
                            ) : (
                              <SearchSelect
                                label="Flock"
                                value={item.eggBatchId ?? ""}
                                onChange={(eggBatchId) => updateItem(index, { eggBatchId })}
                                placeholder="Select a flock"
                                searchPlaceholder="Search flocks"
                                options={eggStock.batches.map((batch) => ({
                                  value: batch.batchId,
                                  label: batch.batchName,
                                  description: `${Math.floor(batch.eggsRemaining / eggsPerCrate)} crates, ${batch.eggsRemaining % eggsPerCrate} eggs left`,
                                }))}
                              />
                            )
                          ) : null}
                          {eggItems.length > 1 ? (
                            <div className="space-y-1.5">
                              <p className={fieldStyles.label}>Egg size</p>
                              <button
                                type="button"
                                aria-label="Egg size"
                                onClick={() => setSizePickerIndex(index)}
                                className={`${fieldStyles.control} flex items-center justify-between gap-3 text-left`}
                              >
                                <span className={item.productId ? "" : "text-fg-3"}>
                                  {item.productId ? eggSizeLabelFromRow(eggRow(item)) : "Select egg size"}
                                </span>
                                <span className="text-sm font-medium text-accent">Choose</span>
                              </button>
                            </div>
                          ) : (
                            <p className={fieldStyles.hint}>
                              {item.description || "Eggs"}: {formatEggStockCrateLabel(eggsAvailable(item), eggsPerCrate)} in stock
                            </p>
                          )}
                        </>
                      ) : flocks.length === 1 ? (
                        <p className={fieldStyles.hint}>{item.description || "Livestock batch"}</p>
                      ) : (
                        <SearchSelect
                          label="Flock"
                          value={item.productId}
                          onChange={(productId) => selectFlock(index, productId)}
                          placeholder="Select a flock"
                          searchPlaceholder="Search flocks"
                          options={flocks.map((entry) => ({
                            value: entry.id,
                            label: entry.batchName,
                            description: `${entry.currentCount} birds`,
                          }))}
                        />
                      )}

                      <FormRow alwaysInline>
                        <Input
                          label={isEggs ? "Crates sold" : "How many"}
                          type="number"
                          min="1"
                          step="1"
                          unit={isEggs ? "crates" : item.productType === "livestock" ? "birds" : undefined}
                          value={item.quantity}
                          onChange={(event) => updateItem(index, { quantity: typed(event.target.value) })}
                        />
                        <Input
                          label={isEggs ? "Price per crate" : "Price for one"}
                          type="number"
                          min="0"
                          step="0.01"
                          unit={locked ? <Lock className="h-4 w-4" aria-label="Price is fixed" /> : currency}
                          value={locked ? price : item.unitPrice}
                          onChange={(event) => updateItem(index, { unitPrice: typed(event.target.value) })}
                          disabled={locked}
                          hint={isEggs && base <= 0 ? "No set price. Enter what you charged." : undefined}
                        />
                      </FormRow>

                      {showDiscounts ? (
                        canOverridePrice ? (
                          <FormRow>
                            <Segmented<LineDiscountType>
                              label="Discount on this item"
                              value={kind}
                              onChange={(value) => updateItem(index, { lineDiscountType: value })}
                              options={[
                                { value: "flat", label: currency },
                                { value: "percent", label: "%" },
                                { value: "item", label: "Free crates" },
                              ]}
                            />
                            <LineDiscountInput
                              label={kind === "item" ? "Free crates on top" : "Discount"}
                              kind={kind}
                              currency={currency}
                              value={item.lineDiscountAmount ?? 0}
                              onChange={(value) => updateItem(index, { lineDiscountAmount: value })}
                            />
                          </FormRow>
                        ) : (
                          <LineDiscountInput
                            label={kind === "item" ? "Free crates on top" : "Discount on this item"}
                            kind={kind}
                            currency={currency}
                            value={item.lineDiscountAmount ?? 0}
                            onChange={(value) => updateItem(index, { lineDiscountAmount: value })}
                          />
                        )
                      ) : null}

                      <FormSummary>
                        {base > 0 && base !== price ? <FormSummaryRow label="Set price" value={money(base)} /> : null}
                        <FormSummaryRow label="Before discount" value={money(subtotalOf(item))} />
                        {giveaway > 0 ? (
                          <FormSummaryRow label="Free on top" value={`${giveaway} ${giveaway === 1 ? "crate" : "crates"}`} />
                        ) : null}
                        <FormSummaryRow label="Item total" value={money(totalOf(item))} strong />
                      </FormSummary>
                    </li>
                  );
                })}
              </ul>

              <Button variant="outline" onClick={addItem} className="w-full">
                <Plus className="h-4 w-4" strokeWidth={1.75} />
                Add another item
              </Button>
            </FormSection>

            {step1Errors.length > 0 ? <FormNote tone="warning">{step1Errors[0]}</FormNote> : null}

            <FormActions
              note={
                <span>
                  Subtotal <span className="font-semibold tabular-nums text-fg">{money(subtotal)}</span>
                </span>
              }
            >
              <Button variant="accent" disabled={step1Errors.length > 0 || subtotal <= 0} onClick={() => setStep(2)}>
                Continue to payment
                <ChevronRight className="h-4 w-4" strokeWidth={1.75} />
              </Button>
            </FormActions>
          </>
        ) : (
          <>
            <FormSection title="Payment">
              <Segmented<SalePaymentMethod>
                label="How did they pay"
                value={paymentMethod}
                onChange={setPaymentMethod}
                options={SALE_PAYMENT_METHOD_OPTIONS}
                hint={isCreditSale ? "They can pay part now, or nothing, and the rest later." : undefined}
              />

              {paymentMethod === "MOBILE_MONEY" ? (
                <FormRow>
                  <Input
                    label="MoMo number"
                    type="tel"
                    value={paymentReference}
                    onChange={(event) => setPaymentReference(event.target.value)}
                    placeholder="e.g. 0241234567"
                  />
                  <Input
                    label="Name on the MoMo account"
                    value={paymentAccountName}
                    onChange={(event) => setPaymentAccountName(event.target.value)}
                    placeholder="e.g. Kofi Mensah"
                  />
                </FormRow>
              ) : paymentMethod === "BANK_TRANSFER" ? (
                <Input
                  label="Bank reference"
                  optional
                  value={paymentReference}
                  onChange={(event) => setPaymentReference(event.target.value)}
                  placeholder="e.g. TRF-20391"
                />
              ) : null}

              {canOverridePrice ? (
                <FormRow>
                  <Segmented<"flat" | "percent">
                    label="Discount on the whole sale"
                    value={discountType}
                    onChange={setDiscountType}
                    options={[
                      { value: "flat", label: currency },
                      { value: "percent", label: "%" },
                    ]}
                  />
                  <Input
                    label="Discount"
                    type="number"
                    min="0"
                    step="0.01"
                    unit={discountType === "percent" ? "%" : currency}
                    value={discountValue}
                    onChange={(event) => setDiscountValue(typed(event.target.value))}
                  />
                </FormRow>
              ) : null}

              <Input
                label="Money received"
                type="number"
                min="0"
                step="0.01"
                leading={<Banknote className="h-5 w-5" strokeWidth={1.5} />}
                unit={currency}
                readOnly={isWalkIn}
                value={cashReceived}
                onChange={(event) => !isWalkIn && setCashReceived(typed(event.target.value))}
                className="text-lg font-semibold"
                error={cashMismatch ? `Enter exactly ${money(total)}, the sale total.` : undefined}
                hint={
                  isCreditSale
                    ? "Part payment is fine for a saved customer."
                    : isWalkIn
                      ? "A walk-in customer pays the full total."
                      : canOverridePrice
                        ? "You can record a different amount. It is noted for review."
                        : cashBalances
                          ? "Matches the total."
                          : "Enter the full total."
                }
              />
            </FormSection>

            <FormSummary>
              <FormSummaryRow label="Subtotal" value={money(subtotal)} />
              {orderDiscount > 0 ? <FormSummaryRow label="Discount" value={`− ${money(orderDiscount)}`} /> : null}
              <FormSummaryRow label="Total" value={money(total)} strong />
              <FormSummaryRow label="Still to pay" value={money(outstanding)} tone={outstanding > 0 ? "negative" : "default"} />
            </FormSummary>

            {step2Errors.length > 0 ? <FormNote tone="warning">{step2Errors[0]}</FormNote> : null}

            <FormActions>
              <Button variant="outline" onClick={() => setStep(1)} disabled={isSubmitting}>
                <ChevronLeft className="h-4 w-4" strokeWidth={1.75} />
                Back
              </Button>
              <Button type="submit" variant="accent" disabled={!canSubmit} isLoading={isSubmitting} loadingText="Saving sale">
                <ShoppingCart className="h-4 w-4" strokeWidth={1.75} />
                Record sale
              </Button>
            </FormActions>
          </>
        )}
      </form>

      <Dialog
        isOpen={askCompletion}
        onOpenChange={(open) => !open && setAskCompletion(false)}
        busy={isSubmitting}
        size="md"
        title="Hand over the goods now?"
        description="This sale is not fully paid. Complete it now to take the stock out, or save it and complete it later from the sales list."
      >
        <FormActions>
          <Button variant="outline" onClick={() => void submitOrder(false)} disabled={isSubmitting}>
            Save for later
          </Button>
          <Button variant="accent" onClick={() => void submitOrder(true)} isLoading={isSubmitting} loadingText="Saving">
            Complete now
          </Button>
        </FormActions>
      </Dialog>

      <Dialog
        isOpen={sizePickerIndex !== null}
        onOpenChange={(open) => !open && setSizePickerIndex(null)}
        title="Choose egg size"
        size="md"
      >
        <OptionCards
          label="Egg size"
          hideLabel
          cols={1}
          value={sizePickerIndex !== null ? items[sizePickerIndex]?.productId : undefined}
          onChange={(id) => {
            const entry = eggItems.find((row) => row.id === id);
            if (!entry || sizePickerIndex === null) return;
            updateItem(sizePickerIndex, {
              productId: entry.id,
              description: entry.itemName || "Eggs",
              unitPrice: eggPrice(entry),
            });
            setSizePickerIndex(null);
          }}
          options={eggItems.map((entry) => ({
            value: entry.id,
            label: eggSizeLabelFromRow(entry),
            aside: `${formatEggStockCrateLabel(Number(entry.stockLevel), eggsPerCrate)} in stock`,
          }))}
        />
      </Dialog>
    </>
  );
}

function LineDiscountInput({
  label,
  kind,
  currency,
  value,
  onChange,
}: {
  label: string;
  kind: LineDiscountType;
  currency: string;
  value: NumberText;
  onChange: (value: NumberText) => void;
}) {
  return (
    <Input
      label={label}
      type="number"
      min="0"
      step={kind === "item" ? "1" : "0.01"}
      unit={kind === "item" ? "crates" : kind === "percent" ? "%" : currency}
      value={value}
      onChange={(event) => onChange(typed(event.target.value))}
    />
  );
}

/** `QuickAddCustomerButton`: a name and phone, saved and picked for this sale. */
function QuickAddCustomer({ onCreated }: { onCreated: (customer: SaleCustomerView) => void }) {
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [saving, setSaving] = useState(false);

  const close = () => {
    setOpen(false);
    setName("");
    setPhone("");
  };

  const save = async (event: React.FormEvent) => {
    event.preventDefault();
    // React sends events up through the sale form this dialog sits in.
    event.stopPropagation();
    if (!name.trim() || saving) return;
    setSaving(true);
    try {
      const input = { name: name.trim(), phone: phone.trim(), email: "", address: "", balanceOwed: "0" };
      const { id } = await api.partnerCreate("CUSTOMER", input);
      toast.success(`${input.name} added`);
      onCreated({ id, name: input.name, phone: input.phone || null });
      close();
    } catch (err) {
      toast.error(errorMessage(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        className="inline-flex min-h-11 shrink-0 items-center gap-1.5 rounded-lg px-1 text-sm font-medium text-accent transition-colors hover:text-accent/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
      >
        <Plus className="h-4 w-4" strokeWidth={1.75} />
        Add a new customer
      </button>
      <Dialog
        isOpen={open}
        onOpenChange={(next) => !next && close()}
        busy={saving}
        size="md"
        title="Add customer"
        description="They are saved to your customers and picked for this sale."
      >
        <div className="space-y-5">
          <Input
            label="Name"
            value={name}
            onChange={(event) => setName(event.target.value)}
            required
            placeholder="e.g. Ama Owusu or Kumasi Cold Store"
          />
          <Input
            label="Phone"
            optional
            type="tel"
            value={phone}
            onChange={(event) => setPhone(event.target.value)}
            placeholder="e.g. 0241234567"
          />
          <FormActions>
            <Button variant="outline" onClick={close} disabled={saving}>
              Cancel
            </Button>
            <Button variant="accent" onClick={save} disabled={!name.trim()} isLoading={saving} loadingText="Saving">
              <UserPlus className="h-4 w-4" strokeWidth={1.75} />
              Save customer
            </Button>
          </FormActions>
        </div>
      </Dialog>
    </>
  );
}

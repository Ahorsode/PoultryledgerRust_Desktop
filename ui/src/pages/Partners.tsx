// Port of poultry-pms src/app/dashboard/sales/customers (page.tsx,
// CustomerActions.tsx), src/app/dashboard/suppliers (page.tsx,
// SupplierActions.tsx) and components/partners (PartnerCard, PartnerForm):
// the people the farm sells to and buys from.
//
// Not here: the back arrow to the dashboard (P5), the plan gates (CRM,
// SUPPLIERS: a local profile has no plan) and the call dialog's "Call now"
// link (a desktop cannot place the call).

import { useState } from "react";
import type { ElementType, FormEvent, ReactNode } from "react";
import { ArrowLeft, AlertCircle, Calendar, ExternalLink, Mail, MapPin, Phone, Star, TrendingUp, Truck, UserPlus, Users } from "lucide-react";
import type { PartnerStatView } from "../bindings/PartnerStatView";
import { api, errorMessage } from "../lib/commands";
import { cn, formatCurrency } from "../lib/format";
import { Button, Dialog, FormActions, FormRow, FormSection, Input, MoreDetails, Textarea } from "../components/ui";
import { useToast } from "../components/toast";

export type PartnerKind = "CUSTOMER" | "SUPPLIER";

const TEXT = {
  CUSTOMER: {
    title: "Customers",
    subtitle: "The people and businesses who buy from you, and what they owe",
    add: "Add customer",
    dialog: "Add a customer",
    section: "Customer",
    nameLabel: "Name or company",
    namePlaceholder: "e.g. Ama Owusu or Kumasi Cold Store",
    addressPlaceholder: "e.g. Shop 12, Adum, Kumasi",
    owedLabel: "They already owe you",
    added: "Customer added",
  },
  SUPPLIER: {
    title: "Suppliers",
    subtitle: "Who you buy feed, stock and services from, and what you owe them",
    add: "Add supplier",
    dialog: "Add a supplier",
    section: "Supplier",
    nameLabel: "Supplier or company name",
    namePlaceholder: "e.g. Agro Feeds Ltd",
    addressPlaceholder: "e.g. Warehouse, Kejetia, Kumasi",
    owedLabel: "You already owe them",
    added: "Supplier added",
  },
} as const;

/** `PartnerForm`: name, phone, email, then the folded address and old balance. */
export function PartnerForm({
  kind,
  currency,
  onClose,
  onSaved,
}: {
  kind: PartnerKind;
  currency: string;
  onClose: () => void;
  onSaved: (id: string) => void;
}) {
  const toast = useToast();
  const t = TEXT[kind];
  const isSupplier = kind === "SUPPLIER";
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [balanceOwed, setBalanceOwed] = useState("");

  async function handleSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    const field = (name: string) => String(form.get(name) ?? "");
    setIsSubmitting(true);
    try {
      const saved = await api.partnerCreate(kind, {
        name: field("name"),
        phone: field("phone"),
        email: field("email"),
        address: field("address"),
        balanceOwed: String(Number(balanceOwed) || 0),
      });
      toast.success(t.added);
      onSaved(saved.id);
      onClose();
    } catch (err) {
      toast.error(errorMessage(err) || "That could not be saved. Try again.");
    } finally {
      setIsSubmitting(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-6">
      <FormSection title={t.section}>
        <Input label={t.nameLabel} name="name" required autoFocus placeholder={t.namePlaceholder} />
        <FormRow>
          <Input label="Phone" optional name="phone" type="tel" inputMode="tel" placeholder="e.g. 0241234567" />
          <Input label="Email" optional name="email" type="email" placeholder="e.g. orders@agrofeeds.com" />
        </FormRow>
      </FormSection>

      <MoreDetails label="Address and money already owed">
        <Textarea label="Address" optional name="address" rows={2} placeholder={t.addressPlaceholder} />
        <Input
          label={t.owedLabel}
          optional
          name="balanceOwed"
          type="number"
          step="0.01"
          min="0"
          unit={currency}
          hint="Any old balance from before you started using Poultry Ledger."
          value={balanceOwed}
          onChange={(e) => {
            const val = e.target.value;
            if (val === "" || Number(val) >= 0) setBalanceOwed(val);
          }}
          placeholder="0.00"
        />
      </MoreDetails>

      <FormActions>
        <Button variant="outline" onClick={onClose} disabled={isSubmitting}>
          Cancel
        </Button>
        <Button type="submit" variant="accent" isLoading={isSubmitting} loadingText="Saving">
          {isSupplier ? "Add supplier" : "Add customer"}
        </Button>
      </FormActions>
    </form>
  );
}

function StatCard({
  icon: Icon,
  iconClass,
  value,
  label,
  valueClass,
  labelClass,
  muted,
}: {
  icon: ElementType;
  iconClass: string;
  value: ReactNode;
  label: string;
  valueClass: string;
  labelClass: string;
  muted?: boolean;
}) {
  return (
    <div
      className={cn(
        "relative overflow-hidden rounded-xl border",
        muted ? "border-fg/[0.08] bg-fg/[0.04]" : "border-fg/10 bg-fg/10",
      )}
    >
      <div className="p-5 pt-8">
        <div className="flex items-center gap-4">
          <div className="rounded-md border border-fg/[0.08] bg-fg/[0.04] p-3">
            <Icon className={cn("h-6 w-6", iconClass)} />
          </div>
          <div>
            <p className={valueClass}>{value}</p>
            <p className={labelClass}>{label}</p>
          </div>
        </div>
      </div>
    </div>
  );
}

export default function PartnersPage({
  kind,
  partners,
  currency,
  canEdit,
  onChanged,
  onOpenStatement,
  onHome,
}: {
  kind: PartnerKind;
  partners: PartnerStatView[];
  currency: string;
  canEdit: boolean;
  onChanged: () => void;
  onOpenStatement: (id: string) => void;
  onHome: () => void;
}) {
  const t = TEXT[kind];
  const isSupplier = kind === "SUPPLIER";
  const [adding, setAdding] = useState(false);

  const totalValue = partners.reduce((sum, c) => sum + Number(c.totalSpent), 0);
  const totalOwed = partners.reduce((sum, c) => sum + Number(c.balanceOwed), 0);
  const vip = partners.filter((c) => Number(c.totalSpent) > 1000).length;

  // The supplier page's numbers are a step larger than the customer page's.
  const big = isSupplier ? "text-3xl" : "text-2xl";
  const small = isSupplier ? "mt-1 text-sm" : "text-xs";

  return (
    <div className="relative mx-auto max-w-[1600px] space-y-7 px-5 py-9">
      <div className="flex flex-col items-start justify-between gap-4 px-2 sm:flex-row sm:items-center">
        <div className="flex items-center gap-4">
          <button
            type="button"
            aria-label="Back to dashboard"
            onClick={onHome}
            className="shrink-0 rounded-full border border-fg/10 bg-fg/5 p-3 transition-colors hover:bg-fg/10"
          >
            <ArrowLeft className="h-6 w-6 text-fg-3" />
          </button>
          <div>
            <h1 className="text-3xl font-semibold leading-tight text-fg">{t.title}</h1>
            <p className="mt-2 text-sm text-fg-2">{t.subtitle}</p>
          </div>
        </div>
        {canEdit ? (
          <Button variant="accent" onClick={() => setAdding(true)}>
            <UserPlus className="h-4 w-4" strokeWidth={1.75} />
            {t.add}
          </Button>
        ) : null}
      </div>

      <div className="grid grid-cols-2 gap-6 lg:grid-cols-4">
        <StatCard
          icon={isSupplier ? Truck : Users}
          iconClass="text-fg-3"
          value={partners.length}
          label={isSupplier ? "Total vendors" : "Total profiles"}
          valueClass={cn(big, "font-medium text-fg")}
          labelClass={cn(small, "font-medium", isSupplier ? "text-fg" : "text-fg/70")}
        />
        <StatCard
          icon={Star}
          iconClass="text-fg-2"
          value={vip}
          label={isSupplier ? "Key suppliers" : "VIP clients"}
          valueClass={cn(big, "font-medium text-fg")}
          labelClass={cn(small, "font-medium", isSupplier ? "text-fg-2" : "text-fg/70")}
        />
        <StatCard
          icon={TrendingUp}
          iconClass="text-fg-2"
          value={formatCurrency(totalValue, currency)}
          label={isSupplier ? "Total purchased" : "Portfolio value"}
          valueClass={cn(big, "font-medium text-fg")}
          labelClass={cn(small, "font-medium", isSupplier ? "text-fg-2" : "text-fg/70")}
        />
        <StatCard
          icon={AlertCircle}
          iconClass="text-neg"
          value={formatCurrency(totalOwed, currency)}
          label="Total outstanding"
          valueClass={cn(big, "font-medium text-neg")}
          labelClass={cn(small, "font-medium text-neg")}
          muted
        />
      </div>

      <div className="grid grid-cols-1 gap-5 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
        {partners.map((p) => (
          <PartnerCard key={p.id} partner={p} kind={kind} currency={currency} onOpenStatement={() => onOpenStatement(p.id)} />
        ))}
        {canEdit ? (
          <button
            type="button"
            onClick={() => setAdding(true)}
            className="flex h-full min-h-[250px] w-full flex-col items-center justify-center rounded-lg border-2 border-dashed border-fg/[0.08] p-9 transition-colors hover:bg-fg/[0.04] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
          >
            <div className="mb-3 flex h-16 w-16 items-center justify-center rounded-[1.5rem] bg-fg/[0.04] transition-colors duration-200">
              <UserPlus className="h-8 w-8 text-fg-3" />
            </div>
            <p className="mb-1 text-sm font-medium tracking-normal text-fg">{t.add}</p>
          </button>
        ) : null}
      </div>

      <Dialog isOpen={adding} onOpenChange={setAdding} title={t.dialog}>
        {adding ? <PartnerForm kind={kind} currency={currency} onClose={() => setAdding(false)} onSaved={onChanged} /> : null}
      </Dialog>
    </div>
  );
}

/** `PartnerCard`: opens the statement; Call and Profile open dialogs. */
export function PartnerCard({
  partner,
  kind,
  currency,
  onOpenStatement,
}: {
  partner: PartnerStatView;
  kind: PartnerKind;
  currency: string;
  onOpenStatement: () => void;
}) {
  const [showCall, setShowCall] = useState(false);
  const [showProfile, setShowProfile] = useState(false);
  const isSupplier = kind === "SUPPLIER";
  const owed = Number(partner.balanceOwed);

  return (
    <>
      <div
        role="link"
        tabIndex={0}
        aria-label={partner.name}
        onClick={onOpenStatement}
        onKeyDown={(e) => {
          if (e.key === "Enter" && e.target === e.currentTarget) onOpenStatement();
        }}
        className="lazy-card group relative cursor-pointer overflow-hidden rounded-xl border border-fg/10 bg-fg/10 transition-colors hover:bg-fg/[0.08] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
      >
        {owed > 0 ? <div className="absolute left-0 top-0 h-1 w-full bg-red-500/50" /> : null}
        <div className="p-5 pt-7">
          <div className="flex flex-col items-center text-center">
            <div
              className={cn(
                "mb-3 flex h-20 w-20 items-center justify-center rounded-lg border border-fg/10 bg-tile text-3xl font-medium transition-colors duration-200",
                isSupplier ? "text-accent" : "text-fg-2",
              )}
            >
              {partner.name.charAt(0)}
            </div>
            <h3 className="mb-1 line-clamp-1 text-xl font-medium tracking-normal text-fg">{partner.name}</h3>

            <div className="mb-5 flex items-center gap-2">
              <span
                className={cn(
                  "rounded-full border border-fg/[0.08] px-3 py-1.5 text-xs font-medium",
                  isSupplier ? "bg-fg/[0.04] text-accent" : "bg-fg/[0.06] text-fg-2",
                )}
              >
                {partner.orderCount} {isSupplier ? "Orders" : "Sales"}
              </span>
              {owed > 0 ? (
                <span className="rounded-full border border-fg/[0.08] bg-fg/[0.04] px-3 py-1.5 text-xs font-medium text-neg">
                  {isSupplier ? "CREDITOR" : "DEBTOR"}
                </span>
              ) : null}
            </div>

            <div className="mb-5 grid w-full grid-cols-2 gap-2">
              <div className="rounded-md border border-fg/5 bg-fg/[0.04] p-3 text-center">
                <p className="mb-1 text-xs font-medium text-fg/60">{isSupplier ? "Total paid" : "Total spent"}</p>
                <p className="text-sm font-medium text-fg">{formatCurrency(partner.totalSpent, currency)}</p>
              </div>
              <div className="rounded-md border border-fg/5 bg-fg/[0.04] p-3 text-center">
                <p className="mb-1 text-xs font-medium text-fg/60">Total owed</p>
                <p className={cn("text-sm font-medium", owed > 0 ? "text-neg" : "text-fg/60")}>{formatCurrency(owed, currency)}</p>
              </div>
            </div>

            <div className="flex w-full gap-2">
              <button
                type="button"
                aria-label="Call"
                onClick={(e) => {
                  e.stopPropagation();
                  setShowCall(true);
                }}
                className="flex-1 rounded-md border border-fg/10 bg-fg/10 py-2 transition-colors hover:bg-fg/15"
              >
                <Phone className={cn("mx-auto h-4 w-4", isSupplier ? "text-accent" : "text-fg-2")} />
              </button>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  setShowProfile(true);
                }}
                className={cn("w-full flex-2 rounded-md py-2 text-xs font-medium text-page transition-transform", isSupplier ? "bg-emerald-500" : "bg-raised")}
              >
                Profile
              </button>
            </div>
          </div>
        </div>
      </div>

      <Dialog isOpen={showCall} onOpenChange={setShowCall} title="Contact number">
        <div className="flex flex-col items-center py-5">
          <div className={cn("mb-4 rounded-full p-5", isSupplier ? "bg-fg/[0.04]" : "bg-fg/[0.06]")}>
            <Phone className={cn("h-10 w-10", isSupplier ? "text-accent" : "text-fg-2")} />
          </div>
          <p className="text-3xl font-medium text-fg">{partner.phone || "No Number Saved"}</p>
          <p className="mt-2 text-xs font-medium text-fg/40">Partner: {partner.name}</p>
        </div>
      </Dialog>

      <Dialog isOpen={showProfile} onOpenChange={setShowProfile} title="Partner profile">
        <div className="space-y-6 py-4">
          <div className="flex items-center gap-5 rounded-lg border border-fg/10 bg-fg/5 p-5">
            <div
              className={cn(
                "flex h-16 w-16 items-center justify-center rounded-lg text-2xl font-medium",
                isSupplier ? "bg-fg/[0.04] text-accent" : "bg-fg/[0.06] text-fg-2",
              )}
            >
              {partner.name.charAt(0)}
            </div>
            <div>
              <h4 className="text-2xl font-medium text-fg">{partner.name}</h4>
              <p className="text-xs font-medium text-fg/40">{isSupplier ? "Supply partner" : "Customer account"}</p>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3">
            <ProfileRow icon={Mail} label="Email address" value={partner.email || "Not Provided"} truncate />
            <ProfileRow icon={MapPin} label="Office/home address" value={partner.address || "Not Provided"} />
            <ProfileRow icon={Calendar} label="Member since" value={new Date(partner.createdAt).toLocaleDateString()} />
          </div>

          <button
            type="button"
            onClick={() => {
              setShowProfile(false);
              onOpenStatement();
            }}
            className="flex w-full items-center justify-center gap-3 rounded-md bg-card py-4 text-xs font-medium text-page transition-colors"
          >
            <ExternalLink className="h-4 w-4" />
            View transaction statement
          </button>
        </div>
      </Dialog>
    </>
  );
}

function ProfileRow({ icon: Icon, label, value, truncate }: { icon: ElementType; label: string; value: string; truncate?: boolean }) {
  return (
    <div className="flex items-center gap-4 rounded-md border border-fg/5 bg-fg/[0.02] p-4">
      <Icon className="h-5 w-5 text-fg/30" />
      <div className={truncate ? "overflow-hidden" : undefined}>
        <p className="text-xs font-medium text-fg/60">{label}</p>
        <p className={cn("font-medium text-fg", truncate && "truncate")}>{value}</p>
      </div>
    </div>
  );
}

// Port of poultry-pms src/app/dashboard/inbox: what the farm needs someone to
// do. Messages from Poultry Ledger, announcements, plan notices and team chat
// come from the server, so those tabs say so until this computer can sync.

import { useState } from "react";
import { ArrowLeft, ArrowRight, ClipboardList, Egg, Inbox, MessagesSquare, Package, Settings, Syringe, Wheat } from "lucide-react";
import type { AlertKind } from "../bindings/AlertKind";
import type { FarmAlert } from "../bindings/FarmAlert";
import { PageState } from "../components/Card";
import { api } from "../lib/commands";
import { cn } from "../lib/format";
import { useLoad } from "../lib/use-load";

export type AlertPage = "eggs" | "feed" | "health" | "inventory";
type Tab = "all" | "alerts" | "messages" | "team";

const TABS: { id: Tab; label: string }[] = [
  { id: "all", label: "All" },
  { id: "alerts", label: "Notifications" },
  { id: "messages", label: "Messages" },
  { id: "team", label: "Team chat" },
];

const KINDS: Record<AlertKind, { icon: typeof Egg; page: AlertPage; action: string }> = {
  EGGS: { icon: Egg, page: "eggs", action: "Log eggs" },
  FEED: { icon: Wheat, page: "feed", action: "Log feeding" },
  VACCINE: { icon: Syringe, page: "health", action: "Open health schedule" },
  MEDICATION: { icon: ClipboardList, page: "health", action: "Open health schedule" },
  LOW_FEED: { icon: Package, page: "inventory", action: "Open inventory" },
};

const STYLES = {
  alert: { card: "border-l-yolk", icon: "text-yolk", dot: "bg-yolk", badge: "bg-yolk/15 text-yolk", label: "Notification" },
  urgent: { card: "border-l-neg", icon: "text-neg", dot: "bg-neg", badge: "bg-neg/15 text-neg", label: "Urgent" },
} as const;

export default function InboxPage({
  canEditReminders,
  onHome,
  onOpen,
  onOpenReminders,
}: {
  canEditReminders: boolean;
  onHome: () => void;
  onOpen: (page: AlertPage) => void;
  onOpenReminders: () => void;
}) {
  const { data, error } = useLoad(api.inbox);
  const [tab, setTab] = useState<Tab>("all");
  const alerts = data?.alerts ?? [];
  const counts: Partial<Record<Tab, number>> = { all: alerts.length, alerts: alerts.length, messages: 0 };

  return (
    <div className="mx-auto max-w-3xl space-y-6 px-5 py-9">
      <div className="flex items-center justify-between gap-4 px-2">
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
            <h1 className="text-3xl font-semibold leading-tight text-fg">Inbox</h1>
            <p className="mt-2 text-sm font-medium text-fg/70">Farm notifications, team chat and messages from Poultry Ledger</p>
          </div>
        </div>
        {canEditReminders ? (
          <button
            type="button"
            onClick={onOpenReminders}
            className="inline-flex shrink-0 items-center gap-2 rounded-md border border-fg/10 bg-fg/5 px-4 py-2.5 text-sm font-medium text-fg/85 transition-colors hover:bg-fg/10"
          >
            <Settings className="h-4 w-4" />
            Reminder settings
          </button>
        ) : null}
      </div>

      <div className="flex items-center justify-between gap-3 px-2">
        <nav aria-label="Inbox sections" className="flex gap-1 rounded-lg border border-fg/10 bg-fg/5 p-1">
          {TABS.map(({ id, label }) => (
            <button
              key={id}
              type="button"
              aria-current={tab === id ? "page" : undefined}
              onClick={() => setTab(id)}
              className={cn(
                "flex items-center gap-1.5 whitespace-nowrap rounded-md px-3 py-1.5 text-sm font-medium transition-colors",
                tab === id ? "bg-accent font-semibold text-accent-fg shadow-sm" : "text-fg-2 hover:text-fg",
              )}
            >
              {label}
              {counts[id] !== undefined ? <span className="tabular-nums opacity-60">{counts[id]}</span> : null}
            </button>
          ))}
        </nav>
        <ul aria-label="Colour key" className="flex gap-x-4 text-xs text-fg/60">
          {Object.values(STYLES).map((style) => (
            <li key={style.label} className="flex items-center gap-1.5">
              <span className={cn("h-2.5 w-2.5 rounded-full", style.dot)} />
              {style.label}
            </li>
          ))}
        </ul>
      </div>

      {tab === "team" ? (
        <Empty Icon={MessagesSquare} title="Team chat needs the server" text="You can message your team in the web app. It will work here once this computer can sync." />
      ) : tab === "messages" ? (
        <Empty Icon={Inbox} title="No messages" text="Messages from the Poultry Ledger team will show up here once this computer can sync." />
      ) : !data ? (
        <PageState error={error} />
      ) : alerts.length === 0 ? (
        <Empty Icon={Inbox} title="You're all caught up" text="Reminders, health tasks and stock alerts will show up here." />
      ) : (
        <ul className="space-y-3">
          {alerts.map((alert) => (
            <AlertCard key={alert.id} alert={alert} onOpen={onOpen} />
          ))}
        </ul>
      )}
    </div>
  );
}

function AlertCard({ alert, onOpen }: { alert: FarmAlert; onOpen: (page: AlertPage) => void }) {
  const style = STYLES[alert.severity === "urgent" ? "urgent" : "alert"];
  const { icon: Icon, page, action } = KINDS[alert.kind];
  return (
    <li className={cn("flex items-start gap-3 rounded-lg border border-l-4 border-fg/[0.08] bg-fg/[0.04] px-4 py-4 text-fg", style.card)}>
      <Icon className={cn("mt-0.5 h-5 w-5 shrink-0", style.icon)} />
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span className={cn("rounded px-1.5 py-0.5 text-[11px] font-medium", style.badge)}>{style.label}</span>
          <p className="font-medium">{alert.title}</p>
        </div>
        <p className="mt-1 break-words text-sm leading-6 text-fg/80">{alert.message}</p>
        <button
          type="button"
          onClick={() => onOpen(page)}
          className="mt-2 inline-flex items-center gap-1 text-sm font-medium text-fg underline-offset-4 hover:underline"
        >
          {action}
          <ArrowRight className="h-3.5 w-3.5" />
        </button>
      </div>
    </li>
  );
}

function Empty({ Icon, title, text }: { Icon: typeof Inbox; title: string; text: string }) {
  return (
    <div className="flex flex-col items-center gap-3 rounded-lg border border-fg/10 bg-fg/5 px-6 py-12 text-center">
      <Icon className="h-10 w-10 text-fg/30" />
      <p className="font-medium text-fg">{title}</p>
      <p className="text-sm text-fg/60">{text}</p>
    </div>
  );
}

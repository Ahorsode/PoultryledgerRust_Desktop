// The corner of the menu that says whether records are in step with the
// website, and the window behind it: sync now, refused changes, sign out.

import { useCallback, useEffect, useState } from "react";
import type { ElementType } from "react";
import { AlertCircle, Check, Clock, CloudOff, HardDrive, KeyRound, RefreshCw } from "lucide-react";
import type { AccountState } from "../bindings/AccountState";
import type { SyncIssue } from "../bindings/SyncIssue";
import type { SyncStatus } from "../bindings/SyncStatus";
import { Button, ConfirmDialog, Dialog, Select } from "../components/ui";
import { useToast } from "../components/toast";
import { api, errorMessage } from "../lib/commands";
import { cn } from "../lib/format";

const NOUNS: Record<string, string> = {
  house: "House",
  flock: "Flock",
  health_event: "Deaths or sick birds",
  isolation: "Quarantine",
  isolation_room: "Isolation room",
  egg_production: "Egg collection",
  inventory: "Stock item",
  feed_formulation: "Feed recipe",
  feeding: "Feeding",
  health_schedule: "Vaccine or medicine",
  health_item: "Vaccine or medicine",
  health_stock_expense: "Health cost",
  weight: "Weight",
  customer: "Customer",
  supplier: "Supplier",
  expense: "Expense",
  financial_transaction: "Finance entry",
  batch: "Flock cost",
  order: "Sale",
  payment: "Payment",
  farm: "Farm details",
  farm_settings: "Farm settings",
  sales_settings: "Sales settings",
  profile: "Profile",
};
const VERBS: Record<string, string> = {
  create: "added",
  update: "changed",
  delete: "deleted",
  restore: "restored",
  return: "returned to the house",
  death: "deaths recorded",
  status: "status changed",
  settle: "settled",
};

/** "flock.create" → "Flock added". */
export function changeLabel(name: string) {
  const [noun, verb] = name.split(".");
  return `${NOUNS[noun] ?? "Record"} ${VERBS[verb] ?? "saved"}`;
}

export function ago(iso: string, now = Date.now()) {
  const minutes = Math.floor((now - new Date(iso).getTime()) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  return new Date(iso).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

type Look = { Icon: ElementType; title: string; tone: string };

export function syncLook(sync: SyncStatus, local: boolean): Look {
  if (local) return { Icon: HardDrive, title: "This computer only", tone: "text-fg-2" };
  if (sync.syncing) return { Icon: RefreshCw, title: "Syncing…", tone: "text-fg-2" };
  if (sync.needsSignIn) return { Icon: KeyRound, title: "Sign in again to sync", tone: "text-neg" };
  if (!sync.online) return { Icon: CloudOff, title: "Offline", tone: "text-fg-2" };
  if (sync.problem) return { Icon: AlertCircle, title: "Could not sync", tone: "text-neg" };
  if (sync.outbox.pending > 0) return { Icon: Clock, title: "Changes waiting", tone: sync.waitingForUpdate ? "text-yolk" : "text-fg-2" };
  return { Icon: Check, title: "In sync", tone: "text-accent" };
}

const changes = (n: number) => `${n} change${n === 1 ? "" : "s"}`;

export function SyncCorner({ sync, local, version, onOpen }: { sync: SyncStatus; local: boolean; version: string; onOpen: () => void }) {
  const { Icon, title, tone } = syncLook(sync, local);
  const { pending, rejected } = sync.outbox;
  return (
    <div className="border-t border-fg/[0.08] p-2 text-xs text-fg-3">
      <button
        type="button"
        onClick={onOpen}
        className="w-full space-y-1 rounded-lg px-3 py-2 text-left transition-colors hover:bg-fg/[0.04] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60"
      >
        <span className={cn("flex items-center gap-2 font-medium", tone)}>
          <Icon className={cn("h-3.5 w-3.5", sync.syncing && !local && "animate-spin")} strokeWidth={1.75} aria-hidden="true" />
          {title}
        </span>
        {local ? (
          <span className="block">Not sent to the website</span>
        ) : (
          <>
            {pending > 0 ? <span className="block">{changes(pending)} waiting to be sent</span> : null}
            {rejected > 0 ? <span className="block font-medium text-neg">{changes(rejected)} refused</span> : null}
            {sync.lastSyncedAt ? <span className="block">Last synced {ago(sync.lastSyncedAt)}</span> : null}
          </>
        )}
        <span className="block font-mono">v{version}</span>
      </button>
    </div>
  );
}

export function SyncDialog({
  isOpen,
  onClose,
  sync,
  account,
}: {
  isOpen: boolean;
  onClose: () => void;
  sync: SyncStatus;
  account: AccountState;
}) {
  const toast = useToast();
  const [issues, setIssues] = useState<SyncIssue[]>([]);
  const [leaving, setLeaving] = useState(false);
  const local = account.name === null;
  const { pending, rejected } = sync.outbox;

  const load = useCallback(() => {
    if (!local) api.syncIssues().then(setIssues, () => setIssues([]));
  }, [local]);
  useEffect(() => {
    if (isOpen) load();
  }, [isOpen, rejected, load]);

  const attempt = (work: Promise<unknown>) => work.catch((err) => toast.error(errorMessage(err)));

  return (
    <>
      <Dialog
        isOpen={isOpen}
        onOpenChange={(open) => !open && onClose()}
        title={local ? "Working without an account" : "Sync"}
        description={local ? undefined : `Signed in as ${account.name}`}
      >
        {local ? (
          <div className="space-y-5">
            <p className="text-sm text-fg-2">
              Records are kept on this computer only. Sign in to work with your farm on the website: its records come here, and what you
              enter here goes there. What you entered without an account stays separate and is not lost.
            </p>
            <Button variant="accent" className="w-full" onClick={() => void attempt(api.signOut())}>
              Sign in
            </Button>
          </div>
        ) : (
          <div className="space-y-5">
            <div className="space-y-1.5 text-sm text-fg-2">
              <p className="font-medium text-fg">{syncLook(sync, false).title}</p>
              {sync.problem ? <p>{sync.problem}</p> : null}
              {sync.needsSignIn ? <p>Your sign-in has run out. You can go on working; sign out and in again to send your changes.</p> : null}
              {sync.waitingForUpdate ? (
                <p>The website cannot take some of your changes yet. They are kept here and go out after it is updated.</p>
              ) : null}
              <p>{pending === 0 ? "Everything you entered has been sent." : `${changes(pending)} waiting to be sent.`}</p>
              {sync.lastSyncedAt ? <p>Last synced {ago(sync.lastSyncedAt)}.</p> : null}
            </div>
            <Button variant="outline" className="w-full" disabled={sync.syncing} onClick={() => void attempt(api.syncNow())}>
              <RefreshCw className="h-4 w-4" strokeWidth={1.75} />
              Sync now
            </Button>

            {issues.length > 0 ? (
              <section aria-label="Refused changes" className="space-y-2">
                <h3 className="text-sm font-medium text-fg">Refused changes</h3>
                <p className="text-xs text-fg-2">The website did not accept these, so they were taken back here. Enter them again if they are still needed.</p>
                <ul className="custom-scrollbar max-h-60 space-y-2 overflow-y-auto">
                  {issues.map((issue) => (
                    <li key={issue.mutationId} className="flex items-start justify-between gap-3 rounded-lg border border-fg/[0.08] bg-fg/[0.03] p-3">
                      <div className="min-w-0 text-sm">
                        <p className="font-medium text-fg">{changeLabel(issue.name)}</p>
                        <p className="text-fg-2">{issue.reason}</p>
                        <p className="text-xs text-fg-3">{new Date(issue.createdAt).toLocaleString()}</p>
                      </div>
                      <Button
                        variant="outline"
                        className="h-9 shrink-0 px-3 text-xs"
                        aria-label={`Remove from the list: ${changeLabel(issue.name)}`}
                        onClick={() => void attempt(api.syncIssueDismiss(issue.mutationId).then(load))}
                      >
                        Remove
                      </Button>
                    </li>
                  ))}
                </ul>
              </section>
            ) : null}

            {account.farms.length > 1 ? (
              <Select
                label="Farm"
                options={account.farms.map((f) => ({ label: f.name, value: f.id }))}
                value={account.farmId ?? ""}
                onChange={(e) => void attempt(api.farmOpen(e.target.value))}
              />
            ) : null}
            <Button variant="outline" className="w-full" onClick={() => (pending > 0 ? setLeaving(true) : void attempt(api.signOut()))}>
              Sign out
            </Button>
          </div>
        )}
      </Dialog>
      <ConfirmDialog
        isOpen={leaving}
        onClose={() => setLeaving(false)}
        onConfirm={() => void attempt(api.signOut())}
        title="Sign out now?"
        message={`${changes(pending)} not sent yet. ${pending === 1 ? "It stays" : "They stay"} on this computer and ${pending === 1 ? "goes" : "go"} out the next time you sign in here.`}
        confirmLabel="Sign out"
      />
    </>
  );
}

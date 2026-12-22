// Settings → Backup: only on the desktop, where the records live on one
// computer until it can sync.

import { useState } from "react";
import { FolderOpen, HardDriveDownload, RotateCcw } from "lucide-react";
import type { BackupFile } from "../bindings/BackupFile";
import type { BackupKind } from "../bindings/BackupKind";
import { Card, PageState } from "../components/Card";
import { Button, Dialog, FormActions, FormNote } from "../components/ui";
import { useToast } from "../components/toast";
import { api, errorMessage } from "../lib/commands";
import { formatDate } from "../lib/format";
import { useLoad } from "../lib/use-load";

const KIND_LABEL: Record<BackupKind, string> = {
  daily: "Daily copy",
  beforeUpdate: "Before an app update",
  beforeRestore: "Before a restore",
};

/** "2026-12-22" or "2026-12-22T093015" (UTC), as a day and maybe a time. */
export function takenLabel(taken: string) {
  const day = taken.slice(0, 10);
  if (taken.length <= 10) return new Date(day).toLocaleDateString("en-US", { dateStyle: "medium", timeZone: "UTC" });
  const time = taken.slice(11).replace(/^(\d\d)(\d\d)(\d\d)$/, "$1:$2:$3");
  return new Date(`${day}T${time}Z`).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" });
}

export function sizeLabel(bytes: number) {
  return bytes < 1024 * 1024 ? `${Math.max(1, Math.round(bytes / 1024))} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** What is about to be restored; `name` is missing for a file the person picked. */
type Choice = { name?: string; title: string; details: string };

export function BackupTab() {
  const toast = useToast();
  const { data, error, reload } = useLoad(api.backupsList);
  const [busy, setBusy] = useState<"save" | "pick" | "restore" | null>(null);
  const [choice, setChoice] = useState<Choice | null>(null);
  const [restored, setRestored] = useState(false);

  const run = async (what: NonNullable<typeof busy>, work: () => Promise<void>) => {
    if (busy) return;
    setBusy(what);
    try {
      await work();
    } catch (err) {
      toast.error(errorMessage(err) || "Something went wrong. Try again.");
    } finally {
      setBusy(null);
    }
  };

  const save = () =>
    run("save", async () => {
      const path = await api.backupSave();
      if (path) toast.success(`Backup saved: ${path}`);
    });

  const pick = () =>
    run("pick", async () => {
      const picked = await api.backupPick();
      if (!picked) return;
      const { farmName, flocks, lastChange } = picked.contents;
      setChoice({
        title: farmName,
        details: [
          `${flocks} flock${flocks === 1 ? "" : "s"}`,
          lastChange ? `last entry ${formatDate(lastChange)}` : "no entries yet",
          picked.file,
        ].join(" · "),
      });
    });

  const restore = () =>
    run("restore", async () => {
      await api.backupRestore(choice?.name ?? null);
      setChoice(null);
      setRestored(true);
      void reload();
    });

  return (
    <>
      <Card title="Save a backup" icon={<HardDriveDownload className="h-5 w-5 text-fg-2" strokeWidth={1.75} />}>
        <div className="space-y-4">
          <p className="text-sm leading-6 text-fg-2">
            Your records are only on this computer. Save a copy to a USB drive or another computer now and then, in case this one breaks or
            is lost. Anyone who has the file can read your farm&apos;s records, so keep it somewhere safe.
          </p>
          <div className="flex flex-wrap gap-2">
            <Button variant="accent" onClick={save} isLoading={busy === "save"} loadingText="Saving" disabled={busy !== null}>
              Save a backup
            </Button>
            <Button variant="outline" onClick={pick} isLoading={busy === "pick"} loadingText="Checking" disabled={busy !== null}>
              Restore from a file
            </Button>
          </div>
        </div>
      </Card>

      <Card title="Copies on this computer" icon={<RotateCcw className="h-5 w-5 text-fg-2" strokeWidth={1.75} />}>
        <div className="space-y-4">
          <p className="text-sm leading-6 text-fg-2">The app makes a copy every day and keeps the last seven, and one before each update or restore.</p>
          {!data ? (
            <PageState error={error} />
          ) : data.length === 0 ? (
            <p className="rounded-xl border border-dashed border-fg/[0.14] py-8 text-center text-sm text-fg-2">No copies yet</p>
          ) : (
            <ul className="divide-y divide-fg/[0.06] rounded-xl border border-fg/[0.08] bg-tile">
              {data.map((file) => (
                <CopyRow
                  key={file.name}
                  file={file}
                  disabled={busy !== null}
                  onRestore={() => setChoice({ name: file.name, title: takenLabel(file.taken), details: KIND_LABEL[file.kind] })}
                />
              ))}
            </ul>
          )}
        </div>
      </Card>

      <Card title="If something goes wrong" icon={<FolderOpen className="h-5 w-5 text-fg-2" strokeWidth={1.75} />}>
        <div className="space-y-4">
          <p className="text-sm leading-6 text-fg-2">
            The app writes errors and crashes to files on this computer. Nothing is sent anywhere. If you ask for help, these files show what
            happened.
          </p>
          <Button variant="outline" onClick={() => api.logsOpen().catch((err) => toast.error(errorMessage(err)))}>
            Open the log folder
          </Button>
        </div>
      </Card>

      <Dialog
        isOpen={choice !== null}
        onOpenChange={(open) => !open && setChoice(null)}
        busy={busy === "restore"}
        title="Restore this backup?"
        description={choice ? `${choice.title} · ${choice.details}` : undefined}
      >
        <div className="space-y-5">
          <FormNote tone="warning">
            Everything in the app is replaced by the backup. Entries made after it was taken will be gone from the app. A copy of what is here
            now is kept under &ldquo;Before a restore&rdquo;, so you can go back.
          </FormNote>
          <FormActions>
            <Button variant="outline" onClick={() => setChoice(null)} disabled={busy !== null}>
              Cancel
            </Button>
            <Button variant="danger" onClick={restore} isLoading={busy === "restore"} loadingText="Restoring">
              Replace with this backup
            </Button>
          </FormActions>
        </div>
      </Dialog>

      <Dialog isOpen={restored} onOpenChange={() => {}} busy title="Backup restored" description="Restart the app to see the restored records.">
        <FormActions>
          <Button variant="accent" onClick={() => void api.appRestart()}>
            Restart now
          </Button>
        </FormActions>
      </Dialog>
    </>
  );
}

function CopyRow({ file, disabled, onRestore }: { file: BackupFile; disabled: boolean; onRestore: () => void }) {
  const label = takenLabel(file.taken);
  return (
    <li className="flex items-center justify-between gap-4 px-4 py-3">
      <div>
        <p className="text-sm font-medium text-fg">{label}</p>
        <p className="text-xs text-fg-3">
          {KIND_LABEL[file.kind]} · {sizeLabel(file.bytes)}
        </p>
      </div>
      <Button onClick={onRestore} disabled={disabled} aria-label={`Restore the copy from ${label}`} className="h-9 px-3 text-xs">
        <RotateCcw className="h-3.5 w-3.5" />
        Restore
      </Button>
    </li>
  );
}

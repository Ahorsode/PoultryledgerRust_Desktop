// @vitest-environment jsdom
// Settings, trash, audit log, profile, team and inbox.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import type { AuditView } from "../bindings/AuditView";
import type { FarmAlert } from "../bindings/FarmAlert";
import type { ProfileView } from "../bindings/ProfileView";
import type { SettingsView } from "../bindings/SettingsView";
import type { TrashItem } from "../bindings/TrashItem";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { ToastProvider } from "../components/toast";
import { ProfilePage, TeamPage, roleLabel } from "./Account";
import InboxPage from "./Inbox";
import { AuditPage, TrashPage, fieldLabel, summary } from "./Records";
import SettingsPage, { type SettingsTab } from "./Settings";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
beforeEach(() => {
  invoke.mockReset();
});
afterEach(cleanup);

/** Commands without a reply save fine and return nothing. */
const answer = (replies: Record<string, unknown>) => invoke.mockImplementation(async (cmd: string) => replies[cmd]);
const sent = (cmd: string) => invoke.mock.calls.filter(([name]) => name === cmd).map(([, args]) => args);
const show = (page: ReactNode) => {
  render(<ToastProvider>{page}</ToastProvider>);
  return userEvent.setup();
};

// ---------------------------------------------------------------- settings

const settings: SettingsView = {
  farmName: "Hill Farm",
  location: "Kumasi",
  capacity: 2500,
  country: "GH",
  isFarmOwner: true,
  eggReminderTime: "18:00",
  feedReminderTime: "17:00",
  eggs: { defaultEggUnit: "crate", allowEggUnitChange: false, defaultEggSortMode: "unsorted", allowEggSortModeChange: false, eggsPerCrate: 30 },
  allowBatchOverride: false,
  allowWorkerDiscounts: true,
  defaultDiscountType: "item",
  feed: [{ id: "i1", itemName: "Layer mash", stockLevel: "597.5", unit: "bags", reorderLevel: "500" }],
};

async function openSettings(tab: SettingsTab = "farm", over: Partial<SettingsView> = {}) {
  answer({ settings_data: { ...settings, ...over } });
  const calls = { onChanged: vi.fn(), onOpenHouses: vi.fn(), onOpenTrash: vi.fn() };
  const user = show(<SettingsPage initialTab={tab} {...calls} />);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  return { user, ...calls };
}

describe("SettingsPage", () => {
  it("saves the farm's details and says so", async () => {
    const { user, onChanged } = await openSettings();
    const name = screen.getByLabelText(/Farm name/);
    await user.clear(name);
    await user.type(name, "Valley Farm");
    await user.click(screen.getByRole("button", { name: "Save farm details" }));
    expect((await screen.findByRole("status")).textContent).toContain("Farm information updated successfully!");
    expect(sent("farm_update")).toEqual([{ name: "Valley Farm", location: "Kumasi", capacity: 2500 }]);
    expect(onChanged).toHaveBeenCalledOnce();
  });

  it("changes the country and with it the currency", async () => {
    const { user } = await openSettings();
    const save = screen.getByRole("button", { name: "Save country" });
    expect(save).toHaveProperty("disabled", true);
    await user.click(screen.getByRole("combobox", { name: /Farm country/ }));
    await user.type(screen.getByRole("textbox", { name: "Search countries" }), "nigeria");
    await user.click(screen.getByRole("option", { name: /Nigeria/ }));
    expect(screen.getByText(/Money will be shown in NGN/)).toBeTruthy();
    await user.click(save);
    await waitFor(() => expect(sent("farm_country")).toEqual([{ country: "NG", currency: "NGN" }]));
  });

  it("only shows the country to people who do not own the farm", async () => {
    await openSettings("farm", { isFarmOwner: false });
    expect(screen.getByText("Ghana · GHS")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Save country" })).toBeNull();
  });

  it("saves reminders, egg, sales and stock settings on their own", async () => {
    const { user, onOpenTrash } = await openSettings("notifications");
    const time = screen.getByLabelText("Eggs collected by");
    await user.clear(time);
    await user.type(time, "16:30");
    await user.click(screen.getByRole("button", { name: "Save reminder times" }));
    await waitFor(() =>
      expect(sent("farm_settings_update")[0]).toEqual({ input: { eggRecordReminderTime: "16:30", feedRecordReminderTime: "17:00" } }),
    );

    await user.click(screen.getByRole("button", { name: "Egg logging" }));
    await user.click(screen.getByRole("radio", { name: "Single eggs" }));
    await user.click(screen.getByRole("switch", { name: /Let workers switch/ }));
    await user.click(screen.getByRole("button", { name: "Save egg settings" }));
    await waitFor(() =>
      expect(sent("farm_settings_update")[1]).toEqual({
        input: { defaultEggUnit: "individual", allowEggUnitChange: true, defaultEggSortMode: "unsorted", allowEggSortModeChange: false },
      }),
    );

    await user.click(screen.getByRole("button", { name: "Sales" }));
    await user.click(screen.getByRole("radio", { name: "Percent" }));
    await user.click(screen.getByRole("switch", { name: "Give discounts" }));
    expect(screen.queryByRole("radio", { name: "Percent" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Save sales settings" }));
    await waitFor(() =>
      expect(sent("sales_settings_update")).toEqual([{ allowBatchOverride: false, allowWorkerDiscounts: false, defaultDiscountType: "percent" }]),
    );

    await user.click(screen.getByRole("button", { name: "Stock levels" }));
    const level = screen.getByLabelText("Alert below");
    await user.clear(level);
    await user.type(level, "700");
    await user.click(screen.getByRole("button", { name: "Save alert level for Layer mash" }));
    await waitFor(() => expect(sent("reorder_level_update")).toEqual([{ id: "i1", reorderLevel: "700" }]));

    await user.click(screen.getByRole("button", { name: "Data recovery" }));
    expect(onOpenTrash).toHaveBeenCalledOnce();
  });

  it("shows why a save failed", async () => {
    const { user } = await openSettings();
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "farm_update") throw { message: "Unauthorized: Only the creator can update farm info", field: null };
      return settings;
    });
    await user.click(screen.getByRole("button", { name: "Save farm details" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Only the creator can update farm info");
  });
});

// ---------------------------------------------------------------- trash and audit log

const trash: TrashItem[] = [
  { kind: "batches", id: "b1", title: "Layers A", details: ["ISA Brown", "100 birds"], date: "2026-06-01T00:00:00.000Z", status: "active", amount: null },
  { kind: "mortality", id: "m1", title: "Layers A", details: ["2 dead", "No reason"], date: "2026-12-01T00:00:00.000Z", status: "DEAD", amount: null },
  { kind: "expenses", id: "x1", title: null, details: ["FEED"], date: "2026-12-02T00:00:00.000Z", status: null, amount: 70 },
];

describe("TrashPage", () => {
  it("restores a record and reads the list again", async () => {
    answer({ trash_list: trash });
    const onChanged = vi.fn();
    const user = show(<TrashPage currency="GHS" onBack={vi.fn()} onChanged={onChanged} />);
    expect(await screen.findByText("ISA Brown • 100 birds • Arrived 01 Jun 2026")).toBeTruthy();
    expect(screen.getByText("3 records in trash")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Restore Layers A" }));
    expect((await screen.findByRole("status")).textContent).toBe("Batch restored successfully");
    expect(sent("trash_restore")).toEqual([{ kind: "batches", id: "b1" }]);
    expect(sent("trash_list")).toHaveLength(2);
    expect(onChanged).toHaveBeenCalledOnce();
  });

  it("keeps deaths deleted, and searches", async () => {
    answer({ trash_list: trash });
    const user = show(<TrashPage currency="GHS" onBack={vi.fn()} onChanged={vi.fn()} />);
    await user.click(await screen.findByRole("button", { name: /^Mortality/ }));
    expect(screen.getByText("Audit only")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Restore/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: /^Expenses/ }));
    expect(screen.getByText("GH₵70.00")).toBeTruthy();
    await user.type(screen.getByLabelText("Search deleted records"), "salary");
    expect(screen.getByText("No deleted expenses found")).toBeTruthy();
  });
});

const audit: AuditView = {
  edits: [
    {
      id: "a1",
      createdAt: "2026-12-20T10:00:00.000Z",
      user: { initials: "LU", fullName: "Local user", role: "OWNER" },
      tableName: "financial_transactions",
      attributeName: "paymentStatus",
      oldValue: null,
      newValue: "PAID",
    },
  ],
  deletions: [
    {
      id: "d1",
      deletedAt: "2026-12-20T10:00:00.000Z",
      user: null,
      tableName: "livestock",
      reason: "Entered twice",
      fields: [
        { name: "batchName", value: "Layers A" },
        { name: "growthTarget", value: null },
      ],
      restore: "batches",
      recordId: "b1",
    },
    { id: "d2", deletedAt: "2026-12-19T10:00:00.000Z", user: null, tableName: "egg_production", reason: null, fields: [{ name: "eggsCollected", value: "62" }], restore: null, recordId: "e1" },
  ],
};

describe("AuditPage", () => {
  it("lists changes and deleted records, and asks before restoring", async () => {
    answer({ audit_data: audit, trash_list: trash });
    const user = show(<AuditPage currency="GHS" onChanged={vi.fn()} />);
    expect(await screen.findByText("paymentStatus")).toBeTruthy();
    expect(screen.getByText("PAID")).toBeTruthy();

    await user.click(screen.getByRole("tab", { name: "Deletions" }));
    // The egg log is no longer in the trash, so only the flock can come back.
    expect(screen.getAllByRole("button", { name: /^Restore/ })).toHaveLength(1);
    expect(screen.getByText("62 eggs")).toBeTruthy();
    await user.click(screen.getAllByRole("button", { name: "View details" })[0]);
    const details = screen.getByRole("dialog", { name: "Deleted record details" });
    expect(within(details).getByText("GROWTH TARGET")).toBeTruthy();
    expect(within(details).getByText("none")).toBeTruthy();
    await user.click(within(details).getByRole("button", { name: "Close" }));

    await user.click(screen.getByRole("button", { name: "Restore Layers A" }));
    expect(sent("trash_restore")).toEqual([]);
    await user.click(within(screen.getByRole("dialog", { name: "Restore this batch?" })).getByRole("button", { name: "Restore record" }));
    await waitFor(() => expect(sent("trash_restore")).toEqual([{ kind: "batches", id: "b1" }]));
  });

  it("groups what can be recovered", async () => {
    answer({ audit_data: audit, trash_list: trash });
    const user = show(<AuditPage currency="GHS" onChanged={vi.fn()} />);
    await user.click(await screen.findByRole("tab", { name: /Recovery/ }));
    expect(screen.getByText("Batches (1)")).toBeTruthy();
    expect(screen.getByText("Expenses (1)")).toBeTruthy();
    expect(screen.queryByText(/Orders \(/)).toBeNull();
  });

  it("names fields and records plainly", () => {
    expect(fieldLabel("currentCount")).toBe("CURRENT COUNT");
    expect(fieldLabel("log_date")).toBe("LOG DATE");
    expect(summary({ tableName: "inventory", fields: [{ name: "id", value: "x" }] })).toBe("inventory");
  });
});

// ---------------------------------------------------------------- profile, team, inbox

const profile: ProfileView = {
  firstname: "Local",
  middleName: "",
  surname: "user",
  email: null,
  role: "OWNER",
  memberSince: "2026-12-14T09:00:00.000Z",
  farmName: "Hill Farm",
  farmLocation: null,
  isFarmOwner: true,
};

describe("ProfilePage", () => {
  it("changes the name, with the form's own messages", async () => {
    answer({ profile_data: profile });
    const onChanged = vi.fn();
    const user = show(<ProfilePage onChanged={onChanged} />);
    expect(await screen.findByRole("heading", { name: "Local user" })).toBeTruthy();
    expect(screen.getByText("Not Specified")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Edit profile" }));
    const form = screen.getByRole("dialog", { name: "Edit your profile" });
    const first = within(form).getByLabelText(/First name/);
    await user.clear(first);

    invoke.mockImplementationOnce(async () => {
      throw { message: "First name is required", field: "firstname" };
    });
    await user.click(within(form).getByRole("button", { name: "Save changes" }));
    expect((await within(form).findByRole("alert")).textContent).toBe("First name is required");

    await user.type(first, "Ama");
    await user.click(within(form).getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(onChanged).toHaveBeenCalledOnce());
    expect(sent("profile_update").at(-1)).toEqual({ firstname: "Ama", middleName: "", surname: "user" });
  });

  it("saves a copy of the farm's data", async () => {
    answer({ profile_data: profile, data_export: "C:\\Downloads\\export.json" });
    const user = show(<ProfilePage onChanged={vi.fn()} />);
    await user.click(await screen.findByRole("button", { name: "Download" }));
    expect((await screen.findByRole("status")).textContent).toBe("Your data was saved: C:\\Downloads\\export.json");
  });
});

describe("TeamPage", () => {
  it("lists the team without ways to change it", async () => {
    answer({
      team_list: [
        { userId: "u1", name: "Ama Owusu", email: null, phone: "0241234567", role: "OWNER", paused: false },
        { userId: "u2", name: "Kofi Mensah", email: "kofi@farm.test", phone: null, role: "FINANCE_OFFICER", paused: true },
      ],
    });
    show(<TeamPage role="OWNER" />);
    expect(await screen.findByText("Finance Officer")).toBeTruthy();
    expect(screen.getByText("Paused")).toBeTruthy();
    expect(screen.getByText("No email on file")).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
    expect(roleLabel("WORKER")).toBe("Worker");
  });
});

const alerts: FarmAlert[] = [
  { id: "medication:m1", kind: "MEDICATION", title: "Medication overdue", message: "Amprolium for Layers A was due 2 days ago.", severity: "urgent" },
  { id: "reminder:feed", kind: "FEED", title: "Feeding not logged today", message: "No feeding record logged today (reminder: 18:00)", severity: "warning" },
];

describe("InboxPage", () => {
  const open = (canEditReminders = true) => {
    const calls = { onHome: vi.fn(), onOpen: vi.fn(), onOpenReminders: vi.fn() };
    return { user: show(<InboxPage canEditReminders={canEditReminders} {...calls} />), ...calls };
  };

  it("lists what needs doing and goes there", async () => {
    answer({ inbox_data: { alerts } });
    const { user, onOpen, onOpenReminders } = open();
    const title = await screen.findByText("Medication overdue");
    expect(title.closest("li")?.textContent).toMatch(/^UrgentMedication overdue/);
    await user.click(screen.getByRole("button", { name: "Log feeding" }));
    expect(onOpen).toHaveBeenCalledWith("feed");
    await user.click(screen.getByRole("button", { name: "Reminder settings" }));
    expect(onOpenReminders).toHaveBeenCalledOnce();
  });

  it("says what still needs the server", async () => {
    answer({ inbox_data: { alerts: [] } });
    const { user } = open(false);
    expect(await screen.findByText("You're all caught up")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Reminder settings" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Team chat" }));
    expect(screen.getByText("Team chat needs the server")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /^Messages/ }));
    expect(screen.getByText("No messages")).toBeTruthy();
  });
});

// ---------------------------------------------------------------- backups and errors

describe("BackupTab", () => {
  const files = [
    { name: "before-restore-2026-12-22T093015.sqlite", kind: "beforeRestore", taken: "2026-12-22T093015", bytes: 3 * 1024 * 1024 },
    { name: "daily-2026-12-21.sqlite", kind: "daily", taken: "2026-12-21", bytes: 250_000 },
  ];
  const open = async (over: Record<string, unknown> = {}) => {
    answer({ settings_data: settings, backups_list: files, ...over });
    const user = show(<SettingsPage initialTab="backup" onChanged={vi.fn()} onOpenHouses={vi.fn()} onOpenTrash={vi.fn()} />);
    await screen.findByText("Dec 21, 2026");
    return user;
  };

  it("restores an automatic copy only after asking, then restarts", async () => {
    const user = await open();
    expect(screen.getByText("Daily copy · 244 KB")).toBeTruthy();
    expect(screen.getByText("Before a restore · 3.0 MB")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Restore the copy from Dec 21, 2026" }));
    const ask = screen.getByRole("dialog", { name: "Restore this backup?" });
    await user.click(within(ask).getByRole("button", { name: "Cancel" }));
    expect(sent("backup_restore")).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Restore the copy from Dec 21, 2026" }));
    await user.click(screen.getByRole("button", { name: "Replace with this backup" }));
    const done = await screen.findByRole("dialog", { name: "Backup restored" });
    expect(sent("backup_restore")).toEqual([{ name: "daily-2026-12-21.sqlite" }]);
    await user.click(within(done).getByRole("button", { name: "Restart now" }));
    expect(sent("app_restart")).toHaveLength(1);
  });

  it("shows what is in a chosen file first", async () => {
    const picked = { file: "E:\\farm.sqlite", contents: { farmName: "Hill Farm", flocks: 1, lastChange: "2026-12-20T10:00:00.000Z" } };
    const user = await open({ backup_pick: picked });
    await user.click(screen.getByRole("button", { name: "Restore from a file" }));
    expect(await screen.findByText("Hill Farm · 1 flock · last entry Dec 20, 2026 · E:\\farm.sqlite")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Replace with this backup" }));
    await waitFor(() => expect(sent("backup_restore")).toEqual([{ name: null }]));
  });

  it("says where a backup was saved, and nothing when cancelled", async () => {
    const user = await open({ backup_save: null });
    await user.click(screen.getByRole("button", { name: "Save a backup" }));
    await waitFor(() => expect(sent("backup_save")).toHaveLength(1));
    expect(screen.queryByRole("status")).toBeNull();
    answer({ backup_save: "E:\\farm.sqlite" });
    await user.click(await screen.findByRole("button", { name: "Save a backup" }));
    expect((await screen.findByRole("status")).textContent).toBe("Backup saved: E:\\farm.sqlite");
  });

  it("is for the farm's owner", async () => {
    answer({ settings_data: { ...settings, isFarmOwner: false } });
    show(<SettingsPage onChanged={vi.fn()} onOpenHouses={vi.fn()} onOpenTrash={vi.fn()} />);
    await screen.findByText("Farm details");
    expect(screen.queryByRole("button", { name: "Backup" })).toBeNull();
  });
});

describe("ErrorBoundary", () => {
  it("shows a way back and logs the error", () => {
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    const Broken = (): ReactNode => {
      throw new Error("no eggs");
    };
    show(
      <ErrorBoundary>
        <Broken />
      </ErrorBoundary>,
    );
    expect(screen.getByRole("alert").textContent).toContain("This page stopped working");
    expect((sent("ui_error_log")[0] as { message: string }).message).toMatch(/^render: Error: no eggs/);
    quiet.mockRestore();
  });
});

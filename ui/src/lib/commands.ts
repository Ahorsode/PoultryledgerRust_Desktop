import { invoke } from "@tauri-apps/api/core";
import type { AccountState } from "../bindings/AccountState";
import type { SyncIssue } from "../bindings/SyncIssue";
import type { BackupFile } from "../bindings/BackupFile";
import type { PickedBackup } from "../bindings/PickedBackup";
import type { AuditView } from "../bindings/AuditView";
import type { InboxView } from "../bindings/InboxView";
import type { FarmSettingsInput } from "../bindings/FarmSettingsInput";
import type { ProfileView } from "../bindings/ProfileView";
import type { RestoreKind } from "../bindings/RestoreKind";
import type { SettingsView } from "../bindings/SettingsView";
import type { TeamMemberView } from "../bindings/TeamMemberView";
import type { TrashItem } from "../bindings/TrashItem";
import type { BatchReportsView } from "../bindings/BatchReportsView";
import type { DashboardView } from "../bindings/DashboardView";
import type { EggStatsView } from "../bindings/EggStatsView";
import type { FarmReportView } from "../bindings/FarmReportView";
import type { FeedStatsView } from "../bindings/FeedStatsView";
import type { OrderView } from "../bindings/OrderView";
import type { FlockDetailView } from "../bindings/FlockDetailView";
import type { PartnerInput } from "../bindings/PartnerInput";
import type { FinanceData } from "../bindings/FinanceData";
import type { InventoryPageView } from "../bindings/InventoryPageView";
import type { InventoryUsageView } from "../bindings/InventoryUsageView";
import type { LedgerInput } from "../bindings/LedgerInput";
import type { BatchFinancialsInput } from "../bindings/BatchFinancialsInput";
import type { PartnerStatView } from "../bindings/PartnerStatView";
import type { StatementView } from "../bindings/StatementView";
import type { AppInfo } from "../bindings/AppInfo";
import type { CommandError } from "../bindings/CommandError";
import type { EggInput } from "../bindings/EggInput";
import type { EggSaleView } from "../bindings/EggSaleView";
import type { ExpenseQuickInput } from "../bindings/ExpenseQuickInput";
import type { EggLogView } from "../bindings/EggLogView";
import type { EggSettingsView } from "../bindings/EggSettingsView";
import type { FeedData } from "../bindings/FeedData";
import type { FeedingInput } from "../bindings/FeedingInput";
import type { FormulationInput } from "../bindings/FormulationInput";
import type { StockItemInput } from "../bindings/StockItemInput";
import type { HealthData } from "../bindings/HealthData";
import type { HealthItemInput } from "../bindings/HealthItemInput";
import type { HealthItemSaved } from "../bindings/HealthItemSaved";
import type { HealthScheduleInput } from "../bindings/HealthScheduleInput";
import type { FlockCreateInput } from "../bindings/FlockCreateInput";
import type { FlockUpdateInput } from "../bindings/FlockUpdateInput";
import type { FlockView } from "../bindings/FlockView";
import type { HealthEventInput } from "../bindings/HealthEventInput";
import type { HouseInput } from "../bindings/HouseInput";
import type { HouseView } from "../bindings/HouseView";
import type { IsolationRoomView } from "../bindings/IsolationRoomView";
import type { LivestockCatalog } from "../bindings/LivestockCatalog";
import type { MortalityLogView } from "../bindings/MortalityLogView";
import type { MortalityReason } from "../bindings/MortalityReason";
import type { OrderInput } from "../bindings/OrderInput";
import type { SalesPageView } from "../bindings/SalesPageView";
import type { Saved } from "../bindings/Saved";
import type { Session } from "../bindings/Session";
import type { SyncStatus } from "../bindings/SyncStatus";

// Every call into Rust goes through this file. The UI makes no network calls
// and holds no business rules; types come from the Rust structs via ts-rs.

/** A rejected command, with the form field at fault when there is one. */
export function asCommandError(err: unknown): CommandError {
  if (typeof err === "object" && err !== null && "message" in err) {
    const e = err as CommandError;
    return { message: String(e.message), field: e.field ?? null };
  }
  return { message: String(err), field: null };
}

export function errorMessage(err: unknown): string {
  return asCommandError(err).message;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  session: () => invoke<Session>("session"),
  syncStatus: () => invoke<SyncStatus>("sync_status"),
  syncNow: () => invoke<null>("sync_now"),
  syncIssues: () => invoke<SyncIssue[]>("sync_issues"),
  syncIssueDismiss: (mutationId: string) => invoke<null>("sync_issue_dismiss", { mutationId }),

  accountState: () => invoke<AccountState>("account_state"),
  signIn: (identifier: string, password: string) => invoke<null>("sign_in", { identifier, password }),
  signInBrowser: () => invoke<null>("sign_in_browser"),
  signInBrowserCancel: () => invoke<null>("sign_in_browser_cancel"),
  choosePassword: (password: string) => invoke<null>("choose_password", { password }),
  signOut: () => invoke<null>("sign_out"),
  useLocal: () => invoke<null>("use_local"),
  farmOpen: (farmId: string) => invoke<null>("farm_open", { farmId }),

  housesList: () => invoke<HouseView[]>("houses_list"),
  houseSave: (input: HouseInput) => invoke<Saved>("house_save", { input }),
  houseDelete: (id: string) => invoke<null>("house_delete", { id }),

  livestockCatalog: () => invoke<LivestockCatalog>("livestock_catalog"),
  flocksList: () => invoke<FlockView[]>("flocks_list"),
  flockCreate: (input: FlockCreateInput) => invoke<Saved>("flock_create", { input }),
  flockUpdate: (input: FlockUpdateInput) => invoke<null>("flock_update", { input }),
  flockDelete: (id: string, reason: string) => invoke<null>("flock_delete", { id, reason }),

  mortalityReasons: () => invoke<MortalityReason[]>("mortality_reasons"),
  mortalityList: () => invoke<MortalityLogView[]>("mortality_list"),
  healthEventLog: (input: HealthEventInput) => invoke<Saved>("health_event_log", { input }),
  isolationRoomsList: () => invoke<IsolationRoomView[]>("isolation_rooms_list"),
  isolationRoomCreate: (name: string, capacity: number) => invoke<Saved>("isolation_room_create", { name, capacity }),
  isolationReturn: (batchId: string, count: number) => invoke<null>("isolation_return", { batchId, count }),
  quarantineDeathLog: (input: HealthEventInput) => invoke<Saved>("quarantine_death_log", { input }),
  isolationDeath: (batchId: string, count: number) => invoke<null>("isolation_death", { batchId, count }),

  eggSettings: () => invoke<EggSettingsView>("egg_settings"),
  eggList: () => invoke<EggLogView[]>("egg_list"),
  eggSales: () => invoke<EggSaleView[]>("egg_sales"),
  eggCreate: (batchId: string, input: EggInput) => invoke<Saved>("egg_create", { batchId, input }),
  eggUpdate: (id: string, input: EggInput) => invoke<null>("egg_update", { id, input }),
  eggDelete: (id: string, reason: string) => invoke<null>("egg_delete", { id, reason }),

  feedData: () => invoke<FeedData>("feed_data"),
  inventoryCreate: (input: StockItemInput) => invoke<Saved>("inventory_create", { input }),
  inventoryUpdate: (id: string, input: StockItemInput) => invoke<void>("inventory_update", { id, input }),
  inventoryDelete: (id: string, reason: string) => invoke<void>("inventory_delete", { id, reason }),
  inventoryPage: (usedUp: boolean) => invoke<InventoryPageView>("inventory_page", { usedUp }),
  inventoryUsage: (id: string) => invoke<InventoryUsageView | null>("inventory_usage", { id }),
  formulationCreate: (input: FormulationInput) => invoke<Saved>("formulation_create", { input }),
  feedingCreate: (input: FeedingInput) => invoke<Saved>("feeding_create", { input }),
  feedingUpdate: (id: string, input: FeedingInput) => invoke<null>("feeding_update", { id, input }),
  feedingDelete: (id: string, reason: string) => invoke<null>("feeding_delete", { id, reason }),

  healthData: () => invoke<HealthData>("health_data"),
  healthSchedulesCreate: (entries: HealthScheduleInput[]) => invoke<null>("health_schedules_create", { entries }),
  healthItemRegister: (input: HealthItemInput) => invoke<HealthItemSaved>("health_item_register", { input }),
  healthScheduleStatus: (kind: "VACCINATION" | "MEDICATION", id: string, status: string) =>
    invoke<null>("health_schedule_status", { kind, id, status }),
  healthScheduleDelete: (kind: "VACCINATION" | "MEDICATION", id: string) => invoke<null>("health_schedule_delete", { kind, id }),

  flockDetail: (id: string) => invoke<FlockDetailView | null>("flock_detail", { id }),
  expenseQuickLog: (input: ExpenseQuickInput) => invoke<Saved>("expense_quick_log", { input }),
  weightLog: (batchId: string, averageWeight: string, logDate: string) =>
    invoke<Saved>("weight_log", { batchId, averageWeight, logDate }),
  feedingQuickLog: (batchId: string, feedTypeId: string, amountConsumed: string, logDate: string) =>
    invoke<Saved>("feeding_quick_log", { batchId, feedTypeId, amountConsumed, logDate }),
  healthEventQuickLog: (input: HealthEventInput) => invoke<Saved>("health_event_quick_log", { input }),

  partnersList: (kind: "CUSTOMER" | "SUPPLIER") => invoke<PartnerStatView[]>("partners_list", { kind }),
  partnerStatement: (kind: "CUSTOMER" | "SUPPLIER", id: string) =>
    invoke<StatementView | null>("partner_statement", { kind, id }),
  partnerCreate: (kind: "CUSTOMER" | "SUPPLIER", input: PartnerInput) => invoke<Saved>("partner_create", { kind, input }),

  financeData: () => invoke<FinanceData>("finance_data"),
  ledgerCreate: (input: LedgerInput) => invoke<Saved>("ledger_create", { input }),
  ledgerSettle: (id: string, referenceNum: string, currency: string) =>
    invoke<void>("ledger_settle", { id, referenceNum, currency }),
  ledgerDelete: (id: string, reason: string) => invoke<void>("ledger_delete", { id, reason }),
  batchFinancials: (input: BatchFinancialsInput) => invoke<void>("batch_financials", { input }),
  healthItemCost: (inventoryId: string, costPerUnit: string) => invoke<void>("health_item_cost", { inventoryId, costPerUnit }),

  salesData: () => invoke<SalesPageView>("sales_data"),
  orderCreate: (input: OrderInput) => invoke<Saved>("order_create", { input }),
  orderStatus: (id: string, status: string) => invoke<void>("order_status", { id, status }),
  paymentRecord: (input: { customerId: string; orderId: string; amount: string; paymentDate: string }) =>
    invoke<void>("payment_record", input),
  /** Saves a PDF, Word or CSV file to the Downloads folder; returns its path. */
  downloadSave: (fileName: string, data: Uint8Array) => invoke<string>("download_save", { fileName, data: Array.from(data) }),
  whatsappOpen: (url: string) => invoke<void>("whatsapp_open", { url }),

  dashboard: () => invoke<DashboardView>("dashboard_data"),
  batchReports: () => invoke<BatchReportsView>("batch_reports"),
  eggStats: () => invoke<EggStatsView>("egg_stats"),
  feedStats: () => invoke<FeedStatsView>("feed_stats"),
  salesHistory: () => invoke<OrderView[]>("sales_history"),
  /** Both dates are `YYYY-MM-DD`, inclusive. */
  farmReport: (startDate: string, endDate: string) => invoke<FarmReportView>("farm_report", { startDate, endDate }),

  settings: () => invoke<SettingsView>("settings_data"),
  farmUpdate: (name: string, location: string, capacity: number) => invoke<void>("farm_update", { name, location, capacity }),
  farmCountry: (country: string, currency: string) => invoke<void>("farm_country", { country, currency }),
  /** Only the given settings change. */
  farmSettingsUpdate: (input: FarmSettingsInput) => invoke<void>("farm_settings_update", { input }),
  salesSettingsUpdate: (allowBatchOverride: boolean, allowWorkerDiscounts: boolean, defaultDiscountType: string) =>
    invoke<void>("sales_settings_update", { allowBatchOverride, allowWorkerDiscounts, defaultDiscountType }),
  reorderLevelUpdate: (id: string, reorderLevel: string) => invoke<void>("reorder_level_update", { id, reorderLevel }),
  trashList: () => invoke<TrashItem[]>("trash_list"),
  trashRestore: (kind: RestoreKind, id: string) => invoke<void>("trash_restore", { kind, id }),
  audit: () => invoke<AuditView>("audit_data"),
  profile: () => invoke<ProfileView>("profile_data"),
  profileUpdate: (firstname: string, middleName: string, surname: string) =>
    invoke<void>("profile_update", { firstname, middleName, surname }),
  team: () => invoke<TeamMemberView[]>("team_list"),
  inbox: () => invoke<InboxView>("inbox_data"),
  /** Saves the farm's data as JSON in Downloads; returns its path. */
  dataExport: () => invoke<string>("data_export"),

  backupsList: () => invoke<BackupFile[]>("backups_list"),
  /** Asks where to save; null when the person cancels. */
  backupSave: () => invoke<string | null>("backup_save"),
  /** Asks for a file and looks inside it; null when the person cancels. */
  backupPick: () => invoke<PickedBackup | null>("backup_pick"),
  /** An automatic copy by name, or (null) the file just picked. */
  backupRestore: (name: string | null) => invoke<void>("backup_restore", { name }),
  appRestart: () => invoke<void>("app_restart"),
  logsOpen: () => invoke<void>("logs_open"),
};

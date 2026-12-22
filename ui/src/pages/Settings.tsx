// Port of poultry-pms src/app/dashboard/settings (page.tsx, SettingsContent.tsx).
//
// Left out offline: the Solo / Team plan card and connected devices (both live
// on the server), the Security tab (there is no password on this computer yet)
// and the growth target, whose list of standards the web's form cannot save.

import { useState, type FormEvent, type ReactNode } from "react";
import { Bell, CheckCircle2, Egg, HardDriveDownload, Home, Plus, Save, Settings as SettingsIcon, ShoppingCart, SlidersHorizontal, Trash2, Wheat } from "lucide-react";
import type { FeedLevelSetting } from "../bindings/FeedLevelSetting";
import type { SettingsView } from "../bindings/SettingsView";
import { Card, PageState } from "../components/Card";
import {
  Button,
  FormActions,
  FormError,
  FormNote,
  FormRow,
  FormSection,
  Input,
  SearchSelect,
  Segmented,
  Switch,
} from "../components/ui";
import { api, errorMessage } from "../lib/commands";
import { COUNTRIES, countryName, currencyForCountry } from "../lib/countries";
import { cn } from "../lib/format";
import { useLoad } from "../lib/use-load";
import { BackupTab } from "./Backup";

export type SettingsTab = "farm" | "notifications" | "egg-logging" | "sales" | "preferences" | "backup";

const TABS = [
  { id: "farm", label: "Farm info", icon: Home },
  { id: "notifications", label: "Reminders", icon: Bell },
  { id: "egg-logging", label: "Egg logging", icon: Egg },
  { id: "sales", label: "Sales", icon: ShoppingCart },
  { id: "preferences", label: "Stock levels", icon: SettingsIcon },
  { id: "backup", label: "Backup", icon: HardDriveDownload },
] as const;

const tabClass = (active: boolean) =>
  cn(
    "flex min-h-11 w-full items-center gap-2 whitespace-nowrap rounded-lg border px-3 text-left text-sm transition-colors duration-150",
    "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/60",
    active ? "border-accent/50 bg-accent/10 font-semibold text-accent" : "border-transparent text-fg-2 hover:bg-fg/[0.05] hover:text-fg",
  );

export default function SettingsPage({
  initialTab = "farm",
  onChanged,
  onOpenHouses,
  onOpenTrash,
}: {
  initialTab?: SettingsTab;
  /** Settings reach most screens: the app reloads. */
  onChanged: () => void;
  onOpenHouses: () => void;
  onOpenTrash: () => void;
}) {
  const { data, error, reload } = useLoad(api.settings);
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [saving, setSaving] = useState<string | null>(null);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  /** Saves one section, says so, and reads everything again. */
  const save: SaveSection = async (section, done, work) => {
    if (saving) return;
    setSaving(section);
    setMessage(null);
    try {
      await work();
      setMessage({ ok: true, text: done });
      await reload();
      onChanged();
    } catch (err) {
      setMessage({ ok: false, text: errorMessage(err) || "That could not be saved. Try again." });
    } finally {
      setSaving(null);
    }
  };
  const props = data ? { data, saving, save } : null;

  return (
    <div className="mx-auto max-w-7xl space-y-7 px-4 py-7">
      <div className="rounded-lg border border-fg/10 bg-fg/10 p-7">
        <h1 className="text-3xl font-semibold leading-tight text-fg">Settings</h1>
        <p className="mt-2 text-sm text-fg-2">Farm details, preferences and defaults</p>
      </div>

      <div className="grid grid-cols-4 gap-5">
        <nav aria-label="Settings sections" className="flex flex-col gap-2">
          {TABS.filter((t) => t.id !== "backup" || data?.isFarmOwner).map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              aria-current={tab === id ? "page" : undefined}
              onClick={() => {
                setTab(id);
                setMessage(null);
              }}
              className={tabClass(tab === id)}
            >
              <Icon className="h-4 w-4 shrink-0" strokeWidth={1.75} /> {label}
            </button>
          ))}
          <button type="button" onClick={onOpenTrash} className={tabClass(false)}>
            <Trash2 className="h-4 w-4 shrink-0" strokeWidth={1.75} /> Data recovery
          </button>
        </nav>

        <div className="col-span-3 space-y-5">
          {message ? (
            message.ok ? (
              <FormNote tone="success">
                <span role="status" className="flex items-center gap-2 font-medium">
                  <CheckCircle2 className="h-4 w-4 shrink-0 text-accent" strokeWidth={1.75} />
                  {message.text}
                </span>
              </FormNote>
            ) : (
              <FormError>{message.text}</FormError>
            )
          ) : null}
          {!props ? (
            <PageState error={error} />
          ) : tab === "farm" ? (
            <FarmTab {...props} onOpenHouses={onOpenHouses} />
          ) : tab === "notifications" ? (
            <RemindersTab {...props} />
          ) : tab === "egg-logging" ? (
            <EggTab {...props} />
          ) : tab === "sales" ? (
            <SalesTab {...props} />
          ) : tab === "backup" ? (
            <BackupTab />
          ) : (
            <StockTab {...props} />
          )}
        </div>
      </div>
    </div>
  );
}

type SaveSection = (section: string, done: string, work: () => Promise<unknown>) => Promise<void>;
type TabProps = { data: SettingsView; saving: string | null; save: SaveSection };

function SaveButton({ section, saving, onClick, children }: { section: string; saving: string | null; onClick: () => void; children: ReactNode }) {
  return (
    <FormActions>
      <Button variant="accent" onClick={onClick} isLoading={saving === section} loadingText="Saving">
        {children}
      </Button>
    </FormActions>
  );
}

function FarmTab({ data, saving, save, onOpenHouses }: TabProps & { onOpenHouses: () => void }) {
  const [country, setCountry] = useState(data.country ?? "");
  const saved = data.country ?? "";
  const changed = country !== "" && country !== saved;

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const text = (name: string) => String(form.get(name) ?? "");
    void save("farm", "Farm information updated successfully!", () =>
      api.farmUpdate(text("name"), text("location"), parseInt(text("capacity"), 10) || 0),
    );
  };

  return (
    <>
      <Card title="Farm details">
        <form onSubmit={submit} className="space-y-6">
          <FormRow>
            <Input label="Farm name" name="name" defaultValue={data.farmName} required />
            <Input label="Town or city" name="location" defaultValue={data.location} required />
          </FormRow>
          <Input label="Birds the farm can hold" name="capacity" type="number" min="0" unit="birds" defaultValue={data.capacity} required />
          <FormActions>
            <Button type="submit" variant="accent" isLoading={saving === "farm"} loadingText="Saving">
              Save farm details
            </Button>
          </FormActions>
        </form>
      </Card>

      <Card title="Farm defaults" icon={<SlidersHorizontal className="h-5 w-5 text-fg-2" strokeWidth={1.75} />}>
        <FormSection title="Country and money" hint="Sales, expenses, reports and invoices are shown in your country's money.">
          {data.isFarmOwner ? (
            <>
              <SearchSelect
                label="Farm country"
                value={country}
                onChange={setCountry}
                placeholder="Select your country"
                searchPlaceholder="Search countries"
                emptyText="No country matches"
                options={COUNTRIES.map((c) => ({ value: c.code, label: c.name, description: c.currency }))}
                hint={
                  changed
                    ? `Money will be shown in ${currencyForCountry(country)}. Amounts already recorded keep their numbers; they are not converted.`
                    : "Plans are priced in Ghana cedis in Ghana and in US dollars elsewhere."
                }
              />
              <Button
                variant="outline"
                onClick={() => save("country", "Country saved!", () => api.farmCountry(country, currencyForCountry(country)))}
                isLoading={saving === "country"}
                loadingText="Saving"
                disabled={!changed}
              >
                Save country
              </Button>
            </>
          ) : (
            <p className="text-sm font-medium text-fg">{saved ? `${countryName(saved)} · ${currencyForCountry(saved)}` : "Not set"}</p>
          )}
        </FormSection>
      </Card>

      <Card title="Houses">
        <div className="space-y-4">
          <p className="text-sm text-fg-2">Add, rename or remove the houses your flocks live in.</p>
          <Button variant="outline" onClick={onOpenHouses}>
            <Plus className="h-4 w-4" strokeWidth={1.75} /> Manage houses
          </Button>
        </div>
      </Card>
    </>
  );
}

function RemindersTab({ data, saving, save }: TabProps) {
  const [eggs, setEggs] = useState(data.eggReminderTime);
  const [feed, setFeed] = useState(data.feedReminderTime);
  return (
    <Card title="Daily reminders" icon={<Bell className="h-5 w-5 text-fg-3" strokeWidth={1.75} />}>
      <div className="space-y-6">
        <p className="text-sm leading-6 text-fg-2">
          If nothing is recorded by these times, you get a reminder. While this app is open, it also shows as a Windows notification.
        </p>
        <FormRow>
          <Input
            label="Eggs collected by"
            type="time"
            leading={<Egg className="h-4 w-4" strokeWidth={1.75} />}
            value={eggs}
            onChange={(e) => setEggs(e.target.value)}
          />
          <Input
            label="Feeding recorded by"
            type="time"
            leading={<Wheat className="h-4 w-4" strokeWidth={1.75} />}
            value={feed}
            onChange={(e) => setFeed(e.target.value)}
          />
        </FormRow>
        <SaveButton
          section="reminders"
          saving={saving}
          onClick={() =>
            save("reminders", "Reminder times saved!", () =>
              api.farmSettingsUpdate({ eggRecordReminderTime: eggs, feedRecordReminderTime: feed }),
            )
          }
        >
          Save reminder times
        </SaveButton>
      </div>
    </Card>
  );
}

function EggTab({ data, saving, save }: TabProps) {
  const [eggs, setEggs] = useState(data.eggs);
  const set = (patch: Partial<typeof eggs>) => setEggs((cur) => ({ ...cur, ...patch }));
  return (
    <Card title="Recording eggs" icon={<Egg className="h-5 w-5 text-pos" strokeWidth={1.75} />}>
      <div className="space-y-6">
        <p className="text-sm leading-6 text-fg-2">How your team records eggs collected.</p>
        <div className="space-y-4">
          <Segmented
            label="Count eggs in"
            value={eggs.defaultEggUnit}
            onChange={(defaultEggUnit) => set({ defaultEggUnit })}
            options={[
              { value: "crate", label: "Crates" },
              { value: "individual", label: "Single eggs" },
            ]}
          />
          <Switch
            checked={eggs.allowEggUnitChange}
            onChange={(allowEggUnitChange) => set({ allowEggUnitChange })}
            label="Let workers switch between crates and single eggs"
          />
        </div>
        <div className="space-y-4">
          <Segmented
            label="Eggs are usually"
            value={eggs.defaultEggSortMode}
            onChange={(defaultEggSortMode) => set({ defaultEggSortMode })}
            options={[
              { value: "unsorted", label: "Not sorted" },
              { value: "sorted", label: "Sorted by size" },
            ]}
          />
          <Switch
            checked={eggs.allowEggSortModeChange}
            onChange={(allowEggSortModeChange) => set({ allowEggSortModeChange })}
            label="Let workers choose sorted or not each time"
          />
        </div>
        <SaveButton
          section="egg-logging"
          saving={saving}
          onClick={() =>
            save("egg-logging", "Egg logging defaults saved!", () =>
              api.farmSettingsUpdate({
                defaultEggUnit: eggs.defaultEggUnit,
                allowEggUnitChange: eggs.allowEggUnitChange,
                defaultEggSortMode: eggs.defaultEggSortMode,
                allowEggSortModeChange: eggs.allowEggSortModeChange,
              }),
            )
          }
        >
          Save egg settings
        </SaveButton>
      </div>
    </Card>
  );
}

function SalesTab({ data, saving, save }: TabProps) {
  const [batchOverride, setBatchOverride] = useState(data.allowBatchOverride);
  const [discounts, setDiscounts] = useState(data.allowWorkerDiscounts);
  const [type, setType] = useState(data.defaultDiscountType);
  return (
    <Card title="Sales" icon={<ShoppingCart className="h-5 w-5 text-fg-2" strokeWidth={1.75} />}>
      <div className="space-y-6">
        <p className="text-sm leading-6 text-fg-2">What workers may change when they record a sale.</p>
        <div className="divide-y divide-fg/[0.06]">
          <Switch
            checked={batchOverride}
            onChange={setBatchOverride}
            label="Choose which flock the eggs come from"
            hint="Otherwise the oldest eggs are sold first."
          />
          <Switch checked={discounts} onChange={setDiscounts} label="Give discounts" />
        </div>
        {discounts ? (
          <Segmented
            label="Workers can discount by"
            value={type}
            onChange={setType}
            options={[
              { value: "item", label: "Free items" },
              { value: "flat", label: "Amount" },
              { value: "percent", label: "Percent" },
            ]}
          />
        ) : null}
        <SaveButton
          section="sales"
          saving={saving}
          onClick={() => save("sales", "Sales settings saved!", () => api.salesSettingsUpdate(batchOverride, discounts, type))}
        >
          Save sales settings
        </SaveButton>
      </div>
    </Card>
  );
}

function StockTab({ data, saving, save }: TabProps) {
  return (
    <Card title="Low feed alerts" icon={<SettingsIcon className="h-5 w-5 text-fg-3" strokeWidth={1.75} />}>
      <div className="space-y-4">
        <p className="text-sm leading-6 text-fg-2">When a feed falls below this amount, you get a low-stock alert on your dashboard.</p>
        {data.feed.length === 0 ? (
          <p className="rounded-xl border border-dashed border-fg/[0.14] py-8 text-center text-sm text-fg-2">
            No feed in stock yet. Add feed under Inventory first.
          </p>
        ) : (
          <ul className="space-y-3">
            {data.feed.map((item) => (
              <StockRow key={item.id} item={item} saving={saving} save={save} />
            ))}
          </ul>
        )}
      </div>
    </Card>
  );
}

function StockRow({ item, saving, save }: { item: FeedLevelSetting; saving: string | null; save: SaveSection }) {
  const [level, setLevel] = useState(item.reorderLevel);
  return (
    <li className="flex items-end gap-3 rounded-xl border border-fg/[0.08] bg-tile p-4">
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-semibold text-fg">{item.itemName}</p>
        <p className="text-[13px] text-fg-3">
          {item.stockLevel} {item.unit} in stock now
        </p>
      </div>
      <div className="w-44">
        <Input label="Alert below" type="number" unit={item.unit || "units"} value={level} onChange={(e) => setLevel(e.target.value)} min={0} step={10} />
      </div>
      <Button
        variant="outline"
        aria-label={`Save alert level for ${item.itemName}`}
        onClick={() => save(item.id, "Reorder level saved!", () => api.reorderLevelUpdate(item.id, level))}
        isLoading={saving === item.id}
        loadingText="Saving"
        className="min-h-11"
      >
        <Save className="h-4 w-4" strokeWidth={1.75} />
        Save
      </Button>
    </li>
  );
}

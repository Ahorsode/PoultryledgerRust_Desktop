// Ports of poultry-pms src/app/dashboard/profile and team.
//
// Offline, the profile has no password to change and no server account to
// delete, and the team can be seen but not changed: inviting people, their
// roles and their access live on the server.

import { useState, type FormEvent, type ReactNode } from "react";
import { Building, Calendar, CloudOff, Download, FileText, Mail, Phone, Settings, Shield, ShieldCheck, User, UserCheck, Users } from "lucide-react";
import type { ProfileView } from "../bindings/ProfileView";
import { Card, PageState } from "../components/Card";
import { Button, Dialog, FormActions, FormNote, FormRow, Input } from "../components/ui";
import { useToast } from "../components/toast";
import { api, asCommandError, errorMessage } from "../lib/commands";
import { useLoad } from "../lib/use-load";

/** `formatRoleLabel`: "Finance Officer". */
export function roleLabel(role: string) {
  return role
    .split("_")
    .map((part) => part.charAt(0) + part.slice(1).toLowerCase())
    .join(" ");
}

export function ProfilePage({ onChanged }: { onChanged: () => void }) {
  const toast = useToast();
  const { data, error, reload } = useLoad(api.profile);
  const [editing, setEditing] = useState(false);
  const [exporting, setExporting] = useState(false);

  if (!data) {
    return (
      <div className="mx-auto max-w-4xl px-4 py-11">
        <PageState error={error} />
      </div>
    );
  }

  const download = async () => {
    setExporting(true);
    try {
      toast.success(`Your data was saved: ${await api.dataExport()}`);
    } catch (err) {
      toast.error(errorMessage(err));
    } finally {
      setExporting(false);
    }
  };
  const name = [data.firstname, data.middleName, data.surname].filter(Boolean).join(" ");

  return (
    <div className="mx-auto max-w-4xl space-y-7 px-4 py-11">
      <div className="flex items-center gap-6 rounded-xl border border-fg/[0.08] bg-card p-6">
        <div className="flex h-20 w-20 items-center justify-center rounded-full border border-fg/[0.08] bg-raised">
          <User className="h-8 w-8 text-fg-3" strokeWidth={1.5} />
        </div>
        <div className="flex-1 space-y-2">
          <div className="flex items-center gap-2">
            <h1 className="text-3xl font-semibold leading-tight text-fg">{name || "Farm user"}</h1>
            <span className="text-sm text-fg-2">{roleLabel(data.role)}</span>
          </div>
          {data.email ? (
            <p className="flex items-center gap-2 text-sm text-fg-2">
              <Mail className="h-4 w-4 text-fg-3" strokeWidth={1.5} /> {data.email}
            </p>
          ) : null}
          <p className="pt-1 font-mono text-xs text-fg-3">
            Member since {new Date(data.memberSince).toLocaleDateString(undefined, { month: "long", year: "numeric" })}
          </p>
        </div>
        <Button onClick={() => setEditing(true)} className="h-12 px-5">
          <Settings className="h-4 w-4" />
          Edit profile
        </Button>
      </div>

      <Card title="Farm organization" icon={<Building className="h-4 w-4 text-fg-2" />}>
        <dl className="space-y-4 pt-2">
          <Fact icon={<Building className="h-5 w-5 text-fg-2" />} label="Entity name" value={data.farmName} />
          <Fact icon={<Calendar className="h-5 w-5 text-fg-3" />} label="Location" value={data.farmLocation ?? "Not Specified"} />
        </dl>
      </Card>

      <Card title="Your data" icon={<FileText className="h-4 w-4" />}>
        <div className="flex items-center justify-between gap-3 pt-2">
          <div>
            <p className="font-medium text-fg">Download my data</p>
            <p className="text-sm text-fg/75">
              {data.isFarmOwner
                ? "A JSON file with your account details and every record of this farm."
                : "A JSON file with your account details. Farm records belong to the farm owner."}
            </p>
          </div>
          <Button onClick={download} isLoading={exporting} loadingText="Saving" className="h-11">
            <Download className="h-4 w-4" /> Download
          </Button>
        </div>
      </Card>

      <Dialog isOpen={editing} onOpenChange={setEditing} title="Edit your profile" description="Your name shows on records you add and on invoices.">
        <ProfileForm
          profile={data}
          onCancel={() => setEditing(false)}
          onSaved={() => {
            setEditing(false);
            void reload();
            onChanged();
          }}
        />
      </Dialog>
    </div>
  );
}

function Fact({ icon, label, value }: { icon: ReactNode; label: string; value: string }) {
  return (
    <div className="relative min-h-10 pl-[3.25rem]">
      <dt className="text-xs font-medium text-fg/70">
        <span className="absolute left-0 top-0 flex h-10 w-10 items-center justify-center rounded-md border border-fg/[0.08] bg-fg/[0.04]">{icon}</span>
        {label}
      </dt>
      <dd className="text-base font-medium text-fg">{value}</dd>
    </div>
  );
}

function ProfileForm({ profile, onCancel, onSaved }: { profile: ProfileView; onCancel: () => void; onSaved: () => void }) {
  const toast = useToast();
  const [v, setV] = useState({ firstname: profile.firstname, middleName: profile.middleName, surname: profile.surname });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<{ field: string | null; message: string } | null>(null);
  const field = (name: keyof typeof v) => ({
    value: v[name],
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => {
      setError(null);
      setV({ ...v, [name]: e.target.value });
    },
    error: error?.field === name ? error.message : null,
  });

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    try {
      await api.profileUpdate(v.firstname, v.middleName, v.surname);
      onSaved();
    } catch (err) {
      const failure = asCommandError(err);
      if (failure.field) setError(failure);
      else toast.error(failure.message);
      setSaving(false);
    }
  };

  return (
    <form onSubmit={submit} noValidate className="space-y-6">
      <FormRow>
        <Input label="First name" placeholder="e.g. Ama" required {...field("firstname")} />
        <Input label="Middle name" optional placeholder="e.g. Esi" {...field("middleName")} />
      </FormRow>
      <Input label="Surname" placeholder="e.g. Owusu" required {...field("surname")} />
      <FormActions>
        <Button variant="outline" onClick={onCancel} disabled={saving}>
          Cancel
        </Button>
        <Button type="submit" variant="accent" isLoading={saving} loadingText="Saving">
          Save changes
        </Button>
      </FormActions>
    </form>
  );
}

// ---------------------------------------------------------------- team

const ROLE_ICONS: Record<string, typeof Shield> = { OWNER: ShieldCheck, MANAGER: Shield, ACCOUNTANT: ShieldCheck, FINANCE_OFFICER: ShieldCheck };

export function TeamPage({ role }: { role: string }) {
  const { data, error } = useLoad(api.team);
  return (
    <div className="mx-auto max-w-7xl space-y-7 px-4 py-7">
      <div className="rounded-lg border border-fg/10 bg-fg/10 p-7">
        <h1 className="text-3xl font-semibold leading-tight text-fg">Team</h1>
        <p className="mt-2 text-sm text-fg-2">{role === "OWNER" ? "You are the farm owner" : `Your role: ${roleLabel(role).toLowerCase()}`}</p>
      </div>
      <FormNote>
        <span className="flex items-center gap-2">
          <CloudOff className="h-4 w-4 shrink-0 text-fg-3" strokeWidth={1.75} />
          You can see the team here. Inviting people and changing their access needs the web app until this computer can sync.
        </span>
      </FormNote>
      <Card title="Active members" icon={<Users className="h-5 w-5 text-fg-3" />}>
        {!data ? (
          <PageState error={error} />
        ) : (
          <ul className="space-y-3 pt-2">
            {data.map((member) => {
              const Icon = ROLE_ICONS[member.role] ?? UserCheck;
              return (
                <li key={member.userId} className="flex items-center justify-between gap-4 rounded-lg border border-fg/5 bg-fg/[0.04] p-4">
                  <div className="flex min-w-0 items-center gap-4">
                    <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-md border border-fg/[0.08] bg-fg/[0.04] text-lg font-medium text-fg">
                      {(member.name.charAt(0) || "U").toUpperCase()}
                    </div>
                    <div className="min-w-0">
                      <p className="truncate text-base font-medium text-fg">{member.name || "Team member"}</p>
                      <p className="mt-1 flex items-center gap-2 text-xs font-medium text-fg/70">
                        {member.phone ? (
                          <span className="inline-flex items-center gap-1 text-fg">
                            <Phone className="h-3 w-3" />
                            {member.phone}
                          </span>
                        ) : null}
                        {member.email || "No email on file"}
                      </p>
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-3">
                    {member.paused ? (
                      <span className="rounded-full border border-fg/[0.08] bg-fg/[0.04] px-2.5 py-1 text-xs font-medium text-fg">Paused</span>
                    ) : null}
                    <span className="flex items-center gap-1 rounded-full border border-fg/[0.08] bg-fg/[0.06] px-2.5 py-1 text-xs font-medium text-fg-2">
                      <Icon className="h-3 w-3" />
                      {roleLabel(member.role)}
                    </span>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </Card>
    </div>
  );
}

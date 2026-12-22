// Signing in: the web's AuthShell (logo, a short title and the form in one
// card), plus what only the desktop needs: working without an account.

import { useState } from "react";
import type { ReactNode } from "react";
import logo from "../assets/logo.png";
import { Button, FormError, Input } from "../components/ui";
import { api, errorMessage } from "../lib/commands";

function Shell({ title, children }: { title: string; children: ReactNode }) {
  return (
    <main className="flex min-h-screen items-center justify-center bg-page p-6 text-fg">
      <div className="w-full max-w-sm space-y-6">
        <div className="flex flex-col items-center gap-3 text-center">
          <img src={logo} alt="Poultry Ledger" className="h-14 w-14 rounded-xl object-cover" />
          <h1 className="text-2xl font-semibold">{title}</h1>
        </div>
        {children}
      </div>
    </main>
  );
}

/** Google's mark, as in the web's GoogleButton. */
const GoogleMark = () => (
    <svg viewBox="0 0 24 24" className="h-5 w-5" aria-hidden="true">
    <path
    fill="#4285F4"
    d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z"
    />
    <path
    fill="#34A853"
    d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z"
    />
    <path
    fill="#FBBC05"
    d="M5.84 14.1c-.22-.66-.35-1.36-.35-2.1s.13-1.44.35-2.1V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l3.66-2.83z"
    />
    <path
    fill="#EA4335"
    d="M12 5.38c1.62 0 3.06.56 4.21 1.66l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.83c.87-2.6 3.3-4.53 6.16-4.53z"
    />
    </svg>
);

function useSend() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const send = async (work: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, send };
}

export function SignInPage({ login, notice }: { login: string | null; notice: string | null }) {
  const { busy, error, send } = useSend();
  const [identifier, setIdentifier] = useState(login ?? "");
  const [password, setPassword] = useState("");
  /** The person is in their browser. */
  const [away, setAway] = useState(false);

  const withGoogle = async () => {
    setAway(true);
    // Its own cancelling is not a problem to report.
    await send(() => api.signInBrowser().catch((err) => (errorMessage(err) === "Signing in was cancelled" ? null : Promise.reject(err))));
    setAway(false);
  };

  if (away) {
    return (
      <Shell title="Continue in your browser">
        <div role="status" className="space-y-5 rounded-xl border border-fg/[0.08] bg-card p-6 text-center">
          <p className="text-sm text-fg-2">Sign in with Google in the page that just opened, then choose Connect. Your farm opens here by itself.</p>
          <Button variant="outline" className="w-full" onClick={() => void api.signInBrowserCancel()}>
            Cancel
          </Button>
        </div>
      </Shell>
    );
  }

  return (
    <Shell title="Sign in to Poultry Ledger">
      <form
        noValidate
        className="space-y-5 rounded-xl border border-fg/[0.08] bg-card p-6"
        onSubmit={(e) => {
          e.preventDefault();
          void send(() => api.signIn(identifier, password));
        }}
      >
        {notice ? (
          <p role="status" className="rounded-lg border border-yolk/30 bg-yolk/10 px-3 py-2.5 text-sm text-fg-2">
            {notice}
          </p>
        ) : null}
        <FormError>{error}</FormError>
        <Input
          label="Email or phone number"
          autoComplete="username"
          autoFocus={!login}
          value={identifier}
          onChange={(e) => setIdentifier(e.target.value)}
          disabled={busy}
        />
        <Input
          label="Password"
          type="password"
          autoComplete="current-password"
          autoFocus={Boolean(login)}
          hint="New to the team? Enter the invite code from the farm owner."
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          disabled={busy}
        />
        <Button type="submit" variant="accent" className="w-full" isLoading={busy} loadingText="Signing in">
          Sign in
        </Button>
        <div className="flex items-center gap-3" role="separator">
          <span className="h-px flex-1 bg-fg/[0.08]" />
          <span className="text-[13px] text-fg-3">or</span>
          <span className="h-px flex-1 bg-fg/[0.08]" />
        </div>
        <Button variant="outline" className="w-full" disabled={busy} onClick={() => void withGoogle()}>
          <GoogleMark />
          Continue with Google
        </Button>
      </form>
      <div className="space-y-2 text-center text-sm text-fg-2">
        <p>Use the same details as on the website.</p>
        <Button variant="outline" className="w-full" disabled={busy} onClick={() => void send(api.useLocal)}>
          Work without an account
        </Button>
        <p className="text-xs text-fg-3">Records made without an account stay on this computer and are not sent to the website.</p>
      </div>
    </Shell>
  );
}

/** The first sign-in with an invite code, like the web's change-password page. */
export function ChoosePasswordPage() {
  const { busy, error, send } = useSend();
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [differs, setDiffers] = useState(false);

  return (
    <Shell title="Choose your password">
      <form
        noValidate
        className="space-y-5 rounded-xl border border-fg/[0.08] bg-card p-6"
        onSubmit={(e) => {
          e.preventDefault();
          setDiffers(password !== again);
          if (password === again) void send(() => api.choosePassword(password));
        }}
      >
        <FormError>{error}</FormError>
        <Input
          label="New password"
          type="password"
          autoComplete="new-password"
          autoFocus
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          disabled={busy}
        />
        <Input
          label="New password again"
          type="password"
          autoComplete="new-password"
          value={again}
          onChange={(e) => setAgain(e.target.value)}
          error={differs ? "The two passwords are not the same" : null}
          disabled={busy}
        />
        <Button type="submit" variant="accent" className="w-full" isLoading={busy} loadingText="Saving">
          Save and open the farm
        </Button>
        <Button variant="outline" className="w-full" disabled={busy} onClick={() => void send(api.signOut)}>
          Cancel
        </Button>
      </form>
    </Shell>
  );
}

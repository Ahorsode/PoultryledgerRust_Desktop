// Which screen is due: signing in, choosing a password, or the farm.

import { useCallback, useEffect, useState } from "react";
import type { AccountState } from "./bindings/AccountState";
import App from "./App";
import { api, errorMessage } from "./lib/commands";
import { useAppEvent } from "./lib/events";
import { ChoosePasswordPage, SignInPage } from "./pages/SignIn";

export default function Root() {
  const [account, setAccount] = useState<AccountState | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api.accountState().then(setAccount, (err) => setError(errorMessage(err)));
  }, []);
  useEffect(load, [load]);
  useAppEvent("account-changed", load);

  if (error) return <main className="min-h-screen bg-page p-10 text-sm text-neg">{error}</main>;
  if (!account) return <main className="min-h-screen bg-page p-10 text-fg-3">Opening the local database…</main>;
  if (account.screen === "signIn") return <SignInPage login={account.login} notice={account.notice} />;
  if (account.screen === "choosePassword") return <ChoosePasswordPage />;
  // Another account or farm starts with nothing left over from the last one.
  return <App key={`${account.login}|${account.name}|${account.farmId}`} account={account} />;
}

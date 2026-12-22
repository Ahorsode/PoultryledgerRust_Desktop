// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { AccountState } from "../bindings/AccountState";
import type { SyncStatus } from "../bindings/SyncStatus";
import { ToastProvider } from "../components/toast";
import Root from "../Root";
import { ago, changeLabel, SyncCorner, SyncDialog } from "./SyncPanel";

const invoke = vi.hoisted(() => vi.fn());
const events = vi.hoisted(() => new Map<string, () => void>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: () => void) => {
    events.set(name, handler);
    return Promise.resolve(() => events.delete(name));
  },
}));

const account: AccountState = {
  screen: "app",
  notice: null,
  name: "Ama Owusu",
  login: "ama@example.com",
  farms: [{ id: "f1", name: "Sunrise Farm" }],
  farmId: "f1",
};
const sync: SyncStatus = {
  online: true,
  syncing: false,
  outbox: { pending: 0, rejected: 0 },
  lastSyncedAt: null,
  problem: null,
  needsSignIn: false,
  waitingForUpdate: false,
  loaded: true,
  loading: 0,
  readOnly: null,
};

let answers: Record<string, unknown>;
beforeEach(() => {
  answers = {};
  invoke.mockReset().mockImplementation(async (name: string) => {
    const answer = answers[name] ?? null;
    if (answer instanceof Error) throw { message: answer.message, field: null };
    return answer;
  });
});
afterEach(cleanup);

describe("signing in", () => {
  it("sends what was typed, and shows why it did not work", async () => {
    answers.account_state = { ...account, screen: "signIn", name: null, farms: [], farmId: null };
    answers.sign_in = new Error("The email, phone number or password is not right");
    const user = userEvent.setup();
    render(<Root />);
    const login = await screen.findByLabelText<HTMLInputElement>(/Email or phone/);
    expect(login.value).toBe("ama@example.com");
    await user.type(screen.getByLabelText(/^Password/), "wrong");
    await user.click(screen.getByRole("button", { name: "Sign in" }));
    expect(invoke).toHaveBeenCalledWith("sign_in", { identifier: "ama@example.com", password: "wrong" });
    expect(await screen.findByText("The email, phone number or password is not right")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Work without an account" }));
    expect(invoke).toHaveBeenCalledWith("use_local");
  });

  it("waits for the browser after Continue with Google, and can be called off", async () => {
    answers.account_state = { ...account, screen: "signIn", login: null, name: null, farms: [], farmId: null };
    let fail: (reason: unknown) => void = () => {};
    const quick = invoke.getMockImplementation()!;
    invoke.mockImplementation((name: string) =>
      name === "sign_in_browser" ? new Promise((_, reject) => (fail = reject)) : quick(name),
    );
    const user = userEvent.setup();
    render(<Root />);
    await user.click(await screen.findByRole("button", { name: "Continue with Google" }));
    expect(screen.getByRole("heading", { name: "Continue in your browser" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(invoke).toHaveBeenCalledWith("sign_in_browser_cancel");
    fail({ message: "Signing in was cancelled", field: null });
    expect(await screen.findByRole("heading", { name: "Sign in to Poultry Ledger" })).toBeTruthy();
    expect(screen.queryByText("Signing in was cancelled")).toBeNull();

    await user.click(screen.getByRole("button", { name: "Continue with Google" }));
    fail({ message: "Signing in took too long. Try again.", field: null });
    expect(await screen.findByText("Signing in took too long. Try again.")).toBeTruthy();
  });

  it("says why the app signed someone out, and moves on when told", async () => {
    answers.account_state = { ...account, screen: "signIn", notice: "Your password was changed. 2 changes could not be sent." };
    render(<Root />);
    expect((await screen.findByRole("status")).textContent).toContain("2 changes could not be sent");
    answers.account_state = { ...account, screen: "choosePassword" };
    events.get("account-changed")!();
    expect(await screen.findByRole("heading", { name: "Choose your password" })).toBeTruthy();
  });

  it("asks for a new password twice", async () => {
    answers.account_state = { ...account, screen: "choosePassword" };
    const user = userEvent.setup();
    render(<Root />);
    await user.type(await screen.findByLabelText("New password"), "Hens-and-eggs-42");
    await user.type(screen.getByLabelText("New password again"), "Hens-and-eggs-43");
    await user.click(screen.getByRole("button", { name: "Save and open the farm" }));
    expect(screen.getByText("The two passwords are not the same")).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith("choose_password", expect.anything());
    await user.clear(screen.getByLabelText("New password again"));
    await user.type(screen.getByLabelText("New password again"), "Hens-and-eggs-42");
    await user.click(screen.getByRole("button", { name: "Save and open the farm" }));
    expect(invoke).toHaveBeenCalledWith("choose_password", { password: "Hens-and-eggs-42" });
  });
});

describe("sync status", () => {
  const corner = (over: Partial<SyncStatus>, local = false) => {
    cleanup();
    render(<SyncCorner sync={{ ...sync, ...over }} local={local} version="0.1.0" onOpen={() => {}} />);
    return screen.getByRole("button").textContent;
  };

  it("says the most important thing first", () => {
    expect(corner({})).toContain("In sync");
    expect(corner({ outbox: { pending: 2, rejected: 0 } })).toContain("Changes waiting2 changes waiting to be sent");
    expect(corner({ online: false, outbox: { pending: 1, rejected: 0 } })).toContain("Offline1 change waiting to be sent");
    expect(corner({ problem: "x", outbox: { pending: 0, rejected: 2 } })).toContain("Could not sync2 changes refused");
    expect(corner({ needsSignIn: true, online: false })).toContain("Sign in again to sync");
    expect(corner({}, true)).toContain("This computer onlyNot sent to the website");
  });

  it("words times and changes plainly", () => {
    const now = Date.parse("2026-12-22T12:00:00Z");
    expect(ago("2026-12-22T11:59:40Z", now)).toBe("just now");
    expect(ago("2026-12-22T11:15:00Z", now)).toBe("45 min ago");
    expect(ago("2026-12-22T09:00:00Z", now)).toBe("3 h ago");
    expect(changeLabel("flock.create")).toBe("Flock added");
    expect(changeLabel("weight.log")).toBe("Weight saved");
    expect(changeLabel("something.new")).toBe("Record saved");
  });

  it("lists refused changes, and warns before leaving unsent ones", async () => {
    answers.sync_issues = [{ mutationId: "m1", name: "flock.create", createdAt: "2026-12-22T09:00:00.000Z", reason: "The house was deleted on another device" }];
    const user = userEvent.setup();
    render(
      <ToastProvider>
        <SyncDialog isOpen onClose={() => {}} sync={{ ...sync, waitingForUpdate: true, outbox: { pending: 3, rejected: 1 } }} account={account} />
      </ToastProvider>,
    );
    const refused = await screen.findByRole("region", { name: "Refused changes" });
    expect(within(refused).getByText("The house was deleted on another device")).toBeTruthy();
    answers.sync_issues = [];
    await user.click(within(refused).getByRole("button", { name: "Remove from the list: Flock added" }));
    expect(invoke).toHaveBeenCalledWith("sync_issue_dismiss", { mutationId: "m1" });
    await waitFor(() => expect(screen.queryByRole("region", { name: "Refused changes" })).toBeNull());

    expect(screen.getByText(/go out after it is updated/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Sign out" }));
    expect(invoke).not.toHaveBeenCalledWith("sign_out");
    const ask = screen.getByRole("dialog", { name: "Sign out now?" });
    expect(within(ask).getByText(/3 changes not sent yet/)).toBeTruthy();
    await user.click(within(ask).getByRole("button", { name: "Sign out" }));
    expect(invoke).toHaveBeenCalledWith("sign_out");
  });
});

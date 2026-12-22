//! Signing in and out, with and without internet, and which records are open.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use pl_auth::accounts::OfflineError;
use pl_auth::browser::{BrowserSignIn, PATIENCE};
use pl_auth::vault::Vault;
use pl_auth::{computer, license, password, Account, Accounts, FarmEntry};
use pl_domain::time;
use pl_sync::api::{HttpServer, SignedIn};
use pl_sync::{ApiError, Server, Session};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use ts_rs::TS;

use crate::commands::{CommandError, Res};
use crate::{dev_setting, open_account, open_local, syncing, AppState};

const WEBSITE: &str = match option_env!("PL_API_BASE_URL") {
    Some(url) => url,
    None => "https://www.poultryledger.com",
};
/// Checks the licences the server signs; set when the app is built for release.
const LICENSE_KEY: Option<&str> = option_env!("PL_LICENSE_PUBLIC_KEY");

pub struct SignIn {
    accounts: Mutex<Accounts>,
    vault: Vault,
    website: String,
    server: HttpServer,
    /// Goes up when a browser sign-in is started or cancelled; an older one stops.
    browser_turn: AtomicU64,
    /// Someone signed in with an invite code and still has to choose a password.
    choosing: Mutex<Option<Choosing>>,
    /// Signed in without internet: used once, as soon as the server answers.
    later: Mutex<Option<Later>>,
    /// Why the person is on the sign-in screen, if not by their own choice.
    notice: Mutex<Option<String>>,
}

struct Choosing {
    answer: SignedIn,
}

struct Later {
    user_id: String,
    identifier: String,
    password: String,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SignIn {
    pub fn load(data_dir: &Path) -> Self {
        let website = dev_setting("PL_API_BASE_URL").unwrap_or_else(|| WEBSITE.to_owned());
        // Development folders keep their tokens apart from the installed app's.
        let scope = dev_setting("POULTRY_LEDGER_DATA_DIR").unwrap_or_default();
        Self {
            accounts: Mutex::new(Accounts::load(data_dir)),
            vault: Vault::new(&scope),
            server: HttpServer::new(&website),
            website,
            browser_turn: AtomicU64::new(0),
            choosing: Mutex::new(None),
            later: Mutex::new(None),
            notice: Mutex::new(None),
        }
    }

    pub fn accounts(&self) -> MutexGuard<'_, Accounts> {
        lock(&self.accounts)
    }

    pub fn server(&self) -> &dyn Server {
        &self.server
    }

    fn keep(&self, user_id: &str) -> pl_sync::session::Keep {
        let (vault, user_id) = (self.vault.clone(), user_id.to_owned());
        Box::new(move |token| vault.save(&user_id, token))
    }

    /// The session from the last time the app was open.
    pub fn resume(&self, user_id: &str) -> Option<Session> {
        let token = self.vault.load(user_id)?;
        Some(Session::resume(token, self.keep(user_id)))
    }

    /// Finishes a sign-in that was made without internet. None when there is
    /// none to finish: the person has to type the password.
    pub fn finish_later(&self, user_id: &str) -> Option<Result<(Session, SignedIn), ApiError>> {
        let (identifier, password) = lock(&self.later)
            .as_ref()
            .filter(|l| l.user_id == user_id)
            .map(|l| (l.identifier.clone(), l.password.clone()))?;
        let answer = login(&self.server, &identifier, &password);
        if !matches!(answer, Err(ApiError::Offline)) {
            *lock(&self.later) = None;
        }
        Some(answer.map(|answer| {
            let session =
                Session::start(&answer.tokens, self.keep(user_id)).unwrap_or_else(|error| {
                    tracing::error!(%error, "the sign-in could not be stored");
                    Session::resume(answer.tokens.refresh_token.clone(), self.keep(user_id))
                });
            (session, answer)
        }))
    }

    pub fn forget_token(&self, user_id: &str) {
        self.vault.forget(user_id);
    }
}

fn hardware_id() -> String {
    dev_setting("PL_HARDWARE_ID")
        .or_else(computer::hardware_id)
        .unwrap_or_else(computer::name)
}

fn login(server: &dyn Server, identifier: &str, password: &str) -> Result<SignedIn, ApiError> {
    server.login(identifier, password, &hardware_id(), &computer::name())
}

pub fn read_only(farm: &FarmEntry) -> Option<&'static str> {
    let key = dev_setting("PL_LICENSE_PUBLIC_KEY").or(LICENSE_KEY.map(str::to_owned))?;
    match license::read(&farm.license, &key) {
        Some(license) => license.read_only(&time::now()),
        None => {
            tracing::warn!(farm = %farm.id, "the licence is not signed by the server");
            None
        }
    }
}

fn farms(answer: &SignedIn) -> Vec<FarmEntry> {
    answer
        .farms
        .iter()
        .map(|f| FarmEntry {
            id: f.id.clone(),
            name: f.name.clone(),
            role: f.role.clone(),
            is_owner: f.is_owner,
            license: f.license.clone(),
        })
        .collect()
}

/// Brings the kept account up to date with what the server says about it.
fn describe(known: Option<&Account>, answer: &SignedIn) -> Account {
    let farms = farms(answer);
    let farm_id = known
        .map(|k| k.farm_id.clone())
        .filter(|id| farms.iter().any(|f| f.id == *id))
        .or_else(|| farms.first().map(|f| f.id.clone()))
        .unwrap_or_default();
    Account {
        user_id: answer.user.id.clone(),
        first_name: answer.user.firstname.clone(),
        surname: answer.user.surname.clone(),
        email: answer.user.email.clone(),
        phone: answer.user.phone_number.clone(),
        password_hash: known.and_then(|k| k.password_hash.clone()),
        farms,
        farm_id,
    }
}

fn storage(error: impl std::fmt::Display) -> CommandError {
    tracing::error!(%error, "the sign-in could not be stored");
    CommandError::msg("Something went wrong saving on this computer. Try again.")
}

/// Opens the account's records in place of whatever is open.
fn open(app: &AppHandle, state: &AppState, account: Account, session: Option<Session>) -> Res<()> {
    let folder = state.sign_in.accounts().folder(&account.user_id);
    let opened = open_account(folder, &account).map_err(|e| {
        tracing::error!(error = %format!("{e:#}"), "opening an account failed");
        CommandError::msg(
            "Your records could not be opened. They have not been changed or deleted.",
        )
    })?;
    let user_id = account.user_id.clone();
    state.sign_in.accounts().enter(account).map_err(storage)?;
    *lock(&state.sign_in.notice) = None;
    *state.open() = Some(opened);
    state.sync.set_session(session.map(|s| (user_id, s)));
    let _ = app.emit(syncing::ACCOUNT, ());
    Ok(())
}

/// Called after a session was renewed: names, rights and licences may be new.
pub fn account_news(state: &AppState, user_id: &str, answer: &SignedIn) {
    let mut accounts = state.sign_in.accounts();
    let known = accounts
        .all()
        .iter()
        .find(|a| a.user_id == user_id)
        .cloned();
    let account = describe(known.as_ref(), answer);
    if known.as_ref() == Some(&account) {
        return;
    }
    let limit = account.farm().map(read_only);
    if let Err(error) = accounts.update(account) {
        tracing::error!(%error, "the account could not be updated");
    }
    drop(accounts);
    if let (Some(limit), Some(open)) = (limit, state.open().as_mut()) {
        if open.account.as_deref() == Some(user_id) {
            open.store.set_read_only(limit);
        }
    }
}

/// The server withdrew this sign-in. Unsent changes stay in the account's own
/// database and go out if the person can sign in again.
pub fn end_sign_in(app: &AppHandle, state: &AppState, user_id: &str, reason: &str) {
    let unsent = state
        .open()
        .take()
        .and_then(|o| pl_store::outbox::counts(o.store.conn(), &o.profile.farm_id).ok())
        .map_or(0, |c| c.pending);
    let mut accounts = state.sign_in.accounts();
    if let Err(error) = accounts
        .require_online(user_id)
        .and_then(|()| accounts.leave())
    {
        tracing::error!(%error, "signing out could not be stored");
    }
    drop(accounts);
    state.sign_in.forget_token(user_id);
    state.sync.set_session(None);
    let kept = match unsent {
        0 => String::new(),
        1 => " One change could not be sent; it is kept on this computer.".to_owned(),
        n => format!(" {n} changes could not be sent; they are kept on this computer."),
    };
    *lock(&state.sign_in.notice) = Some(format!("{reason}{kept}"));
    let _ = app.emit(syncing::ACCOUNT, ());
}

// ---------------------------------------------------------------- commands

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FarmChoice {
    pub id: String,
    pub name: String,
}

/// Which screen to show, and for whom.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountState {
    #[ts(type = "\"app\" | \"signIn\" | \"choosePassword\"")]
    pub screen: String,
    /// Set when the app itself went to the sign-in screen.
    pub notice: Option<String>,
    /// The signed-in person; None in local mode.
    pub name: Option<String>,
    /// What they sign in with, or the last one who did.
    pub login: Option<String>,
    pub farms: Vec<FarmChoice>,
    pub farm_id: Option<String>,
}

#[tauri::command]
pub fn account_state(state: State<'_, AppState>) -> AccountState {
    let choosing = lock(&state.sign_in.choosing).is_some();
    let is_open = state.open().is_some();
    let accounts = state.sign_in.accounts();
    let active = accounts.active();
    AccountState {
        screen: match (choosing, is_open) {
            (true, _) => "choosePassword",
            (false, true) => "app",
            (false, false) => "signIn",
        }
        .to_owned(),
        notice: lock(&state.sign_in.notice).clone(),
        name: active.map(Account::display_name),
        login: active
            .or(accounts.all().last())
            .and_then(Account::login)
            .map(str::to_owned),
        farms: active
            .map(|a| &a.farms[..])
            .unwrap_or_default()
            .iter()
            .map(|f| FarmChoice {
                id: f.id.clone(),
                name: f.name.clone(),
            })
            .collect(),
        farm_id: active.map(|a| a.farm_id.clone()),
    }
}

/// Signs in with the server or, when it cannot be reached, with the password
/// used last time on this computer.
#[tauri::command(async)]
pub fn sign_in(
    app: AppHandle,
    state: State<'_, AppState>,
    identifier: String,
    password: String,
) -> Res<()> {
    let identifier = identifier.trim();
    if identifier.is_empty() || password.is_empty() {
        return Err(CommandError::msg(
            "Enter your email or phone number, and your password",
        ));
    }
    match login(state.sign_in.server(), identifier, &password) {
        Ok(answer) if answer.user.must_change_password => {
            *lock(&state.sign_in.choosing) = Some(Choosing { answer });
            let _ = app.emit(syncing::ACCOUNT, ());
            Ok(())
        }
        Ok(answer) => finish(&app, &state, &answer, Some(&password)),
        Err(ApiError::Offline) => {
            let account = state
                .sign_in
                .accounts()
                .check_offline(identifier, &password)
                .cloned()
                .map_err(|e: OfflineError| CommandError::msg(e.to_string()))?;
            *lock(&state.sign_in.later) = Some(Later {
                user_id: account.user_id.clone(),
                identifier: identifier.to_owned(),
                password,
            });
            open(&app, &state, account, None)
        }
        Err(e) => Err(CommandError::msg(e.to_string())),
    }
}

/// `password` is None after signing in through the browser; one that was used
/// here before then still works without internet.
fn finish(app: &AppHandle, state: &AppState, answer: &SignedIn, password: Option<&str>) -> Res<()> {
    let known = state
        .sign_in
        .accounts()
        .all()
        .iter()
        .find(|a| a.user_id == answer.user.id)
        .cloned();
    let mut account = describe(known.as_ref(), answer);
    if let Some(password) = password {
        account.password_hash = password::hash(password);
    }
    let keep = state.sign_in.keep(&account.user_id);
    let session = Session::start(&answer.tokens, keep).map_err(storage)?;
    open(app, state, account, Some(session))
}

/// "Continue with Google": the website signs the person in, in their own
/// browser, and hands this computer a one-time code. Answers when that is done.
#[tauri::command(async)]
pub fn sign_in_browser(app: AppHandle, state: State<'_, AppState>) -> Res<()> {
    let turn = state.sign_in.browser_turn.fetch_add(1, Ordering::SeqCst) + 1;
    let failed = |e: pl_auth::browser::BrowserError| CommandError::msg(e.to_string());
    let browser = BrowserSignIn::start().map_err(failed)?;
    let url = browser
        .url(&state.sign_in.website, &computer::name())
        .map_err(failed)?;
    // Development builds can be driven by a test instead of a browser.
    match dev_setting("PL_BROWSER_FILE") {
        Some(file) => std::fs::write(file, &url).map_err(storage)?,
        None => {
            use tauri_plugin_opener::OpenerExt;
            app.opener().open_url(&url, None::<&str>).map_err(|error| {
                tracing::error!(%error, "opening the browser failed");
                CommandError::msg("Your browser could not be opened")
            })?;
        }
    }
    let code = browser
        .wait(PATIENCE, || {
            state.sign_in.browser_turn.load(Ordering::SeqCst) != turn
        })
        .map_err(failed)?;
    let answer = state
        .sign_in
        .server()
        .exchange(&code, &browser.verifier, &hardware_id(), &computer::name())
        .map_err(|e| CommandError::msg(e.to_string()))?;
    finish(&app, &state, &answer, None)?;
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn sign_in_browser_cancel(state: State<'_, AppState>) {
    state.sign_in.browser_turn.fetch_add(1, Ordering::SeqCst);
}

/// The first sign-in with an invite code.
#[tauri::command(async)]
pub fn choose_password(app: AppHandle, state: State<'_, AppState>, password: String) -> Res<()> {
    let Some(mut answer) = lock(&state.sign_in.choosing)
        .as_ref()
        .map(|c| c.answer.clone())
    else {
        return Err(CommandError::msg("Sign in again"));
    };
    answer.tokens = state
        .sign_in
        .server()
        .change_password(&answer.tokens.access_token, &password)
        .map_err(|e| CommandError::msg(e.to_string()))?;
    *lock(&state.sign_in.choosing) = None;
    finish(&app, &state, &answer, Some(&password))
}

/// Back to the sign-in screen. Records and unsent changes stay on this computer.
#[tauri::command]
pub fn sign_out(app: AppHandle, state: State<'_, AppState>) -> Res<()> {
    let user_id = state.open().take().and_then(|o| o.account);
    *lock(&state.sign_in.choosing) = None;
    *lock(&state.sign_in.later) = None;
    state.sign_in.accounts().leave().map_err(storage)?;
    state.sync.set_session(None);
    if let Some(user_id) = user_id {
        let token = state.sign_in.vault.load(&user_id);
        state.sign_in.forget_token(&user_id);
        if let Some(token) = token {
            // The server is told if it can be; signing out does not wait for it.
            let app = app.clone();
            std::thread::spawn(move || {
                use tauri::Manager;
                let state = app.state::<AppState>();
                if let Err(error) = state.sign_in.server().logout(&token) {
                    tracing::info!(%error, "the server was not told about signing out");
                }
            });
        }
    }
    let _ = app.emit(syncing::ACCOUNT, ());
    Ok(())
}

/// Works without an account; these records are never sent anywhere.
#[tauri::command]
pub fn use_local(app: AppHandle, state: State<'_, AppState>) -> Res<()> {
    let opened = open_local(state.data_dir.clone()).map_err(|e| {
        tracing::error!(error = %format!("{e:#}"), "opening the local records failed");
        CommandError::msg(
            "Your records could not be opened. They have not been changed or deleted.",
        )
    })?;
    *lock(&state.sign_in.choosing) = None;
    *lock(&state.sign_in.notice) = None;
    state.sign_in.accounts().use_local().map_err(storage)?;
    state.sync.set_session(None);
    *state.open() = Some(opened);
    let _ = app.emit(syncing::ACCOUNT, ());
    Ok(())
}

/// Opens another of the person's farms.
#[tauri::command]
pub fn farm_open(app: AppHandle, state: State<'_, AppState>, farm_id: String) -> Res<()> {
    let account = {
        let accounts = state.sign_in.accounts();
        accounts
            .active()
            .filter(|a| a.farms.iter().any(|f| f.id == farm_id))
            .cloned()
    };
    let mut account = account.ok_or_else(|| CommandError::msg("You cannot open this farm"))?;
    account.farm_id = farm_id;
    // One connection to a database at a time.
    *state.open() = None;
    open(&app, &state, account, None)
}

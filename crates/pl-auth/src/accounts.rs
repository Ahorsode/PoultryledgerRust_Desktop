//! The accounts that have signed in on this computer, in `accounts.json` in
//! the app data folder. Each has its own folder with its own database.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::password;

const FILE: &str = "accounts.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmEntry {
    pub id: String,
    pub name: String,
    pub role: String,
    pub is_owner: bool,
    /// As the server signed it.
    pub license: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub user_id: String,
    pub first_name: Option<String>,
    pub surname: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    /// argon2id; None when signing in needs the server (its rights were withdrawn).
    pub password_hash: Option<String>,
    pub farms: Vec<FarmEntry>,
    pub farm_id: String,
}

impl Account {
    pub fn display_name(&self) -> String {
        let name = [self.first_name.as_deref(), self.surname.as_deref()]
            .into_iter()
            .flatten()
            .filter(|n| !n.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if name.is_empty() {
            self.login().unwrap_or("Account").to_owned()
        } else {
            name
        }
    }

    /// What the person signs in with.
    pub fn login(&self) -> Option<&str> {
        self.email.as_deref().or(self.phone.as_deref())
    }

    pub fn farm(&self) -> Option<&FarmEntry> {
        self.farms.iter().find(|f| f.id == self.farm_id)
    }

    fn answers_to(&self, identifier: &str) -> bool {
        if identifier.contains('@') {
            return self
                .email
                .as_deref()
                .is_some_and(|e| e.eq_ignore_ascii_case(identifier.trim()));
        }
        // "024 123 4567" and "+233241234567" are the same phone.
        let tail = |phone: &str| -> String {
            let digits: Vec<char> = phone.chars().filter(char::is_ascii_digit).collect();
            digits[digits.len().saturating_sub(9)..].iter().collect()
        };
        let typed = tail(identifier);
        typed.len() == 9 && self.phone.as_deref().is_some_and(|p| tail(p) == typed)
    }
}

/// Why signing in without internet did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OfflineError {
    #[error("There is no internet. The first sign-in on this computer needs it.")]
    NeverHere,
    /// A Google account, or one whose rights were withdrawn: there is no password to check here.
    #[error("There is no internet, and signing in to this account needs it.")]
    NeedsServer,
    #[error("The email, phone number or password is not right")]
    Wrong,
}

#[derive(Debug, Default)]
pub struct Accounts {
    dir: PathBuf,
    data: Data,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Data {
    /// Who is signed in; None in local mode and after signing out.
    active: Option<String>,
    /// Signed out on purpose or by the server: show the sign-in screen at start.
    signed_out: bool,
    accounts: Vec<Account>,
}

impl Accounts {
    /// An unreadable list is kept aside; people sign in again.
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let data = match std::fs::read(&path) {
            Err(_) => Data::default(),
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                tracing::error!(%error, "the list of accounts could not be read");
                let _ = std::fs::rename(&path, path.with_extension("damaged.json"));
                Data::default()
            }),
        };
        Self {
            dir: dir.to_owned(),
            data,
        }
    }

    /// Written beside the old one and then swapped, so a power cut leaves one of them whole.
    fn save(&self) -> std::io::Result<()> {
        let part = self.dir.join("accounts.part");
        std::fs::write(&part, serde_json::to_vec_pretty(&self.data)?)?;
        std::fs::rename(part, self.dir.join(FILE))
    }

    /// The folder of an account's database, backups included.
    pub fn folder(&self, user_id: &str) -> PathBuf {
        let safe: String = user_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join("accounts").join(safe)
    }

    pub fn all(&self) -> &[Account] {
        &self.data.accounts
    }

    pub fn active(&self) -> Option<&Account> {
        let id = self.data.active.as_deref()?;
        self.data.accounts.iter().find(|a| a.user_id == id)
    }

    pub fn signed_out(&self) -> bool {
        self.data.signed_out
    }

    /// Signs an account in, new or known.
    pub fn enter(&mut self, account: Account) -> std::io::Result<()> {
        self.data.active = Some(account.user_id.clone());
        self.data.signed_out = false;
        self.update(account)
    }

    pub fn update(&mut self, account: Account) -> std::io::Result<()> {
        match self
            .data
            .accounts
            .iter_mut()
            .find(|a| a.user_id == account.user_id)
        {
            Some(known) => *known = account,
            None => self.data.accounts.push(account),
        }
        self.save()
    }

    /// Back to the sign-in screen; the account and its records stay here.
    pub fn leave(&mut self) -> std::io::Result<()> {
        self.data.active = None;
        self.data.signed_out = true;
        self.save()
    }

    /// Opens the app without an account.
    pub fn use_local(&mut self) -> std::io::Result<()> {
        self.data.active = None;
        self.data.signed_out = false;
        self.save()
    }

    /// The server withdrew this sign-in: the next one has to be online.
    pub fn require_online(&mut self, user_id: &str) -> std::io::Result<()> {
        if let Some(a) = self.data.accounts.iter_mut().find(|a| a.user_id == user_id) {
            a.password_hash = None;
        }
        self.save()
    }

    pub fn check_offline(&self, identifier: &str, secret: &str) -> Result<&Account, OfflineError> {
        let account = self
            .data
            .accounts
            .iter()
            .find(|a| a.answers_to(identifier))
            .ok_or(OfflineError::NeverHere)?;
        let hash = account
            .password_hash
            .as_deref()
            .ok_or(OfflineError::NeedsServer)?;
        if password::matches(secret, hash) {
            Ok(account)
        } else {
            Err(OfflineError::Wrong)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pl-accounts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn ama() -> Account {
        Account {
            user_id: "u1".into(),
            first_name: Some("Ama".into()),
            surname: Some("Owusu".into()),
            email: Some("ama@example.com".into()),
            phone: Some("+233241234567".into()),
            password_hash: password::hash("secret-1"),
            ..Account::default()
        }
    }

    #[test]
    fn remembers_who_is_signed_in() {
        let dir = folder("remember");
        let mut accounts = Accounts::load(&dir);
        assert!(accounts.active().is_none() && !accounts.signed_out());
        accounts.enter(ama()).unwrap();
        let mut again = Accounts::load(&dir);
        assert_eq!(again.active().unwrap().display_name(), "Ama Owusu");
        again.leave().unwrap();
        let again = Accounts::load(&dir);
        assert!(again.active().is_none() && again.signed_out());
        assert_eq!(again.all().len(), 1);
        assert!(!std::fs::read_to_string(dir.join(FILE))
            .unwrap()
            .contains("secret-1"));
    }

    #[test]
    fn offline_sign_in_needs_the_same_password_as_last_time() {
        let mut accounts = Accounts::load(&folder("offline"));
        accounts.enter(ama()).unwrap();
        for typed in [
            "ama@example.com",
            " AMA@Example.com ",
            "+233241234567",
            "024 123 4567",
        ] {
            assert!(accounts.check_offline(typed, "secret-1").is_ok(), "{typed}");
        }
        assert_eq!(
            accounts.check_offline("ama@example.com", "x"),
            Err(OfflineError::Wrong)
        );
        assert_eq!(
            accounts.check_offline("kofi@example.com", "x"),
            Err(OfflineError::NeverHere)
        );
        assert_eq!(
            accounts.check_offline("4567", "secret-1"),
            Err(OfflineError::NeverHere)
        );
        accounts.require_online("u1").unwrap();
        assert_eq!(
            accounts.check_offline("ama@example.com", "secret-1"),
            Err(OfflineError::NeedsServer)
        );
    }

    #[test]
    fn a_damaged_list_is_set_aside() {
        let dir = folder("damaged");
        std::fs::write(dir.join(FILE), "{ half").unwrap();
        assert!(Accounts::load(&dir).all().is_empty());
        assert!(dir.join("accounts.damaged.json").exists());
    }

    #[test]
    fn folders_stay_inside_the_app() {
        let accounts = Accounts::load(Path::new("data"));
        assert_eq!(
            accounts.folder("../../x"),
            Path::new("data").join("accounts").join("______x")
        );
    }
}

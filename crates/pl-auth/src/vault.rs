//! Refresh tokens live in the Windows Credential Manager, not in a file.

/// `scope` keeps development data folders apart from the real one.
#[derive(Clone)]
pub struct Vault {
    service: String,
}

impl Vault {
    pub fn new(scope: &str) -> Self {
        let service = if scope.is_empty() {
            "Poultry Ledger Desktop".to_owned()
        } else {
            format!("Poultry Ledger Desktop ({scope})")
        };
        Self { service }
    }

    fn entry(&self, user_id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&self.service, user_id).map_err(|e| e.to_string())
    }

    pub fn save(&self, user_id: &str, token: &str) -> Result<(), String> {
        self.entry(user_id)?
            .set_password(token)
            .map_err(|e| e.to_string())
    }

    pub fn load(&self, user_id: &str) -> Option<String> {
        self.entry(user_id).ok()?.get_password().ok()
    }

    pub fn forget(&self, user_id: &str) {
        if let Ok(entry) = self.entry(user_id) {
            let _ = entry.delete_credential();
        }
    }
}

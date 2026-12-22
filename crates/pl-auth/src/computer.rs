//! How the server tells computers apart.

/// Windows' own id for this installation. The earlier desktop app sent the same
/// one, so a computer keeps its registration.
#[cfg(windows)]
pub fn hardware_id() -> Option<String> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    let read = |path: &str, name: &str| -> Option<String> {
        winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY)
            .ok()?
            .get_value::<String, _>(name)
            .ok()
            .map(|id| id.trim().to_owned())
            .filter(|id| id.len() >= 6)
    };
    read(r"SOFTWARE\Microsoft\SQMClient", "MachineId")
        .or_else(|| read(r"SOFTWARE\Microsoft\Cryptography", "MachineGuid"))
}

#[cfg(not(windows))]
pub fn hardware_id() -> Option<String> {
    std::fs::read_to_string("/etc/machine-id")
        .ok()
        .map(|id| id.trim().to_owned())
}

pub fn name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Computer".to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_computer_has_a_steady_id() {
        let id = super::hardware_id().expect("an id");
        assert!(id.len() >= 6);
        assert_eq!(super::hardware_id(), Some(id));
    }
}

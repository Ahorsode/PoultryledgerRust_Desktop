//! Log files in the app data folder (never next to the exe): one a day, and a
//! separate file for each crash. They stay on this computer; nothing is sent.

use std::path::{Path, PathBuf};

use pl_domain::time;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

const DAYS_KEPT: usize = 14;
const CRASHES_KEPT: usize = 10;

/// Keeps the log writer alive; dropping it flushes and stops logging.
pub struct LogGuard(#[allow(dead_code)] Option<WorkerGuard>);

pub fn init(dir: &Path) -> LogGuard {
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("poultry-ledger.log")
        .max_log_files(DAYS_KEPT)
        .build(dir);
    // No log is better than no app.
    let Ok(appender) = appender else {
        return LogGuard(None);
    };
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(writer).with_ansi(false))
        .try_init();
    LogGuard(Some(guard))
}

/// Writes every panic to its own file at once: the normal log is written in the
/// background and may be lost when the app goes down.
pub fn record_crashes(dir: PathBuf) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let report = format!(
            "Poultry Ledger {} stopped unexpectedly\nTime:   {}\nThread: {}\n\n{info}\n\n{}\n",
            env!("CARGO_PKG_VERSION"),
            time::now(),
            thread.name().unwrap_or("unnamed"),
            std::backtrace::Backtrace::force_capture()
        );
        write_crash(&dir, &time::now(), &report);
        tracing::error!("{info}");
        default(info);
    }));
}

fn write_crash(dir: &Path, now: &str, report: &str) {
    let stamp = now.get(..23).unwrap_or(now).replace([':', '.'], "");
    let _ = std::fs::write(dir.join(format!("crash-{stamp}.txt")), report);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut crashes: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("crash-"))
        .map(|e| e.path())
        .collect();
    crashes.sort();
    let extra = crashes.len().saturating_sub(CRASHES_KEPT);
    for old in &crashes[..extra] {
        let _ = std::fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crashes_get_their_own_files_and_the_oldest_go() {
        let dir = std::env::temp_dir().join(format!("pl-crash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("poultry-ledger.log.2026-12-22"), "kept").unwrap();
        for n in 10..22 {
            write_crash(&dir, &format!("2026-12-22T09:30:{n}.000Z"), "boom");
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names.len(), 11);
        assert_eq!(names[0], "crash-2026-12-22T093012000.txt");
        assert_eq!(names[10], "poultry-ledger.log.2026-12-22");
    }
}

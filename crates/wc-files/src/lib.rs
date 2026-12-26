//! Fișierele proiectului pe disc, fără nicio legătură cu fereastra aplicației:
//!
//! - [`write_atomic`]: un fișier se scrie întâi alături, apoi îi ia locul celui vechi, așa că o
//!   pană de curent în timpul salvării nu lasă un proiect pe jumătate scris;
//! - [`Recent`]: lista fișierelor deschise sau salvate de curând;
//! - [`Backups`]: copiile de siguranță din dosarul aplicației (lucrul nesalvat și versiunea
//!   dinaintea fiecărei salvări peste un fișier existent).

mod atomic;
mod backups;
mod recent;

pub use atomic::write_atomic;
pub use backups::{BackupInfo, BackupKind, Backups};
pub use recent::{Recent, RecentFile};

/// Secundele de la 1 ianuarie 1970, pentru ora unei salvări.
pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    /// Un dosar gol, al testului `name`.
    pub fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wc-files-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

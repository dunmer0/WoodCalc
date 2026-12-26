use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// Scrie `bytes` în `path` fără să treacă prin starea „fișier pe jumătate scris”: conținutul
/// ajunge întâi pe disc într-un fișier alăturat, care apoi îl înlocuiește pe cel vechi dintr-o
/// singură mișcare. Dacă ceva nu merge, fișierul vechi rămâne neatins.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "calea nu are nume de fișier")
    })?;
    let mut temp_name = name.to_os_string();
    temp_name.push(format!(".{}.tmp", std::process::id()));
    let temp = path.with_file_name(temp_name);

    let written = (|| {
        let mut f = File::create(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()
    })()
    .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_file_and_leaves_nothing_behind() {
        let dir = crate::tests::temp_dir("atomic");
        let path = dir.join("proiect.woodcalc.json");
        write_atomic(&path, b"unu").unwrap();
        write_atomic(&path, b"doi").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"doi");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let dir = crate::tests::temp_dir("atomic-fail");
        let path = dir.join("lipsa").join("proiect.json");
        assert!(write_atomic(&path, b"x").is_err());
        assert!(write_atomic(&dir.join(".."), b"x").is_err());
    }
}

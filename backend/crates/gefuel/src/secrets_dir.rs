//! Secrets kept as files in `SECRETS_DIR`, so an install starts without any
//! settings file (the quick start of the README).
//!
//! An environment variable that is set always wins over the file. Otherwise:
//!
//! - `SECRET_KEY` is read from `<SECRETS_DIR>/secret_key`. When that file does
//!   not exist yet, 32 random bytes are generated and written there (mode
//!   0600, never overwritten), so every later start uses the same key.
//! - The database password, when `DATABASE_URL` holds none and
//!   `DATABASE_PASSWORD` is not set, is read from `<SECRETS_DIR>/db_password`.
//!   The app never makes this one: the database needs it before the app
//!   starts, so the install's `init` step writes it (see `deploy/compose.yaml`).
//!
//! The directory belongs in every backup next to the database dumps: with
//! another key no TOTP code and no recovery code works any more.
//!
//! Values are never part of an error message or a log line; paths are.

use std::{
    fmt, fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// File name of the generated `SECRET_KEY` inside `SECRETS_DIR`.
pub const SECRET_KEY_FILE: &str = "secret_key";
/// File name of the database password inside `SECRETS_DIR`.
pub const DB_PASSWORD_FILE: &str = "db_password";

/// Where a secret came from. Logged at startup; it never holds the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The environment variable of this name.
    Env(&'static str),
    /// A file that already existed.
    File(PathBuf),
    /// Generated at this start and saved to this file.
    Generated(PathBuf),
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Env(name) => write!(f, "environment variable {name}"),
            Self::File(path) => write!(f, "file {}", path.display()),
            Self::Generated(path) => write!(f, "generated, saved to {}", path.display()),
        }
    }
}

/// Reads `<dir>/<name>` without its trailing line break. `Ok(None)`: the file
/// does not exist.
pub fn read(dir: &Path, name: &str) -> Result<Option<(String, Source)>, String> {
    let path = dir.join(name);
    match fs::read_to_string(&path) {
        Ok(text) => {
            let value = text.trim_end_matches(['\r', '\n']).to_owned();
            if value.trim().is_empty() {
                Err(format!(
                    "the file {} is empty; delete it to get a new value, or restore it from a backup",
                    path.display()
                ))
            } else {
                Ok(Some((value, Source::File(path))))
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// The value of `<dir>/<name>`; when the file does not exist, `make` gives a
/// new value, which is written to it (mode 0600). An existing file is never
/// replaced: when another process creates it at the same moment, its value is
/// used.
pub fn read_or_create(
    dir: &Path,
    name: &str,
    make: impl FnOnce() -> String,
) -> Result<(String, Source), String> {
    if let Some(found) = read(dir, name)? {
        return Ok(found);
    }
    let path = dir.join(name);
    let value = make();
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(mut file) => {
            let written = file
                .write_all(value.as_bytes())
                .and_then(|()| file.write_all(b"\n"))
                .and_then(|()| file.sync_all());
            if let Err(error) = written {
                // A half-written file would be read as the key next time.
                let _ = fs::remove_file(&path);
                return Err(format!("cannot write {}: {error}", path.display()));
            }
            Ok((value, Source::Generated(path)))
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => read(dir, name)?
            .ok_or_else(|| format!("{} disappeared while it was read", path.display())),
        Err(error) => Err(format!(
            "cannot create {}: {error} (SECRETS_DIR must be an existing directory the app's user may write to)",
            path.display()
        )),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// A new, empty directory for one test; removed when dropped.
    pub(crate) struct TempDir(pub PathBuf);

    impl TempDir {
        pub(crate) fn new(label: &str) -> Self {
            let mut random = [0_u8; 8];
            rand::fill(&mut random);
            let suffix = u64::from_le_bytes(random);
            let path = std::env::temp_dir().join(format!("gefuel-{label}-{suffix:016x}"));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_missing_file_is_created_once_with_mode_0600() {
        let dir = TempDir::new("secrets-create");
        let (value, source) = read_or_create(&dir.0, "s", || "first".to_owned()).unwrap();
        assert_eq!(value, "first");
        assert_eq!(source, Source::Generated(dir.0.join("s")));
        let mode = fs::metadata(dir.0.join("s")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // The next start reads it and does not make a new one.
        let (again, source) = read_or_create(&dir.0, "s", || unreachable!()).unwrap();
        assert_eq!(again, "first");
        assert_eq!(source, Source::File(dir.0.join("s")));
    }

    #[test]
    fn an_empty_or_unreadable_file_is_an_error_and_never_replaced() {
        let dir = TempDir::new("secrets-empty");
        fs::write(dir.0.join("s"), "\n").unwrap();
        let error = read_or_create(&dir.0, "s", || "new".to_owned()).unwrap_err();
        assert!(error.contains("is empty"), "{error}");
        assert_eq!(fs::read_to_string(dir.0.join("s")).unwrap(), "\n");
    }

    #[test]
    fn a_missing_directory_is_an_error() {
        let dir = TempDir::new("secrets-missing");
        let error = read_or_create(&dir.0.join("nope"), "s", || "VALUE".to_owned()).unwrap_err();
        assert!(error.contains("SECRETS_DIR"), "{error}");
        assert!(!error.contains("VALUE"), "{error}");
    }

    #[test]
    fn sources_never_show_the_value() {
        let dir = TempDir::new("secrets-display");
        fs::write(dir.0.join("s"), "hunter2-hunter2\n").unwrap();
        let (value, source) = read(&dir.0, "s").unwrap().unwrap();
        assert_eq!(value, "hunter2-hunter2");
        assert!(!source.to_string().contains("hunter2"));
        assert!(!format!("{source:?}").contains("hunter2"));
    }
}

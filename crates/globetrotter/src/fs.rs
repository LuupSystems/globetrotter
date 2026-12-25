use crate::error::IoError;
use std::path::{Path, PathBuf};

/// Writes a file and the directories it is in, replacing a file that exists.
///
/// If that fails, the previous file stays as it was: the contents go to a temporary
/// file next to it, which then takes its place.
///
/// # Errors
///
/// Returns an error if the file cannot be written or replaced.
pub fn replace_file(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), IoError> {
    let replace = || {
        // Replace the file that a symlink points to, not the symlink.
        let path = destination(path)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = path.with_added_extension(format!("{}.tmp", std::process::id()));
        let written = std::fs::write(&temporary, contents)
            .and_then(|()| match std::fs::metadata(&path) {
                Ok(previous) => std::fs::set_permissions(&temporary, previous.permissions()),
                Err(_) => Ok(()),
            })
            .and_then(|()| std::fs::rename(&temporary, &path));
        if written.is_err() {
            // Report why the write failed, not that its remains could not be removed.
            std::fs::remove_file(&temporary).ok();
        }
        written
    };
    replace().map_err(|source| IoError::new(path, source))
}

/// Returns the file that writing to `path` creates or replaces.
///
/// Two spellings of one file, such as a relative path or one through a symlinked
/// directory, give the same path even if the file does not exist yet.
pub(crate) fn destination(path: &Path) -> std::io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let resolved = path.ancestors().find_map(|existing| {
        let rest = path.strip_prefix(existing).ok()?;
        let existing = existing.canonicalize().ok()?;
        // Joining an empty rest would append a separator to a file that exists.
        Some(existing.components().chain(rest.components()).collect())
    });
    Ok(resolved.unwrap_or(path))
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre;
    use std::path::Path;

    /// A relative path and its absolute form are one file, whose directory does not
    /// have to exist.
    #[test_util::test]
    fn destination_is_absolute() -> eyre::Result<()> {
        let relative = Path::new("missing-directory").join("en.json");
        let absolute = std::env::current_dir()?.join(&relative);
        assert_eq!(
            super::destination(&relative)?,
            super::destination(&absolute)?
        );
        Ok(())
    }

    /// The previous file is never written to, so no failure can cut it off: its other
    /// name still has the previous contents.
    #[test_util::test]
    fn the_previous_file_is_not_written_to() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("target");
        let other_name = dir.path().join("other-name");
        std::fs::write(&target, "previous")?;
        std::fs::hard_link(&target, &other_name)?;

        super::replace_file(&target, "new")?;
        assert_eq!(std::fs::read_to_string(&target)?, "new");
        assert_eq!(std::fs::read_to_string(&other_name)?, "previous");
        Ok(())
    }

    /// A replacement that fails leaves nothing behind.
    #[test_util::test]
    fn failed_replacement_removes_the_temporary_file() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        // A directory with a file in it cannot be replaced by a file.
        let target = dir.path().join("target");
        std::fs::create_dir(&target)?;
        std::fs::write(target.join("inner"), "previous")?;

        assert!(super::replace_file(&target, "new").is_err());
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    /// The replaced file keeps its permissions, and a symlink to it stays one.
    #[cfg(unix)]
    #[test_util::test]
    fn replacement_keeps_permissions_and_symlinks() -> eyre::Result<()> {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let dir = tempfile::tempdir()?;
        let target = dir.path().join("target");
        let link = dir.path().join("link");
        std::fs::write(&target, "previous")?;
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640))?;
        symlink(&target, &link)?;

        super::replace_file(&link, "new")?;
        assert_eq!(std::fs::read_to_string(&target)?, "new");
        assert_eq!(target.metadata()?.permissions().mode() & 0o777, 0o640);
        assert!(link.is_symlink());
        Ok(())
    }
}

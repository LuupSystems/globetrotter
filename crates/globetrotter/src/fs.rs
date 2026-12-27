use crate::error::IoError;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

/// Writes a file and the directories it is in, replacing a file that exists.
///
/// If that fails, the previous file stays as it was: the contents go to a temporary
/// file next to it, which then takes its place.
/// The file keeps the permissions of the one it replaces.
///
/// # Errors
///
/// Returns an error if the file cannot be written or replaced.
pub fn replace_file(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), IoError> {
    let replace = || {
        // Replace the file that a symlink points to, not the symlink.
        let path = destination(path)?;
        let directory = path.parent().unwrap_or(&path);
        std::fs::create_dir_all(directory)?;
        let previous = match std::fs::metadata(&path) {
            Ok(previous) => Some(previous.permissions()),
            Err(err) if err.kind() == ErrorKind::NotFound => None,
            Err(err) => return Err(err),
        };

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // The temporary file never has more permissions than the previous one, because a
        // umask only takes permissions away.
        #[cfg(unix)]
        if let Some(previous) = &previous {
            use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
            options.mode(previous.mode());
        }
        let mut temporary =
            tempfile::Builder::new().make_in(directory, |path| options.open(path))?;
        // This restores what the umask took away, and on Windows it copies attributes such
        // as hidden.
        if let Some(previous) = previous {
            temporary.as_file().set_permissions(previous)?;
        }
        temporary.write_all(contents.as_ref())?;
        // Some file systems report a full disk only here.
        temporary.as_file().sync_all()?;
        // On Windows, the crate's `persist` resets the file attributes and cannot replace
        // a file that a reader has open.
        std::fs::rename(temporary.path(), &path)?;
        // The name is free again, so removing it now could remove somebody else's file.
        temporary.disable_cleanup(true);
        Ok(())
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

    /// Directories that are missing on the way to the file are created.
    #[test_util::test]
    fn missing_directories_are_created() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("missing").join("directory").join("target");

        super::replace_file(&target, "new")?;
        assert_eq!(std::fs::read_to_string(&target)?, "new");
        Ok(())
    }

    /// The previous file is never written to, so no failure can cut it off: a reader
    /// that has it open still reads the previous contents, and does not get in the way.
    #[test_util::test]
    fn an_open_file_is_replaced_and_not_written_to() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("target");
        std::fs::write(&target, "previous")?;
        let reader = std::fs::File::open(&target)?;

        super::replace_file(&target, "new")?;
        assert_eq!(std::fs::read_to_string(&target)?, "new");
        assert_eq!(std::io::read_to_string(reader)?, "previous");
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

    /// The replaced file keeps its permissions, a new one has the usual ones, and a
    /// symlink stays one.
    #[cfg(unix)]
    #[test_util::test]
    fn replacement_keeps_permissions_and_symlinks() -> eyre::Result<()> {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let dir = tempfile::tempdir()?;
        let target = dir.path().join("target");
        let link = dir.path().join("link");
        std::fs::write(&target, "previous")?;
        // A usual umask takes the write permission of others away, so creating the
        // temporary file with these permissions is not enough to keep them.
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o602))?;
        symlink(&target, &link)?;

        super::replace_file(&link, "new")?;
        assert_eq!(std::fs::read_to_string(&target)?, "new");
        assert_eq!(target.metadata()?.permissions().mode() & 0o777, 0o602);
        assert!(link.is_symlink());

        let new = dir.path().join("new");
        let usual = dir.path().join("usual");
        super::replace_file(&new, "new")?;
        std::fs::write(&usual, "usual")?;
        assert_eq!(
            new.metadata()?.permissions(),
            usual.metadata()?.permissions()
        );
        Ok(())
    }
}

//! Workspace-confined path resolution for discovery and project files.
//!
//! The helper accepts relative paths only. Existing symlinks are followed
//! only when their canonical target remains inside the workspace; missing
//! paths may be used for creation, but dangling symlinks are rejected.

use std::{
    io,
    path::{Component, Path, PathBuf},
};

fn invalid_path(relative: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "path must be relative and contain no `..`: {}",
            relative.display()
        ),
    )
}

fn escape(relative: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("path escapes workspace: {}", relative.display()),
    )
}

/// Resolve `relative` beneath `root`, preventing symlink escapes.
///
/// When `allow_missing` is true, the final path (and missing ancestors)
/// may not exist yet. Existing symlinks must resolve inside `root`.
///
/// # Errors
///
/// Returns an error for absolute/traversing paths, missing paths when
/// `allow_missing` is false, or symlink targets outside `root`.
pub fn confined_path(root: &Path, relative: &Path, allow_missing: bool) -> io::Result<PathBuf> {
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(invalid_path(relative));
    }

    let canonical_root = root.canonicalize()?;
    let mut current = canonical_root.clone();
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        let Component::Normal(part) = component else {
            continue;
        };
        current.push(part);
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    // canonicalize also rejects dangling symlinks.
                    let target = current.canonicalize()?;
                    if !target.starts_with(&canonical_root) {
                        return Err(escape(relative));
                    }
                    current = target;
                } else if metadata.is_dir() {
                    // Keep walking through real directories.
                } else if components.peek().is_some() {
                    return Err(io::Error::new(
                        io::ErrorKind::NotADirectory,
                        format!("not a directory: {}", current.display()),
                    ));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !allow_missing {
                    return Err(error);
                }
                // All existing ancestors have already been checked. Missing
                // descendants cannot redirect this operation by themselves.
                break;
            }
            Err(error) => return Err(error),
        }
    }

    Ok(root.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_relative_and_missing_paths() {
        let root = tempfile::tempdir().unwrap();
        let resolved = confined_path(root.path(), Path::new("new/nested.txt"), true).unwrap();
        assert_eq!(resolved, root.path().join("new/nested.txt"));
        assert!(confined_path(root.path(), Path::new("../outside"), true).is_err());
        assert!(confined_path(root.path(), Path::new("/tmp/outside"), true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_escape_and_dangling_symlink() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), root.path().join("link")).unwrap();
        assert!(confined_path(root.path(), Path::new("link/secret.txt"), false).is_err());
        assert!(confined_path(root.path(), Path::new("link/new.txt"), true).is_err());

        symlink(outside.path().join("missing"), root.path().join("dangling")).unwrap();
        assert!(confined_path(root.path(), Path::new("dangling"), true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn allows_symlink_that_stays_inside_workspace() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("actual")).unwrap();
        std::fs::write(root.path().join("actual/file.txt"), "ok").unwrap();
        symlink(root.path().join("actual"), root.path().join("alias")).unwrap();
        let resolved = confined_path(root.path(), Path::new("alias/file.txt"), false).unwrap();
        assert_eq!(std::fs::read_to_string(resolved).unwrap(), "ok");
    }
}

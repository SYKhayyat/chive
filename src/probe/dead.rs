//! Provably dead: the only thing chive may call `not-needed` by itself.
//!
//! The bar is proof that the file already cannot do its job, never that it
//! looks like junk. One case qualifies: a symbolic link whose target does not
//! resolve. Making that link again would make the same broken link.

use std::path::Path;

/// Whether a symlink's target resolves: the link occupies its path either way,
/// but it only works if its target is there.
pub fn link_resolves(link: &Path) -> bool {
    std::fs::metadata(link).is_ok()
}

/// The `link_resolves` fact a rule sees. `true` for anything that is not a
/// symlink.
pub fn link_resolves_for_rule(abs: &Path) -> bool {
    match std::fs::symlink_metadata(abs) {
        Ok(meta) if meta.file_type().is_symlink() => link_resolves(abs),
        _ => true,
    }
}

/// Whether `abs` is, right now, a symbolic link to nothing.
pub fn is_dangling_link(abs: &Path) -> bool {
    std::fs::symlink_metadata(abs).is_ok_and(|m| m.file_type().is_symlink()) && !link_resolves(abs)
}

#[cfg(test)]
mod dead_tests {
    use super::*;

    #[test]
    fn an_ordinary_file_or_an_absent_path_is_not_provably_dead() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("plain.txt");
        std::fs::write(&f, "x").unwrap();
        assert!(!is_dangling_link(&f));
        assert!(!is_dangling_link(&dir.path().join("absent")));
        assert!(link_resolves_for_rule(&f));
    }

    #[test]
    #[cfg(unix)]
    fn a_link_is_dead_exactly_while_its_target_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(is_dangling_link(&link));
        assert!(!link_resolves_for_rule(&link));
        std::fs::write(&target, "x").unwrap();
        assert!(!is_dangling_link(&link));
        assert!(link_resolves_for_rule(&link));
    }
}

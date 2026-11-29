//! A live symbolic link is rebuilt by making the link again.

use std::path::Path;

use super::Answer;
use crate::model::RecipeCall;

pub struct SymlinkProber<'a> {
    recipe: String,
    scan_root: &'a Path,
    home: Option<std::path::PathBuf>,
}

impl<'a> SymlinkProber<'a> {
    pub fn new(recipe: &str, scan_root: &'a Path, home: Option<&Path>) -> Self {
        SymlinkProber {
            recipe: recipe.to_string(),
            scan_root,
            home: home.map(Path::to_path_buf),
        }
    }

    pub fn ask(&self, abs: &Path) -> Answer {
        let Ok(target) = std::fs::read_link(abs) else {
            return Answer::Decline("not a symbolic link".into());
        };
        if !super::dead::link_resolves(abs) {
            return Answer::Decline(
                "a symbolic link to nothing; making it again would make the same broken link"
                    .into(),
            );
        }
        let target = portable_target(&target, self.scan_root, self.home.as_deref());
        Answer::Claim(RecipeCall::new(&self.recipe, [("target", target)]))
    }
}

/// A link's target as a catalog records it. A relative target is kept as
/// written. An absolute one that leads into the scanned tree, or into the
/// home directory, is recorded against `{root}` or `{home}`: on the machine
/// that restores, those are somewhere else, and the link should follow them.
pub fn portable_target(target: &Path, scan_root: &Path, home: Option<&Path>) -> String {
    let resolved = match (target.parent(), target.file_name()) {
        (Some(dir), Some(name)) if target.is_absolute() => {
            Some(crate::catalog::real_path(dir).join(name))
        }
        _ => None,
    };
    let under = |base: &Path, token: &str| {
        let inside = resolved.as_deref()?.strip_prefix(base).ok()?;
        let inside = inside.to_string_lossy();
        let inside = if cfg!(windows) {
            inside.replace('\\', "/")
        } else {
            inside.into_owned()
        };
        Some(format!("{{{token}}}/{inside}"))
    };
    under(scan_root, "root")
        .or_else(|| home.and_then(|h| under(h, "home")))
        .unwrap_or_else(|| target.to_string_lossy().into_owned())
}

#[cfg(test)]
mod symlink_prober_tests {
    use super::*;

    fn prober(root: &Path) -> SymlinkProber<'_> {
        SymlinkProber::new("relink", root, None)
    }

    #[test]
    fn a_regular_file_is_declined_with_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("plain.txt");
        std::fs::write(&f, "x").unwrap();
        match prober(dir.path()).ask(&f) {
            Answer::Decline(why) => assert_eq!(why, "not a symbolic link"),
            Answer::Claim(_) => panic!("a regular file is not a link"),
        }
    }

    #[test]
    #[cfg(unix)]
    fn a_dangling_link_is_declined_because_relinking_rebuilds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("dead");
        std::os::unix::fs::symlink(dir.path().join("gone"), &link).unwrap();
        assert!(matches!(prober(dir.path()).ask(&link), Answer::Decline(_)));
    }

    #[test]
    #[cfg(unix)]
    fn a_target_inside_the_scanned_tree_is_recorded_against_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("dotfiles")).unwrap();
        std::fs::write(root.join("dotfiles/zshrc"), "x").unwrap();
        std::os::unix::fs::symlink(root.join("dotfiles/zshrc"), root.join(".zshrc")).unwrap();
        std::os::unix::fs::symlink("dotfiles/zshrc", root.join("rel")).unwrap();
        std::os::unix::fs::symlink("/bin/sh", root.join("out")).unwrap();

        let target = |name: &str| match prober(&root).ask(&root.join(name)) {
            Answer::Claim(call) => {
                assert_eq!(call.recipe, "relink");
                call.args["target"].clone()
            }
            Answer::Decline(why) => panic!("{name} declined: {why}"),
        };
        assert_eq!(target(".zshrc"), "{root}/dotfiles/zshrc");
        // The same file named through a symlinked directory, as `/tmp/...` is
        // on macOS while the resolved root is `/private/tmp/...`.
        std::os::unix::fs::symlink(&root, dir.path().join("alias")).unwrap();
        std::os::unix::fs::symlink(
            dir.path().join("alias/dotfiles/zshrc"),
            root.join("via-alias"),
        )
        .unwrap();
        assert_eq!(target("via-alias"), "{root}/dotfiles/zshrc");
        assert_eq!(target("rel"), "dotfiles/zshrc");
        assert_eq!(target("out"), "/bin/sh");
    }
}

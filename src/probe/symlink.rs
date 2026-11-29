//! A live symbolic link is rebuilt by making the link again.

use std::path::Path;

use super::Answer;
use crate::model::RecipeCall;

pub struct SymlinkProber<'a> {
    recipe: String,
    scan_root: &'a Path,
}

impl<'a> SymlinkProber<'a> {
    pub fn new(recipe: &str, scan_root: &'a Path) -> Self {
        SymlinkProber {
            recipe: recipe.to_string(),
            scan_root,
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
        // An absolute target inside the scanned tree is written against {root},
        // or the link would point into the old machine's layout on the new one.
        // The scan root is resolved, so the target's directory is resolved too
        // before the two are compared; the last component is left as written,
        // because a link to a link is still a link to that link.
        let resolved = match (target.parent(), target.file_name()) {
            (Some(dir), Some(name)) if target.is_absolute() => {
                Some(crate::catalog::real_path(dir).join(name))
            }
            _ => None,
        };
        let target = match resolved.as_deref().map(|t| t.strip_prefix(self.scan_root)) {
            Some(Ok(inside)) => {
                format!("{{root}}/{}", inside.to_string_lossy().replace('\\', "/"))
            }
            _ => target.to_string_lossy().into_owned(),
        };
        Answer::Claim(RecipeCall::new(&self.recipe, [("target", target)]))
    }
}

#[cfg(test)]
mod symlink_prober_tests {
    use super::*;

    fn prober(root: &Path) -> SymlinkProber<'_> {
        SymlinkProber::new("relink", root)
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

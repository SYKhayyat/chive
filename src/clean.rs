//! Removing what is not needed.
//!
//! Only `not-needed` entries are candidates. One chive decided by itself is
//! removed only if it is *still* provably dead when `clean` runs: the catalog
//! records what a scan saw, and the file may have been repaired since.

use std::path::{Path, PathBuf};

use crate::catalog::{Catalog, resolve_under};
use crate::model::DecidedBy;
use crate::probe::dead;

#[derive(Debug, Default)]
pub struct CleanPlan {
    pub remove: Vec<(String, PathBuf)>,
    /// Resolve outside the root. Any of these stops the whole clean.
    pub outside: Vec<String>,
    /// chive called these dead at scan time and they no longer are. Kept.
    pub no_longer_dead: Vec<String>,
}

pub fn plan(catalog: &Catalog, root: &Path) -> CleanPlan {
    let mut plan = CleanPlan::default();
    for e in catalog.files().iter().filter(|e| e.decision.is_removable()) {
        let Ok(abs) = resolve_under(root, &e.path) else {
            plan.outside.push(e.path.clone());
            continue;
        };
        if std::fs::symlink_metadata(&abs).is_err() {
            continue;
        }
        if e.decided_by == DecidedBy::Chive && !dead::is_dangling_link(&abs) {
            plan.no_longer_dead.push(e.path.clone());
            continue;
        }
        plan.remove.push((e.path.clone(), abs));
    }
    plan
}

/// Remove the planned files. Returns the paths that are gone and the ones that
/// could not be removed, with why. A path that went away after the plan was
/// made counts as gone.
pub fn execute(plan: &CleanPlan) -> (Vec<String>, Vec<(String, String)>) {
    let mut gone = Vec::new();
    let mut failed = Vec::new();
    for (rel, abs) in &plan.remove {
        match std::fs::remove_file(abs) {
            Ok(()) => gone.push(rel.clone()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => gone.push(rel.clone()),
            Err(e) => failed.push((rel.clone(), e.to_string())),
        }
    }
    (gone, failed)
}

#[cfg(test)]
mod clean_tests {
    use super::*;
    use crate::mark::MarkLog;
    use crate::model::{Decision, FileEntry, RecipeCall, Seen};

    fn entry(path: &str, decision: Decision, decided_by: DecidedBy) -> FileEntry {
        FileEntry {
            path: path.into(),
            decision,
            decided_by,
            declaration: None,
            category: None,
            seen: Seen {
                present: true,
                size: 1,
                modified: None,
            },
        }
    }

    fn catalog(root: &Path, files: Vec<FileEntry>) -> Catalog {
        Catalog::new(
            root.to_string_lossy().into(),
            "t".into(),
            "h".into(),
            files,
            MarkLog::default(),
        )
        .unwrap()
    }

    #[test]
    fn only_not_needed_files_are_ever_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for f in ["backed", "hole", "junk"] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        let c = catalog(
            root,
            vec![
                entry(
                    "backed",
                    Decision::BackedUp(RecipeCall::new("relink", [("target", "/t")])),
                    DecidedBy::Chive,
                ),
                entry("hole", Decision::hole(), DecidedBy::Chive),
                entry("junk", Decision::removable(), DecidedBy::Owner),
            ],
        );
        let p = plan(&c, root);
        let names: Vec<_> = p.remove.iter().map(|(rel, _)| rel.as_str()).collect();
        assert_eq!(names, ["junk"]);
        let (gone, failed) = execute(&p);
        assert_eq!(gone, ["junk"]);
        assert!(failed.is_empty());
        assert!(root.join("backed").exists() && root.join("hole").exists());
        assert!(!root.join("junk").exists());
    }

    #[test]
    #[cfg(unix)]
    fn what_chive_called_dead_is_removed_only_while_it_still_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::os::unix::fs::symlink(root.join("gone"), root.join("still-dead")).unwrap();
        std::os::unix::fs::symlink(root.join("target"), root.join("repaired")).unwrap();
        std::fs::write(root.join("target"), "x").unwrap();
        std::fs::write(root.join("replaced"), "PRECIOUS").unwrap();
        let c = catalog(
            root,
            ["still-dead", "repaired", "replaced", "vanished"]
                .into_iter()
                .map(|p| entry(p, Decision::removable(), DecidedBy::Chive))
                .collect(),
        );
        let p = plan(&c, root);
        let remove: Vec<_> = p.remove.iter().map(|(rel, _)| rel.as_str()).collect();
        assert_eq!(remove, ["still-dead"]);
        assert_eq!(p.no_longer_dead, ["repaired", "replaced"]);
        execute(&p);
        assert_eq!(
            std::fs::read_to_string(root.join("replaced")).unwrap(),
            "PRECIOUS"
        );
        assert!(std::fs::symlink_metadata(root.join("repaired")).is_ok());
        assert!(std::fs::symlink_metadata(root.join("still-dead")).is_err());
    }

    #[test]
    fn a_path_that_is_not_on_this_machine_is_not_a_file_to_remove() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("junk"), "x").unwrap();
        let c = catalog(
            root,
            vec![
                entry("junk", Decision::removable(), DecidedBy::Owner),
                entry("marked-ahead", Decision::removable(), DecidedBy::Owner),
                entry("matched-once", Decision::removable(), DecidedBy::Rule),
                entry("was-a-dead-link", Decision::removable(), DecidedBy::Chive),
            ],
        );
        let p = plan(&c, root);
        let remove: Vec<_> = p.remove.iter().map(|(rel, _)| rel.as_str()).collect();
        assert_eq!(remove, ["junk"]);
        assert!(p.no_longer_dead.is_empty() && p.outside.is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn the_owners_word_removes_a_live_link_itself_and_never_its_target() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("target"), "KEEP").unwrap();
        std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
        let c = catalog(
            root,
            vec![entry("link", Decision::removable(), DecidedBy::Owner)],
        );
        let p = plan(&c, root);
        execute(&p);
        assert!(std::fs::symlink_metadata(root.join("link")).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("target")).unwrap(),
            "KEEP"
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_path_that_leaves_the_root_through_a_link_is_set_aside_not_removed() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("root");
        let outside = base.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("victim.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("sub")).unwrap();
        let c = catalog(
            &root,
            vec![entry(
                "sub/victim.txt",
                Decision::removable(),
                DecidedBy::Owner,
            )],
        );
        let p = plan(&c, &root);
        assert_eq!(p.outside, ["sub/victim.txt"]);
        assert!(p.remove.is_empty());
    }
}

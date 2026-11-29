//! The integration suite.
//!
//! `autotests = false`, so a test file that is not declared here is never
//! compiled or run. [`every_test_file_is_listed`] fails the suite for one that
//! is on disk and not in this list.

use std::path::{Path, PathBuf};

mod a_declaration_outranks_what_chive_guesses_tests;
mod a_file_in_the_way_is_replaced_as_the_policy_says_tests;
mod a_home_directory_scan_finds_real_recipes_tests;
mod a_recipe_resolves_on_the_machine_that_restores_tests;
mod a_scan_says_what_it_could_not_record_tests;
mod cli_tests;
mod defects_that_lost_data_tests;
mod fake_tools;
mod harness;
mod holes_say_which_recipes_declined_tests;
mod path_containment_tests;
mod restore_plans_first_then_applies_tests;
mod the_first_step_that_applies_decides_tests;
mod the_owners_mark_moves_a_file_between_the_three_states_tests;
mod the_owners_rules_decide_before_any_recipe_tests;
mod the_spec_shows_what_chive_really_prints_tests;

const DECLARED: &[&str] = &[
    "a_declaration_outranks_what_chive_guesses_tests",
    "a_file_in_the_way_is_replaced_as_the_policy_says_tests",
    "a_home_directory_scan_finds_real_recipes_tests",
    "a_recipe_resolves_on_the_machine_that_restores_tests",
    "a_scan_says_what_it_could_not_record_tests",
    "cli_tests",
    "defects_that_lost_data_tests",
    "holes_say_which_recipes_declined_tests",
    "path_containment_tests",
    "restore_plans_first_then_applies_tests",
    "the_first_step_that_applies_decides_tests",
    "the_owners_mark_moves_a_file_between_the_three_states_tests",
    "the_owners_rules_decide_before_any_recipe_tests",
    "the_spec_shows_what_chive_really_prints_tests",
];

#[test]
fn every_test_file_is_listed() {
    let mut on_disk = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"),
        &mut on_disk,
    );
    let mut names: Vec<String> = on_disk
        .iter()
        .map(|f| f.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names, DECLARED,
        "tests/main.rs must declare exactly the *_tests.rs files on disk"
    );
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.ends_with("_tests.rs"))
        {
            out.push(p);
        }
    }
}

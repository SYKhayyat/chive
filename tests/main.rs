//! The integration suite.
//!
//! `autotests = false`, so a test file that is not declared here is never
//! compiled or run. [`every_test_file_is_listed`] fails the suite for one that
//! is on disk and not in this list.

use std::path::{Path, PathBuf};

mod a_catalog_moves_with_its_owner_and_is_never_replaced_unasked_tests;
mod a_declaration_outranks_what_chive_guesses_tests;
mod a_file_in_the_way_is_replaced_as_the_policy_says_tests;
mod a_file_is_absent_when_nothing_or_a_directory_is_at_its_place_tests;
mod a_files_category_is_read_from_its_name_and_never_from_its_bytes_tests;
mod a_home_directory_scan_finds_real_recipes_tests;
mod a_home_reached_through_a_link_is_still_home_tests;
mod a_mark_on_a_folder_speaks_for_everything_in_it_tests;
mod a_name_on_the_ignore_list_gives_way_to_what_the_owner_named_tests;
mod a_question_nobody_answers_is_not_a_no_tests;
mod a_recipe_resolves_on_the_machine_that_restores_tests;
mod a_scan_accounts_for_every_file_it_meets_tests;
mod an_archive_from_elsewhere_does_not_run_its_own_shell_text_unasked_tests;
mod backed_up_means_the_file_would_really_come_back_tests;
mod cli_tests;
mod defects_that_lost_data_tests;
mod every_block_the_spec_shows_is_held_to_the_binary_tests;
mod fake_tools;
mod harness;
mod holes_say_which_recipes_declined_tests;
mod installed_packages_are_part_of_the_archive_tests;
mod not_needed_is_not_the_same_as_delete_it_tests;
mod nothing_freezes_what_chive_guessed_tests;
mod one_recipe_backs_up_a_whole_folder_tests;
mod path_containment_tests;
mod reading_and_writing_the_catalog_costs_what_the_register_says_tests;
mod restore_plans_first_then_applies_tests;
mod restore_replaces_what_is_in_the_way_or_puts_it_back_tests;
mod status_lists_the_files_of_one_mark_as_one_group_tests;
mod the_archive_is_the_store_and_the_owner_carries_it_tests;
mod the_extension_is_one_thing_to_a_category_and_to_a_rule_tests;
mod the_owners_mark_moves_a_file_between_the_three_states_tests;
mod the_owners_rules_decide_before_any_recipe_tests;
mod whoever_writes_into_the_store_holds_its_lock_tests;

const DECLARED: &[&str] = &[
    "a_catalog_moves_with_its_owner_and_is_never_replaced_unasked_tests",
    "a_declaration_outranks_what_chive_guesses_tests",
    "a_file_in_the_way_is_replaced_as_the_policy_says_tests",
    "a_file_is_absent_when_nothing_or_a_directory_is_at_its_place_tests",
    "a_files_category_is_read_from_its_name_and_never_from_its_bytes_tests",
    "a_home_directory_scan_finds_real_recipes_tests",
    "a_home_reached_through_a_link_is_still_home_tests",
    "a_mark_on_a_folder_speaks_for_everything_in_it_tests",
    "a_name_on_the_ignore_list_gives_way_to_what_the_owner_named_tests",
    "a_question_nobody_answers_is_not_a_no_tests",
    "a_recipe_resolves_on_the_machine_that_restores_tests",
    "a_scan_accounts_for_every_file_it_meets_tests",
    "an_archive_from_elsewhere_does_not_run_its_own_shell_text_unasked_tests",
    "backed_up_means_the_file_would_really_come_back_tests",
    "cli_tests",
    "defects_that_lost_data_tests",
    "every_block_the_spec_shows_is_held_to_the_binary_tests",
    "holes_say_which_recipes_declined_tests",
    "installed_packages_are_part_of_the_archive_tests",
    "not_needed_is_not_the_same_as_delete_it_tests",
    "nothing_freezes_what_chive_guessed_tests",
    "one_recipe_backs_up_a_whole_folder_tests",
    "path_containment_tests",
    "reading_and_writing_the_catalog_costs_what_the_register_says_tests",
    "restore_plans_first_then_applies_tests",
    "restore_replaces_what_is_in_the_way_or_puts_it_back_tests",
    "status_lists_the_files_of_one_mark_as_one_group_tests",
    "the_archive_is_the_store_and_the_owner_carries_it_tests",
    "the_extension_is_one_thing_to_a_category_and_to_a_rule_tests",
    "the_owners_mark_moves_a_file_between_the_three_states_tests",
    "the_owners_rules_decide_before_any_recipe_tests",
    "whoever_writes_into_the_store_holds_its_lock_tests",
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

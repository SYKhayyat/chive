//! "Outside your home" is about where a directory is, not how its path is
//! spelled. `$HOME` is often a link (`/tmp` on macOS, `/home` on some Linux),
//! and a scan records the root with its links resolved, so the two are
//! compared as the places they lead to.

#![cfg(unix)]

use crate::harness::Env;

/// How `$HOME` names the home directory, in the register's words.
const PLAINLY: &str = "names the home directory";
const THROUGH_A_LINK: &str = "is a link to the home directory";

/// Every machine the register lists: how `$HOME` is spelled, and the root.
const MACHINES: [(&str, &str); 11] = [
    (PLAINLY, "the home directory"),
    (PLAINLY, "a folder in it"),
    (PLAINLY, "a folder in it that is not there"),
    (PLAINLY, "a directory beside it"),
    (PLAINLY, "a link in it to a directory beside it"),
    (THROUGH_A_LINK, "the home directory"),
    (THROUGH_A_LINK, "a folder in it"),
    (THROUGH_A_LINK, "the link"),
    (THROUGH_A_LINK, "a folder under the link"),
    (THROUGH_A_LINK, "a folder under the link that is not there"),
    (THROUGH_A_LINK, "a directory beside it"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Where {
    Inside,
    Outside,
}

/// A catalog with this root and nothing in it, as a file from somewhere.
fn catalog_rooted_at(env: &Env, root: &str) -> String {
    let file = env.root.join("handed-over.toml");
    std::fs::write(
        &file,
        format!(
            "[meta]\nroot = {root:?}\nscanned_at = \"2026-11-28T12:00:00+00:00\"\nhost = \"elsewhere\"\n"
        ),
    )
    .unwrap();
    file.to_string_lossy().into_owned()
}

/// What chive says of the root on one machine, asked under `home-only`,
/// which refuses a root outside the home, and again under `warn`, which names
/// one. The two must agree.
fn where_chive_says_the_root_is(home_is: &str, root_is: &str) -> Where {
    let under = |scope: &str| -> (String, i32) {
        let env = Env::new("home_link");
        let beside = env.root.join("elsewhere");
        std::fs::create_dir_all(&beside).unwrap();
        std::fs::create_dir_all(env.home.join("Documents")).unwrap();
        let link = env.root.join("home-link");
        std::os::unix::fs::symlink(&env.home, &link).unwrap();
        std::os::unix::fs::symlink(&beside, env.home.join("mnt")).unwrap();

        let home = match home_is {
            PLAINLY => env.home.clone(),
            THROUGH_A_LINK => link.clone(),
            other => panic!("no machine whose $HOME {other}"),
        };
        let root = match root_is {
            "the home directory" => env.home.clone(),
            "a folder in it" => env.home.join("Documents"),
            "a folder in it that is not there" => env.home.join("gone/work"),
            "a directory beside it" => beside.clone(),
            "a link in it to a directory beside it" => env.home.join("mnt"),
            "the link" => link.clone(),
            "a folder under the link" => link.join("Documents"),
            "a folder under the link that is not there" => link.join("gone/work"),
            other => panic!("no machine whose catalog root is {other}"),
        };
        env.config(&format!("[policy.catalog]\nroot_scope = {scope:?}\n"));
        let archive = catalog_rooted_at(&env, root.to_str().unwrap());
        let out = env
            .cmd()
            .env("HOME", &home)
            .args(["import", "--from", &archive])
            .output()
            .unwrap();
        (
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            out.status.code().unwrap_or(-1),
        )
    };

    let (refusal, strict) = under("home-only");
    let (said, loose) = under("warn");
    assert_eq!(
        loose, 0,
        "$HOME {home_is}, root {root_is}: `warn` accepts any root:\n{said}"
    );
    let named = said.contains("outside your home");
    match (strict, named) {
        (0, false) => Where::Inside,
        (3, true) => {
            assert!(refusal.contains("outside your home"), "{refusal}");
            Where::Outside
        }
        _ => panic!(
            "$HOME {home_is}, root {root_is}: `home-only` exited {strict} and `warn` \
             {} the root. The two settings disagree about where it is:\n{refusal}\n{said}",
            if named { "named" } else { "did not name" }
        ),
    }
}

/// The rows of the table under "D48" in the register.
fn the_registers_table() -> Vec<(String, String, Where)> {
    let register = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/spec/decisions.md"),
    )
    .unwrap();
    let entry = register
        .split("\n### D48 ")
        .nth(1)
        .expect("the register has an entry for D48");
    entry
        .lines()
        .skip_while(|l| !l.starts_with("| `$HOME` "))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells.len(), 3, "a row has three cells: {line}");
            let place = match cells[2] {
                "inside your home" => Where::Inside,
                "outside your home" => Where::Outside,
                other => panic!("a root is inside your home or outside it, not {other:?}"),
            };
            (cells[0].to_string(), cells[1].to_string(), place)
        })
        .collect()
}

#[test]
fn a_root_is_inside_the_home_exactly_where_the_register_says() {
    let table = the_registers_table();
    let listed: Vec<(&str, &str)> = table
        .iter()
        .map(|(home, root, _)| (home.as_str(), root.as_str()))
        .collect();
    assert_eq!(
        listed, MACHINES,
        "the register's table and the machines this test can build are not the same list"
    );
    for (home_is, root_is, place) in &table {
        assert_eq!(
            where_chive_says_the_root_is(home_is, root_is),
            *place,
            "$HOME {home_is}, and the catalog's root is {root_is}"
        );
    }
}

#[test]
fn a_root_is_judged_by_where_it_is_and_not_by_how_it_is_spelled() {
    use Where::{Inside, Outside};
    let expected = [
        Inside, Inside, Inside, Outside, Outside, Inside, Inside, Inside, Inside, Inside, Outside,
    ];
    for ((home_is, root_is), place) in MACHINES.into_iter().zip(expected) {
        assert_eq!(
            where_chive_says_the_root_is(home_is, root_is),
            place,
            "$HOME {home_is}, and the catalog's root is {root_is}"
        );
    }
}

#[test]
fn restoring_into_a_home_reached_through_a_link_is_not_refused_as_outside_it() {
    let env = Env::new("home_link_restore");
    let link = env.root.join("home-link");
    std::os::unix::fs::symlink(&env.home, &link).unwrap();
    env.config("[policy.catalog]\nroot_scope = \"home-only\"\n");
    let archive = catalog_rooted_at(&env, env.home.to_str().unwrap());
    let out = env
        .cmd()
        .env("HOME", &link)
        .args(["restore", "--from", &archive, "--dry-run"])
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(!said.contains("outside your home"), "{said}");
}

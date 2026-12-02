//! Whether a decision holds across a scan follows from who made it. The
//! owner's word, in a mark, a rule or a declaration, holds until the owner
//! takes it back. What chive decided by itself is decided again from the
//! evidence at every scan, and no setting makes it stand.

#![cfg(unix)]

use crate::harness::Env;

/// Everyone the register says can decide a file, in its order.
const DECIDERS: [&str; 4] = [
    "the owner, with a mark",
    "a rule",
    "a declaration",
    "chive, by itself",
];

/// A link the home has had for a while. It leads nowhere, until it does.
const LINK: &str = ".profile";
const WHERE_IT_LEADS: &str = "dotfiles/profile";

/// What became of a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Then {
    ItHolds,
    DecidedAgain,
    NothingToTakeBack,
}

/// An entry, as far as it says who decided what.
type Decided = (String, String, String);

fn decided(env: &Env) -> Decided {
    let entry = env.entry(LINK);
    (entry.state(), entry.decided_by(), entry.recipe())
}

fn chives_own_guess_for_a_link_that_leads_somewhere() -> Decided {
    ("backed-up".into(), "chive".into(), "relink".into())
}

/// Let `who` decide a link that leads nowhere, change the evidence under the
/// decision, and then have whoever decided take it back.
fn what_becomes_of_a_decision_by(who: &str) -> (Then, Then) {
    let env = Env::new("who_decided");
    env.symlink(LINK, &env.home.join(WHERE_IT_LEADS));
    let expected_by = match who {
        "the owner, with a mark" => {
            env.scan();
            env.ok(&["mark", LINK, "not-needed"]);
            "owner"
        }
        "a rule" => {
            env.config(
                "[[rules]]\nname = \"the old profile\"\n\
                 script = 'if path == \".profile\" { \"not-needed\" } else { () }'\n",
            );
            "rule"
        }
        "a declaration" => {
            env.library(
                "mine.toml",
                "[[backup]]\npath = \".profile\"\nrecipe = \"run-command\"\n\
                 args = { command = \"cp '/mnt/nas/profile' '{dest}'\" }\n",
            );
            "declaration"
        }
        "chive, by itself" => "chive",
        other => panic!("no machine on which {other} decides a file"),
    };
    env.scan();
    let first = decided(&env);
    assert_eq!(first.1, expected_by, "{who}: {first:?}");
    assert_ne!(first, chives_own_guess_for_a_link_that_leads_somewhere());

    env.put(WHERE_IT_LEADS, "export A=1\n");
    env.scan();
    let after_the_evidence_changed = match decided(&env) {
        same if same == first => Then::ItHolds,
        guess if guess == chives_own_guess_for_a_link_that_leads_somewhere() => Then::DecidedAgain,
        other => panic!("{who}: after the link was repaired the entry is {other:?}"),
    };

    match who {
        "the owner, with a mark" => {
            env.ok(&["unmark", LINK]);
        }
        "a rule" => env.config(""),
        "a declaration" => std::fs::remove_file(env.store.join("library/mine.toml")).unwrap(),
        _ => return (after_the_evidence_changed, Then::NothingToTakeBack),
    }
    env.scan();
    let after_it_was_taken_back = match decided(&env) {
        same if same == first => Then::ItHolds,
        guess if guess == chives_own_guess_for_a_link_that_leads_somewhere() => Then::DecidedAgain,
        other => panic!("{who}: after the decision was taken back the entry is {other:?}"),
    };
    (after_the_evidence_changed, after_it_was_taken_back)
}

/// The rows of the table under "D51" in the register.
fn the_registers_table() -> Vec<(String, Then, Then)> {
    let register = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/spec/decisions.md"),
    )
    .unwrap();
    let entry = register
        .split("\n### D51 ")
        .nth(1)
        .expect("the register has an entry for D51");
    let cell = |text: &str| match text {
        "it holds" => Then::ItHolds,
        "decided again" => Then::DecidedAgain,
        "nothing to take back" => Then::NothingToTakeBack,
        other => panic!("no such outcome in the register: {other:?}"),
    };
    entry
        .lines()
        .skip_while(|l| !l.starts_with("| Who decided "))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells.len(), 3, "a row has three cells: {line}");
            (cells[0].to_string(), cell(cells[1]), cell(cells[2]))
        })
        .collect()
}

#[test]
fn a_decision_holds_or_is_made_again_exactly_as_the_register_says() {
    let table = the_registers_table();
    let listed: Vec<&str> = table.iter().map(|(who, _, _)| who.as_str()).collect();
    assert_eq!(
        listed, DECIDERS,
        "the register's table and the deciders this test knows are not the same list"
    );
    for (who, changed, taken_back) in &table {
        assert_eq!(
            what_becomes_of_a_decision_by(who),
            (*changed, *taken_back),
            "{who}"
        );
    }
}

#[test]
fn the_owners_word_holds_and_chives_own_guess_is_made_again() {
    use Then::{DecidedAgain, ItHolds, NothingToTakeBack};
    let expected = [
        (ItHolds, DecidedAgain),
        (ItHolds, DecidedAgain),
        (ItHolds, DecidedAgain),
        (DecidedAgain, NothingToTakeBack),
    ];
    for (who, expected) in DECIDERS.into_iter().zip(expected) {
        assert_eq!(what_becomes_of_a_decision_by(who), expected, "{who}");
    }
}

#[test]
fn no_setting_makes_a_guess_of_chives_stand() {
    for (n, setting) in [
        "sticky = true\n",
        "sticky_inferred = true\n",
        "[policy.scan]\nsticky = true\n",
        "[policy.scan]\nsticky_inferred = true\n",
        "[policy.catalog]\nsticky = \"inferred\"\n",
        "[policy.catalog]\nsticky_inferred = true\n",
    ]
    .into_iter()
    .enumerate()
    {
        let env = Env::new(&format!("sticky_setting_{n}"));
        env.symlink(LINK, &env.home.join(WHERE_IT_LEADS));
        env.config(setting);
        let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
        assert_ne!(code, 0, "{setting}\n{out}");
        assert!(out.contains("unknown field"), "{setting}\n{out}");
        assert!(!env.catalog_file().exists(), "{setting}");
    }
}

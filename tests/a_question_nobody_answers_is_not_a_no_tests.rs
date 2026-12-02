//! chive asks before it removes, rebuilds, runs shell text an archive brought,
//! or makes such text this machine's own. A no is a decision and a success.
//! Standard input that ends without a word is nobody: nothing the question
//! was about happens, and the command does not exit 0.

use std::io::Write;
use std::process::Stdio;

use crate::harness::Env;

/// Every question the register says chive asks, in its order.
const QUESTIONS: [&str; 4] = [
    "`Remove … file(s)? [y/N]`",
    "`Apply this plan? [y/N]`",
    "`Also run the … shell command this archive brings with it? [y/N]`",
    "`Import it? [y/N]`",
];

/// What can come back down standard input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    Yes,
    No,
    Nobody,
}

/// What the binary did with one reply to one question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Outcome {
    /// Whether what the question asked about happened.
    done: bool,
    exit: i32,
}

const DONE: bool = true;
const NOT_DONE: bool = false;

fn outcome(done: bool, exit: i32) -> Outcome {
    Outcome { done, exit }
}

/// Run chive with `typed` on standard input, which then ends.
fn typing(env: &Env, typed: &str, args: &[&str]) -> (String, i32) {
    let mut child = env
        .cmd()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(typed.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (text, out.status.code().unwrap_or(-1))
}

/// An archive from somewhere else whose one file is rebuilt by shell text.
fn archive_with_shell_text(env: &Env) -> String {
    let text = format!(
        "[meta]\nroot = {:?}\nscanned_at = \"2026-11-28T12:00:00+00:00\"\nhost = \"elsewhere\"\n\n\
         [[files]]\npath = \"notes.txt\"\nstate = \"backed-up\"\ndecided_by = \"owner\"\n\
         recipe = \"run-command\"\nsize = 1\n\n[files.args]\ncommand = \"echo x > '{{dest}}'\"\n",
        env.home.to_str().unwrap()
    );
    let file = env.root.join("handed-over.toml");
    std::fs::write(&file, text).unwrap();
    file.to_string_lossy().into_owned()
}

/// A machine on which `question` is the one chive is about to ask: the
/// command that asks it, what is typed before it, and how to tell whether
/// what it asked about happened.
struct Asking {
    env: Env,
    args: Vec<String>,
    /// Answers to the questions that come before this one.
    before: &'static str,
    /// The words of the question, as chive prints them on this machine.
    prompt: &'static str,
    done: fn(&Env) -> bool,
}

fn machine_about_to_ask(question: &str) -> Asking {
    let env = Env::new("question");
    let own = |args: &[&str]| args.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    match question {
        "`Remove … file(s)? [y/N]`" => {
            env.put("junk.bin", "x");
            env.scan();
            env.ok(&["mark", "junk.bin", "not-needed", "--removable"]);
            Asking {
                env,
                args: own(&["clean"]),
                before: "",
                prompt: "Remove 1 file(s)? [y/N]",
                done: |env| !env.has("junk.bin"),
            }
        }
        "`Apply this plan? [y/N]`" => {
            env.put("a.txt", "x");
            env.scan();
            env.ok(&[
                "mark",
                "a.txt",
                "backed-up",
                "--command",
                "echo x > '{dest}'",
            ]);
            std::fs::remove_file(env.home.join("a.txt")).unwrap();
            Asking {
                env,
                args: own(&["restore"]),
                before: "",
                prompt: "Apply this plan? [y/N]",
                done: |env| env.has("a.txt"),
            }
        }
        "`Also run the … shell command this archive brings with it? [y/N]`" => {
            let archive = archive_with_shell_text(&env);
            let root = env.home.to_str().unwrap().to_string();
            Asking {
                args: own(&["restore", "--from", &archive, "--root", &root]),
                env,
                before: "y\n",
                prompt: "Also run the 1 shell command this archive brings with it? [y/N]",
                done: |env| env.has("notes.txt"),
            }
        }
        "`Import it? [y/N]`" => {
            let archive = archive_with_shell_text(&env);
            Asking {
                args: own(&["import", "--from", &archive]),
                env,
                before: "",
                prompt: "Import it? [y/N]",
                done: |env| env.catalog_file().exists(),
            }
        }
        other => panic!("no machine on which chive asks {other:?}"),
    }
}

/// Ask `question` on a fresh machine and give it `reply`.
fn replying(question: &str, reply: Reply) -> (Outcome, String) {
    let asking = machine_about_to_ask(question);
    let typed = format!(
        "{}{}",
        asking.before,
        match reply {
            Reply::Yes => "y\n",
            Reply::No => "n\n",
            Reply::Nobody => "",
        }
    );
    let args: Vec<&str> = asking.args.iter().map(String::as_str).collect();
    let (said, exit) = typing(&asking.env, &typed, &args);
    assert!(
        said.contains(asking.prompt),
        "{question}: chive did not ask {:?}:\n{said}",
        asking.prompt
    );
    (
        Outcome {
            done: (asking.done)(&asking.env),
            exit,
        },
        said,
    )
}

/// The rows of the table under "D47" in the register: the question, then what
/// a yes, a no and nobody each come to.
fn the_registers_table() -> Vec<(String, [Outcome; 3])> {
    let register = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/spec/decisions.md"),
    )
    .unwrap();
    let entry = register
        .split("\n### D47 ")
        .nth(1)
        .expect("the register has an entry for D47");
    let cell = |text: &str| -> Outcome {
        let (done, exit) = text
            .split_once(", exit ")
            .unwrap_or_else(|| panic!("a cell reads `done, exit N`, not {text:?}"));
        Outcome {
            done: match done {
                "done" => DONE,
                "not done" => NOT_DONE,
                other => panic!("a cell says `done` or `not done`, not {other:?}"),
            },
            exit: exit.parse().unwrap(),
        }
    };
    entry
        .lines()
        .skip_while(|l| !l.starts_with("| The question "))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells.len(), 5, "a row has five cells: {line}");
            (
                cells[0].to_string(),
                [cell(cells[2]), cell(cells[3]), cell(cells[4])],
            )
        })
        .collect()
}

#[test]
fn each_question_comes_to_what_the_register_says_for_a_yes_a_no_and_nobody() {
    let table = the_registers_table();
    let asked: Vec<&str> = table.iter().map(|(q, _)| q.as_str()).collect();
    assert_eq!(
        asked, QUESTIONS,
        "the register's table and the questions this test can ask are not the same list"
    );
    for (question, [yes, no, nobody]) in &table {
        for (reply, expected) in [(Reply::Yes, yes), (Reply::No, no), (Reply::Nobody, nobody)] {
            let (got, said) = replying(question, reply);
            assert_eq!(
                &got, expected,
                "{question}, answered {reply:?}, against the register:\n{said}"
            );
        }
    }
}

#[test]
fn nobody_is_never_a_yes_and_never_a_success() {
    let expected: [(&str, [Outcome; 3]); 4] = [
        (
            QUESTIONS[0],
            [outcome(DONE, 0), outcome(NOT_DONE, 0), outcome(NOT_DONE, 3)],
        ),
        (
            QUESTIONS[1],
            [outcome(DONE, 0), outcome(NOT_DONE, 0), outcome(NOT_DONE, 3)],
        ),
        (
            QUESTIONS[2],
            [outcome(DONE, 0), outcome(NOT_DONE, 3), outcome(NOT_DONE, 3)],
        ),
        (
            QUESTIONS[3],
            [outcome(DONE, 0), outcome(NOT_DONE, 0), outcome(NOT_DONE, 3)],
        ),
    ];
    for (question, [yes, no, nobody]) in expected {
        for (reply, expected) in [(Reply::Yes, yes), (Reply::No, no), (Reply::Nobody, nobody)] {
            let (got, said) = replying(question, reply);
            assert_eq!(got, expected, "{question}, answered {reply:?}:\n{said}");
        }
    }
}

#[test]
fn chive_asks_no_question_this_file_does_not_put() {
    let cli = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli.rs"),
    )
    .unwrap();
    let asked = cli.matches("[y/N]").count();
    assert_eq!(
        asked,
        QUESTIONS.len(),
        "src/cli.rs asks {asked} questions and the register's table has {}",
        QUESTIONS.len()
    );
}

#[test]
fn an_unanswered_question_names_the_flag_that_answers_it() {
    for (question, flag) in [
        (QUESTIONS[0], "--force"),
        (QUESTIONS[1], "--yes"),
        (QUESTIONS[2], "--run-commands"),
        (QUESTIONS[3], "--yes"),
    ] {
        let (_, said) = replying(question, Reply::Nobody);
        assert!(
            said.contains("nobody answered"),
            "{question}: the command does not say that nobody answered:\n{said}"
        );
        assert!(
            said.contains(flag),
            "{question}: the command does not name {flag}:\n{said}"
        );
    }
}

#[test]
fn an_empty_line_is_the_no_the_question_offers() {
    for question in [QUESTIONS[0], QUESTIONS[1], QUESTIONS[3]] {
        let asking = machine_about_to_ask(question);
        let args: Vec<&str> = asking.args.iter().map(String::as_str).collect();
        let (said, exit) = typing(&asking.env, "\n", &args);
        assert_eq!(exit, 0, "{question}, answered with an empty line:\n{said}");
        assert!(!(asking.done)(&asking.env), "{question}:\n{said}");
        assert!(!said.contains("nobody answered"), "{question}:\n{said}");
    }
}

#[test]
fn a_command_that_would_remove_nothing_asks_nobody_and_succeeds() {
    let env = Env::new("question_nothing_to_ask");
    env.put("keep.md", "x");
    env.scan();
    let out = env.ok(&["clean"]);
    assert!(out.contains("nothing to remove"), "{out}");
    assert!(!out.contains("[y/N]"), "{out}");
}

//! "The extension" is said in two places: a category is read from it, and a
//! rule is shown it as a fact. It is one thing in both: what follows the last
//! dot inside the file's own name, in lower case, and nothing where the name
//! has no such dot.

use crate::harness::Env;

/// Every file the register lists, in its order.
const FILES: [&str; 12] = [
    "Documents/notes.md",
    "Music/SONG.MP3",
    "Downloads/APP.APK",
    "README",
    ".bashrc",
    ".env",
    "prod.env",
    ".tmux.conf",
    "proj.d/README",
    "proj.d/notes.md",
    "backup.tar.gz",
    "notes.",
];

/// What the binary makes of one file: the extension a rule is shown, and the
/// category the catalog gives it. `None` is no extension, or no category.
#[derive(Debug, PartialEq, Eq)]
struct Read {
    extension: Option<String>,
    category: Option<String>,
}

fn read(extension: Option<&str>, category: Option<&str>) -> Read {
    Read {
        extension: extension.map(str::to_string),
        category: category.map(str::to_string),
    }
}

/// Whether a rule that speaks only for files whose extension is `extension`
/// speaks for `file`.
fn a_rule_is_shown(file: &str, extension: &str) -> bool {
    let env = Env::new("extension");
    env.config(&format!(
        "[[rules]]\nname = \"by extension\"\n\
         script = 'if extension == {extension:?} {{ \"not-needed\" }} else {{ () }}'\n"
    ));
    env.put(file, "x");
    env.scan();
    let entry = env.entry(file);
    match (entry.state().as_str(), entry.decided_by().as_str()) {
        ("not-needed", "rule") => true,
        ("needs-backup", "chive") => false,
        other => panic!("{file}: a scan with one rule left it {other:?}"),
    }
}

/// The category a scan gives `file`, with no rule and no recipe to say more.
fn category_of(file: &str) -> Option<String> {
    let env = Env::new("extension_category");
    env.put(file, "x");
    env.scan();
    Some(env.entry(file).category()).filter(|c| !c.is_empty())
}

/// The rows of the table under "D50" in the register.
fn the_registers_table() -> Vec<(String, Read)> {
    let register = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/spec/decisions.md"),
    )
    .unwrap();
    let entry = register
        .split("\n### D50 ")
        .nth(1)
        .expect("the register has an entry for D50");
    let cell = |text: &str| -> Option<String> {
        match text {
            "none" => None,
            quoted => Some(
                quoted
                    .strip_prefix('`')
                    .and_then(|q| q.strip_suffix('`'))
                    .unwrap_or_else(|| panic!("a cell is `a word` or none, not {quoted:?}"))
                    .to_string(),
            ),
        }
    };
    entry
        .lines()
        .skip_while(|l| !l.starts_with("| The file "))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells.len(), 3, "a row has three cells: {line}");
            (
                cell(cells[0]).expect("a row names a file"),
                Read {
                    extension: cell(cells[1]),
                    category: cell(cells[2]),
                },
            )
        })
        .collect()
}

/// Hold the binary to one row: a rule is shown exactly this extension, and
/// the catalog gives exactly this category.
fn hold(file: &str, expected: &Read) {
    let shown = expected.extension.as_deref().unwrap_or("");
    assert!(
        a_rule_is_shown(file, shown),
        "{file}: a rule is not shown the extension {shown:?}"
    );
    assert_eq!(category_of(file), expected.category, "{file}: the category");
}

#[test]
fn a_rule_and_a_category_read_the_extension_the_register_says() {
    let table = the_registers_table();
    let listed: Vec<&str> = table.iter().map(|(file, _)| file.as_str()).collect();
    assert_eq!(
        listed, FILES,
        "the register's table and the files this test lays out are not the same list"
    );
    for (file, expected) in &table {
        hold(file, expected);
    }
}

#[test]
fn the_extension_is_what_follows_the_last_dot_inside_the_name() {
    let expected = [
        read(Some("md"), Some("document")),
        read(Some("mp3"), Some("audio")),
        read(Some("apk"), None),
        read(None, None),
        read(None, None),
        read(None, None),
        read(Some("env"), Some("config")),
        read(Some("conf"), Some("config")),
        read(None, None),
        read(Some("md"), Some("document")),
        read(Some("gz"), Some("archive")),
        read(None, None),
    ];
    for (file, expected) in FILES.into_iter().zip(expected) {
        hold(file, &expected);
    }
}

#[test]
fn a_rule_is_not_shown_a_folders_name_or_a_dot_files_name_as_an_extension() {
    for (file, not_this) in [
        ("proj.d/README", "d/readme"),
        ("proj.d/README", "d"),
        (".bashrc", "bashrc"),
        (".env", "env"),
        ("Music/SONG.MP3", "MP3"),
    ] {
        assert!(
            !a_rule_is_shown(file, not_this),
            "{file}: a rule is shown the extension {not_this:?}"
        );
    }
}

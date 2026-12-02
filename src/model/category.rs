use std::fmt;

use serde::{Deserialize, Serialize};

/// What a file *is*, as its name says it.
///
/// A category is flavor only: it never implies restorability. An `.md` file
/// with no recipe is a hole, not something chive can rebuild.
///
/// Adding a variant changes the catalog format: a chive without it refuses,
/// whole, a catalog that names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Document,
    Image,
    Code,
    Config,
    Program,
    Audio,
    Video,
    Archive,
    Data,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Document => "document",
            Category::Image => "image",
            Category::Code => "code",
            Category::Config => "config",
            Category::Program => "program",
            Category::Audio => "audio",
            Category::Video => "video",
            Category::Archive => "archive",
            Category::Data => "data",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Every extension that says what a file is. `docs/spec/target-state.md`
/// carries the same table, and a test holds the two together.
const EXTENSIONS: &[(Category, &[&str])] = &[
    (
        Category::Document,
        &[
            "pdf", "doc", "docx", "txt", "md", "rtf", "odt", "xls", "xlsx", "ppt", "pptx", "tex",
        ],
    ),
    (
        Category::Image,
        &[
            "png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "tiff", "tif", "nef", "arw", "cr2",
            "dng", "orf", "raw",
        ],
    ),
    (
        Category::Code,
        &[
            "rs", "py", "ts", "js", "go", "cpp", "c", "h", "java", "rb", "lua", "sh", "zsh",
            "bash", "el", "nix",
        ],
    ),
    (
        Category::Config,
        &["toml", "yaml", "yml", "json", "xml", "conf", "ini", "env"],
    ),
    (
        Category::Program,
        &["deb", "rpm", "exe", "appimage", "snap", "dmg"],
    ),
    (
        Category::Audio,
        &["mp3", "wav", "flac", "aac", "ogg", "m4a"],
    ),
    (Category::Video, &["mp4", "mkv", "avi", "webm", "mov"]),
    (
        Category::Archive,
        &["zip", "tar", "gz", "bz2", "xz", "zst", "rar", "7z"],
    ),
    (Category::Data, &["csv", "sql", "db", "bin", "parquet"]),
];

/// The compressions a `.tar` is wrapped in: `.tar.<one of these>` is an
/// archive as a whole, whatever the last extension alone would say (D8).
const TAR_COMPRESSIONS: &[&str] = &["gz", "xz", "bz2", "zst"];

/// What follows the last dot inside a file's own name, in lower case, or
/// `None` where the name has no such dot. The dot a name begins with is part
/// of the name: `.bashrc` and `sh` have no extension, `.tmux.conf` has `conf`.
pub fn extension(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let (_before, ext) = name.trim_start_matches('.').rsplit_once('.')?;
    (!ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// Classify a path by its extension. Returns `None` for a name with no
/// extension and for an extension no category lists.
pub fn classify(path: &str) -> Option<Category> {
    let ext = extension(path)?;
    if TAR_COMPRESSIONS.contains(&ext.as_str()) && is_a_wrapped_tar(path, &ext) {
        return Some(Category::Archive);
    }
    classify_single(&ext)
}

fn is_a_wrapped_tar(path: &str, compression: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower
        .strip_suffix(compression)
        .and_then(|rest| rest.strip_suffix('.'))
        .is_some_and(|rest| rest.ends_with(".tar"))
}

fn classify_single(ext: &str) -> Option<Category> {
    EXTENSIONS
        .iter()
        .find(|(_, extensions)| extensions.contains(&ext))
        .map(|(category, _)| *category)
}

#[cfg(test)]
mod category_tests {
    use super::*;

    fn is(path: &str, expected: Category) {
        assert_eq!(classify(path), Some(expected), "for {path:?}");
    }

    #[test]
    fn simple_extensions_map_to_categories() {
        is("Pictures/photo.png", Category::Image);
        is("readme.md", Category::Document);
        is("main.rs", Category::Code);
        is("config.toml", Category::Config);
        is("game.deb", Category::Program);
        is("song.mp3", Category::Audio);
        is("clip.mp4", Category::Video);
        is("bundle.zip", Category::Archive);
        is("table.csv", Category::Data);
    }

    #[test]
    fn jpeg_is_alias_for_jpg() {
        is("a.jpeg", Category::Image);
        is("b.jpg", Category::Image);
    }

    #[test]
    fn camera_raw_formats_are_images() {
        is("DSC_0001.nef", Category::Image);
        is("img.arw", Category::Image);
        is("IMG_0001.cr2", Category::Image);
    }

    #[test]
    fn compound_tar_suffixes_are_archives() {
        is("node.tar.gz", Category::Archive);
        is("node.tar.xz", Category::Archive);
        is("node.tar.bz2", Category::Archive);
        is("node.tar.zst", Category::Archive);
    }

    #[test]
    fn bare_compression_extensions_are_archives() {
        is("node.gz", Category::Archive);
        is("node.xz", Category::Archive);
        is("node.tar", Category::Archive);
    }

    #[test]
    fn unknown_and_extensionless_are_unclassified() {
        assert_eq!(classify("README"), None);
        assert_eq!(classify(".bashrc"), None);
        assert_eq!(classify("weird.xyzzy"), None);
        assert_eq!(classify("tmp/workfile~"), None);
    }

    #[test]
    fn a_name_with_no_dot_inside_it_has_no_extension() {
        for name in [
            "bin/sh", "bin/go", "bin/lua", "bin/tar", "raw", "env", ".env", ".bashrc", ".tar",
            "..png",
        ] {
            assert_eq!(classify(name), None, "for {name:?}");
        }
    }

    #[test]
    fn a_dot_file_is_classified_by_the_extension_after_its_name() {
        is(".tmux.conf", Category::Config);
        is(".eslintrc.json", Category::Config);
        is("proj/.gitlab-ci.yml", Category::Config);
        is(".emacs.el", Category::Code);
        is(".backup.tar.zst", Category::Archive);
    }

    #[test]
    fn case_insensitive() {
        is("ReadMe.MD", Category::Document);
        is("PHOTO.PNG", Category::Image);
    }

    #[test]
    fn display_matches_serialized_spelling() {
        for c in [
            Category::Document,
            Category::Image,
            Category::Code,
            Category::Config,
            Category::Program,
            Category::Audio,
            Category::Video,
            Category::Archive,
            Category::Data,
        ] {
            assert_eq!(c.as_str(), c.to_string());
        }
        assert_eq!(Category::Archive.as_str(), "archive");
    }

    /// The rows of the Categories table in the spec: category name, then its
    /// extensions as written there.
    fn spec_table() -> Vec<(String, Vec<String>)> {
        let spec = include_str!("../../docs/spec/target-state.md");
        let section = spec
            .split("\n## Categories\n")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .expect("target-state.md has a Categories section");
        section
            .lines()
            .filter_map(|line| {
                let mut cells = line.strip_prefix("| `")?.split('|');
                let name = cells.next()?.trim().trim_end_matches('`').to_string();
                let extensions = cells
                    .next()?
                    .split(',')
                    .map(|e| e.trim().to_string())
                    .collect();
                Some((name, extensions))
            })
            .collect()
    }

    fn sorted(list: impl IntoIterator<Item = impl Into<String>>) -> Vec<String> {
        let mut out: Vec<String> = list.into_iter().map(Into::into).collect();
        out.sort();
        out
    }

    #[test]
    fn the_spec_table_and_the_code_list_the_same_extensions() {
        let spec = spec_table();
        let names: Vec<&str> = spec.iter().map(|(name, _)| name.as_str()).collect();
        let ours: Vec<&str> = EXTENSIONS.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(names, ours, "the categories, in the table's order");
        for ((name, in_spec), (_, in_code)) in spec.iter().zip(EXTENSIONS) {
            assert_eq!(
                sorted(in_spec.iter().map(String::as_str)),
                sorted(in_code.iter().copied()),
                "`{name}` in docs/spec/target-state.md against src/model/category.rs"
            );
        }
    }

    #[test]
    fn the_spec_names_every_compound_tar_extension_the_code_special_cases() {
        let spec = include_str!("../../docs/spec/target-state.md");
        let line = spec
            .lines()
            .find(|l| l.starts_with("Compound extensions:"))
            .expect("target-state.md says how compound extensions are read");
        let in_spec = line
            .split('`')
            .filter_map(|word| word.strip_prefix(".tar."))
            .collect::<Vec<_>>();
        assert_eq!(sorted(in_spec), sorted(TAR_COMPRESSIONS.iter().copied()));
    }

    #[test]
    fn no_extension_is_listed_under_two_categories() {
        let mut all: Vec<&str> = EXTENSIONS
            .iter()
            .flat_map(|(_, e)| e.iter().copied())
            .collect();
        let listed = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), listed);
    }
}

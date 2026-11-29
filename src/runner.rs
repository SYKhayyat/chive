//! The one seam through which every external program is launched.
//!
//! Programs are always run as an argv list. There is no shell entry point: a
//! value from a catalog is one argument, whatever characters it holds.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::Result;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
}

impl Output {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    pub fn ok(stdout: &str) -> Output {
        Output {
            stdout: stdout.into(),
            stderr: String::new(),
            code: Some(0),
        }
    }

    /// The same result, having printed `stdout` as well.
    pub fn with_stdout(mut self, stdout: &str) -> Output {
        self.stdout = stdout.to_string();
        self
    }

    pub fn failed(code: i32, stderr: &str) -> Output {
        Output {
            stdout: String::new(),
            stderr: stderr.into(),
            code: Some(code),
        }
    }
}

pub trait Runner {
    /// Run `argv[0]` with the rest as its arguments, capturing its output. A
    /// non-zero exit is an `Output`, not an `Err`; `Err` means it never started.
    fn run(&self, argv: &[String]) -> Result<Output>;

    /// Run a command a person may need to watch or answer: it reads this
    /// process's own input, and what it prints is shown as it is printed. The
    /// output is returned as well, to say why a failure failed.
    fn run_live(&self, argv: &[String]) -> Result<Output> {
        self.run(argv)
    }

    /// Whether `program` is on `PATH`.
    fn has_program(&self, program: &str) -> bool;
}

/// Run a command given as string slices.
pub fn run_words(runner: &dyn Runner, argv: &[&str]) -> Result<Output> {
    let owned: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    runner.run(&owned)
}

/// Copy everything `from` produces to `to` as it arrives, and keep it.
fn pass_on(mut from: impl std::io::Read, mut to: impl std::io::Write) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut chunk = [0u8; 4096];
    while let Ok(n) = from.read(&mut chunk) {
        if n == 0 {
            break;
        }
        // A closed terminal must not stop the command being drained.
        let _ = to.write_all(&chunk[..n]);
        let _ = to.flush();
        kept.extend_from_slice(&chunk[..n]);
    }
    kept
}

#[derive(Debug, Clone, Default)]
pub struct Real;

impl Runner for Real {
    fn run(&self, argv: &[String]) -> Result<Output> {
        let Some((program, args)) = argv.split_first() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "an empty command cannot be run",
            )
            .into());
        };
        let out = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()?;
        Ok(Output {
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status.code(),
        })
    }

    fn run_live(&self, argv: &[String]) -> Result<Output> {
        let Some((program, args)) = argv.split_first() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "an empty command cannot be run",
            )
            .into());
        };
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // A package manager asks its question without ending the line, so
        // bytes are passed on as they arrive rather than a line at a time.
        let out = child
            .stdout
            .take()
            .map(|pipe| std::thread::spawn(move || pass_on(pipe, std::io::stdout())));
        let err = child
            .stderr
            .take()
            .map(|pipe| std::thread::spawn(move || pass_on(pipe, std::io::stderr())));
        let status = child.wait()?;
        let collect = |handle: Option<std::thread::JoinHandle<Vec<u8>>>| {
            handle.and_then(|h| h.join().ok()).unwrap_or_default()
        };
        Ok(Output {
            stdout: String::from_utf8_lossy(&collect(out)).into_owned(),
            stderr: String::from_utf8_lossy(&collect(err)).into_owned(),
            code: status.code(),
        })
    }

    fn has_program(&self, program: &str) -> bool {
        find_on_path(program).is_some()
    }
}

/// Where `program` is on `PATH`, looked up without running it: asking a program
/// for `--version` to learn whether it exists runs it, and some answer slowly.
pub fn find_on_path(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        let p = PathBuf::from(program);
        return is_executable(&p).then_some(p);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| {
            let plain = dir.join(program);
            if cfg!(windows) {
                vec![dir.join(format!("{program}.exe")), plain]
            } else {
                vec![plain]
            }
        })
        .find(|candidate| is_executable(candidate))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

pub type Reply = dyn Fn(&[String]) -> Option<Output> + Send + Sync;

/// A runner that runs nothing: it records what chive meant to run and answers
/// from a script.
#[derive(Default)]
pub struct Mock {
    programs: Vec<String>,
    reply: Option<Box<Reply>>,
    recorded: std::sync::Mutex<Vec<String>>,
}

impl Mock {
    pub fn with_programs(programs: &[&str]) -> Mock {
        Mock {
            programs: programs.iter().map(|p| p.to_string()).collect(),
            ..Mock::default()
        }
    }

    /// Script the answers. `None` from the closure is an empty success.
    pub fn on_run<F>(&mut self, f: F)
    where
        F: Fn(&[String]) -> Option<Output> + Send + Sync + 'static,
    {
        self.reply = Some(Box::new(f));
    }

    /// Every command chive meant to run, in order, words joined by spaces.
    pub fn recorded(&self) -> Vec<String> {
        self.recorded.lock().unwrap().clone()
    }
}

impl Runner for Mock {
    fn run(&self, argv: &[String]) -> Result<Output> {
        self.recorded.lock().unwrap().push(argv.join(" "));
        Ok(self
            .reply
            .as_ref()
            .and_then(|reply| reply(argv))
            .unwrap_or_else(|| Output::ok("")))
    }

    fn has_program(&self, program: &str) -> bool {
        self.programs.iter().any(|p| p == program)
    }
}

#[cfg(test)]
mod runner_tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn a_program_is_found_on_path_without_being_run() {
        let r = Real;
        assert!(r.has_program("sh"));
        assert!(!r.has_program("definitely-not-a-real-binary-xyz"));
    }

    #[test]
    #[cfg(unix)]
    fn an_argument_is_one_argument_whatever_it_holds() {
        let out = run_words(&Real, &["printf", "%s|", "a b", "$(echo no)", "x; y"]).unwrap();
        assert_eq!(out.stdout, "a b|$(echo no)|x; y|");
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error_not_an_exit_code() {
        assert!(run_words(&Real, &["definitely-not-a-real-binary-xyz"]).is_err());
        assert!(Real.run(&[]).is_err());
    }

    #[test]
    fn the_mock_records_and_answers_from_its_script() {
        let mut m = Mock::with_programs(&["dpkg"]);
        m.on_run(|argv| (argv[0] == "dpkg").then(|| Output::ok("coreutils: /bin/ls")));
        assert!(m.has_program("dpkg"));
        assert!(!m.has_program("curl"));
        let out = run_words(&m, &["dpkg", "-S", "/bin/ls"]).unwrap();
        assert!(out.stdout.contains("coreutils"));
        assert!(run_words(&m, &["other"]).unwrap().success());
        assert_eq!(m.recorded(), ["dpkg -S /bin/ls", "other"]);
    }
}

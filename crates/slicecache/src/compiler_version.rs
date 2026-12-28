//! Whether a compiler takes `-ffile-prefix-map`: GCC 8, Clang 10 and Apple clang 13 or newer.
//!
//! The name of a compiler does not tell its version: `gcc` can be GCC 4.8 (CentOS 7), and `cc`
//! can be an old Xcode clang. Such a compiler stops on the flag, so the build fails. Thus the
//! compiler is asked: `--version` tells the kind (GCC or Clang), and for GCC `-dumpversion`
//! tells the version. A probe that fails, takes too long or gives a text that is not known
//! means "no": the compile then gets no map, and a key per folder.
//!
//! The hook runs in the client, one process per compile, so the answer is kept in a small file
//! for each compiler: its path, its real path, its size and its time of change are the key.
//! A failed or slow probe is not kept, so a later compile asks again.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The oldest GCC that takes `-ffile-prefix-map` (GCC 8 release notes).
const GCC_FLOOR: u32 = 8;
/// The oldest Clang that takes it (Clang 10 release notes).
const CLANG_FLOOR: u32 = 10;
/// The oldest Apple clang that slicecache gives it. Apple clang 12 (Xcode 12) is based on
/// LLVM 10, but that the Apple branch has the flag was not checked here, so the floor is the
/// next major: Apple clang 13 (Xcode 13, LLVM 12).
const APPLE_CLANG_FLOOR: u32 = 13;
/// The longest time that one probe may take. The first run of an Xcode shim on a busy machine
/// can take some seconds, and a probe that times out gives a key per folder (a miss) until a
/// later probe answers, so the bound is not short. A good answer is kept, so this is paid once.
const PROBE_TIME: Duration = Duration::from_secs(10);
/// The version of the format of the kept answers; a new format gives new file names.
const FORMAT: &str = "1";

/// Tells whether a compiler takes `-ffile-prefix-map`.
pub trait PrefixMapSupport: Send + Sync {
    /// `exe` as on the compile line, with the environment and folder of the compile.
    fn takes_prefix_map(&self, exe: &OsStr, env_vars: &[(OsString, OsString)], cwd: &Path) -> bool;
}

/// The kind of a compiler, from the first lines of its `--version`.
#[derive(Debug, PartialEq)]
enum Kind {
    Gcc,
    /// Clang of LLVM, with its major version.
    Clang(u32),
    /// Apple clang, with its major version.
    AppleClang(u32),
}

/// The major number at the start of `text` (`13` of `13.3.0-6ubuntu2`).
fn major(text: &str) -> Option<u32> {
    let digits = text.trim().split(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok()
}

/// The kind of the compiler from its `--version` text, or `None` when it is not known.
/// "Apple LLVM version" (Xcode 10 and older) is not known, so it gets no map.
fn kind(version_text: &str) -> Option<Kind> {
    for line in version_text.lines().take(3) {
        if let Some((_, rest)) = line.split_once("Apple clang version ") {
            return major(rest).map(Kind::AppleClang);
        }
        if line.contains("Apple LLVM version") {
            return None;
        }
        if let Some((_, rest)) = line.split_once("clang version ") {
            return major(rest).map(Kind::Clang);
        }
    }
    version_text
        .contains("Free Software Foundation")
        .then_some(Kind::Gcc)
}

/// The answer from the two texts: `--version`, and `-dumpversion` for GCC.
fn takes_map(version_text: &str, dump_version: impl FnOnce() -> Option<String>) -> Option<bool> {
    Some(match kind(version_text)? {
        Kind::Clang(major) => major >= CLANG_FLOOR,
        Kind::AppleClang(major) => major >= APPLE_CLANG_FLOOR,
        Kind::Gcc => major(&dump_version()?)? >= GCC_FLOOR,
    })
}

/// Asks the compiler, and keeps the answer in a folder.
pub struct ProbedCompilers {
    /// The folder of the kept answers; `None` asks each time.
    folder: Option<PathBuf>,
    timeout: Duration,
}

impl ProbedCompilers {
    pub fn new(folder: Option<PathBuf>) -> Self {
        ProbedCompilers {
            folder,
            timeout: PROBE_TIME,
        }
    }

    #[cfg(test)]
    fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The file of the kept answer for `program`, or `None` when it cannot be found.
    fn answer_file(&self, found: &Path, env_vars: &[(OsString, OsString)]) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        let real = std::fs::canonicalize(found).ok()?;
        let meta = std::fs::metadata(&real).ok()?;
        let mut key = blake3::Hasher::new();
        key.update(FORMAT.as_bytes());
        // The shims of Xcode in /usr/bin run the compiler of the Xcode that is selected.
        let developer_dir = var(env_vars, "DEVELOPER_DIR").unwrap_or_default();
        let selected = std::fs::read_link("/var/db/xcode_select_link").unwrap_or_default();
        let parts: [&[u8]; 4] = [
            found.as_os_str().as_encoded_bytes(),
            real.as_os_str().as_encoded_bytes(),
            developer_dir.as_encoded_bytes(),
            selected.as_os_str().as_encoded_bytes(),
        ];
        for part in parts {
            key.update(&(part.len() as u64).to_le_bytes());
            key.update(part);
        }
        for number in [meta.size() as i64, meta.mtime(), meta.mtime_nsec()] {
            key.update(&number.to_le_bytes());
        }
        Some(folder.join(key.finalize().to_hex().as_str()))
    }

    /// Ask the compiler: `None` when it cannot be run or takes too long.
    fn probe(
        &self,
        found: &Path,
        env_vars: &[(OsString, OsString)],
        cwd: &Path,
    ) -> Option<Option<bool>> {
        let version_text = self.output(found, "--version", env_vars, cwd)?;
        let mut failed = false;
        let answer = takes_map(&version_text, || {
            let text = self.output(found, "-dumpversion", env_vars, cwd);
            failed = text.is_none();
            text
        });
        (!failed).then_some(answer)
    }

    /// The standard output of `program arg`, or `None` when it fails or takes too long.
    fn output(
        &self,
        program: &Path,
        arg: &str,
        env_vars: &[(OsString, OsString)],
        cwd: &Path,
    ) -> Option<String> {
        let mut child = Command::new(program)
            .arg(arg)
            .env_clear()
            .envs(env_vars.iter().map(|(k, v)| (k, v)))
            .env("LC_ALL", "C")
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        // A thread reads, because a child of the compiler can keep the pipe open.
        let mut stdout = child.stdout.take()?;
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stdout.read_to_end(&mut text).map(|_| send.send(text));
        });
        let end = Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(2)),
                _ => break None,
            }
        };
        let Some(status) = status else {
            let _ = child.kill();
            let _ = child.wait();
            tracing::debug!("{program:?} {arg} took too long or failed");
            return None;
        };
        let text = receive
            .recv_timeout(end.saturating_duration_since(Instant::now()))
            .ok()?;
        status
            .success()
            .then(|| String::from_utf8_lossy(&text).into_owned())
    }
}

/// The value of `name` in `env_vars`.
fn var<'a>(env_vars: &'a [(OsString, OsString)], name: &str) -> Option<&'a OsStr> {
    let found = env_vars.iter().find(|(k, _)| k == name);
    found.map(|(_, v)| v.as_os_str())
}

/// The program that runs for `exe`, found as sccache finds it: a name with a `/` is relative to
/// the cwd, another name is looked up in `PATH`.
fn find(exe: &OsStr, env_vars: &[(OsString, OsString)], cwd: &Path) -> Option<PathBuf> {
    let exe = Path::new(exe);
    if exe.components().count() > 1 {
        return Some(cwd.join(exe));
    }
    let path = var(env_vars, "PATH")
        .map(OsStr::to_os_string)
        .or_else(|| std::env::var_os("PATH"))?;
    std::env::split_paths(&path)
        .map(|folder| cwd.join(folder).join(exe))
        .find(|file| {
            std::fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.mode() & 0o111 != 0)
        })
}

/// Write `text` to `file` as one step: a reader sees the old file, the new one, or none.
fn keep(file: &Path, text: &str) {
    let Some(folder) = file.parent() else {
        return;
    };
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    let written = std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&temp, text))
        .and_then(|()| std::fs::rename(&temp, file));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        tracing::debug!("the answer for a compiler is not kept in {file:?}: {e}");
    }
}

impl PrefixMapSupport for ProbedCompilers {
    fn takes_prefix_map(&self, exe: &OsStr, env_vars: &[(OsString, OsString)], cwd: &Path) -> bool {
        let Some(found) = find(exe, env_vars, cwd) else {
            return false;
        };
        let file = self.answer_file(&found, env_vars);
        if let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            match text.as_str() {
                "yes" => return true,
                "no" => return false,
                _ => {} // ask again
            }
        }
        let Some(answer) = self.probe(&found, env_vars, cwd) else {
            return false;
        };
        let answer = answer.unwrap_or(false);
        if let Some(file) = file {
            keep(&file, if answer { "yes" } else { "no" });
        }
        answer
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_kind_and_version_come_from_the_version_text() {
        let cases = [
            (
                "gcc (Ubuntu 13.3.0-6ubuntu2~24.04) 13.3.0\nCopyright (C) 2023 Free Software Foundation, Inc.",
                Some(Kind::Gcc),
            ),
            (
                "gcc (GCC) 4.8.5 20150623 (Red Hat 4.8.5-44)\nCopyright (C) 2015 Free Software Foundation, Inc.",
                Some(Kind::Gcc),
            ),
            (
                "gcc-14 (Homebrew GCC 14.2.0_1) 14.2.0\nCopyright (C) 2024 Free Software Foundation, Inc.",
                Some(Kind::Gcc),
            ),
            (
                "Apple clang version 17.0.0 (clang-1700.0.13.5)\nTarget: arm64-apple-darwin25.2.0",
                Some(Kind::AppleClang(17)),
            ),
            (
                "Apple clang version 12.0.0 (clang-1200.0.32.29)\nTarget: x86_64-apple-darwin19.6.0",
                Some(Kind::AppleClang(12)),
            ),
            (
                "Apple LLVM version 10.0.1 (clang-1001.0.46.4)\nTarget: x86_64-apple-darwin18.7.0",
                None,
            ),
            (
                "Ubuntu clang version 18.1.3 (1ubuntu1)\nTarget: x86_64-pc-linux-gnu",
                Some(Kind::Clang(18)),
            ),
            (
                "clang version 9.0.1 \nTarget: x86_64-unknown-linux-gnu",
                Some(Kind::Clang(9)),
            ),
            (
                "Homebrew clang version 19.1.7\nTarget: arm64-apple-darwin24.2.0",
                Some(Kind::Clang(19)),
            ),
            ("tcc version 0.9.27 (x86_64 Linux)", None),
            ("", None),
        ];
        for (text, expected) in cases {
            assert_eq!(kind(text), expected, "{text}");
        }
    }

    #[test]
    fn the_floors_decide() {
        let gcc = "gcc (GCC) x\nFree Software Foundation";
        for (dump, expected) in [
            ("7", false),
            ("7.5.0", false),
            ("4.8.5", false),
            ("8", true),
            ("13", true),
            ("x", false),
        ] {
            let answer = takes_map(gcc, || Some(dump.to_owned()));
            assert_eq!(
                answer,
                if dump == "x" { None } else { Some(expected) },
                "{dump}"
            );
        }
        assert_eq!(takes_map(gcc, || None), None);
        let clang = |v: &str| takes_map(&format!("clang version {v}"), || unreachable!());
        assert_eq!(clang("9.0.1"), Some(false));
        assert_eq!(clang("10.0.0"), Some(true));
        let apple = |v: &str| takes_map(&format!("Apple clang version {v}"), || unreachable!());
        assert_eq!(apple("12.0.5"), Some(false));
        assert_eq!(apple("13.0.0"), Some(true));
        assert_eq!(
            takes_map("Apple LLVM version 10.0.1", || unreachable!()),
            None
        );
    }

    #[test]
    fn a_slow_compiler_is_no_and_its_answer_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("slow-cc");
        // The compiler writes `done` after its sleep, so the probe must end before that file is
        // there. A limit on the time of the test would also count the first exec of the new
        // script, which macOS checks: at load 265 that took more than 3 s. The sleep is long, so
        // that the compiler cannot end before a probe that gets no CPU for seconds looks at it.
        let done = dir.path().join("done");
        let script = format!(
            "#!/bin/sh\nsleep 60\ntouch '{}'\necho 'clang version 18.0.0'\n",
            done.display()
        );
        write_program(&program, &script);
        let answers = dir.path().join("answers");
        let probed =
            ProbedCompilers::new(Some(answers.clone())).with_timeout(Duration::from_millis(200));
        let env = [(OsString::from("PATH"), OsString::from("/usr/bin:/bin"))];
        assert!(!probed.takes_prefix_map(program.as_os_str(), &env, dir.path()));
        assert!(!done.exists(), "the probe waited for the slow compiler");
        assert!(std::fs::read_dir(&answers).is_err(), "nothing kept");
    }

    #[test]
    fn a_program_that_is_not_found_is_no() {
        let dir = tempfile::tempdir().unwrap();
        let env = [(OsString::from("PATH"), dir.path().as_os_str().to_owned())];
        let probed = ProbedCompilers::new(None);
        assert!(!probed.takes_prefix_map("gcc".as_ref(), &env, dir.path()));
    }

    /// Write an executable script through a child process, so no file handle of this test
    /// process is open for writing when another test thread forks (`ETXTBSY` on Linux).
    pub(crate) fn write_program(file: &Path, script: &str) {
        use std::io::Write;
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("cat > \"$1\" && chmod 755 \"$1\"")
            .arg("sh")
            .arg(file)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }

    /// Run the new `program` one time with `arg` and no variables, and wait for its end, so
    /// that its next start is fast: macOS checks a new program file at its first exec, and on
    /// a busy machine that took more than 30 s. The program may fail. On Linux, a file that a
    /// test just wrote can be busy for a short time (see [`write_program`]): try again.
    pub(crate) fn first_run(program: &Path, arg: &str) {
        let limit = Instant::now() + Duration::from_secs(10);
        loop {
            let ran = Command::new(program)
                .arg(arg)
                .env_clear()
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match ran {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    assert!(Instant::now() < limit, "{} stays busy", program.display());
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => panic!("{} does not start: {e}", program.display()),
                Ok(_) => return,
            }
        }
    }
}

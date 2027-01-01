//! `slicecache setup` with a real cargo, in a home folder of its own.

mod common;

use common::cpp::{ccache_new_enough, ccache_stats, crsh_socket, required, wait_for_file, warm_up};
use common::{GROUP_KEY, Sandbox};
use std::cell::RefCell;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The file for `sh` that setup writes for CMake, in the home folder.
const ENV: &str = ".local/share/slicecache/env.sh";

/// The line that sources the env file, as setup prints it.
fn source_line(stdout: &str) -> String {
    let line = stdout
        .lines()
        .find_map(|line| line.strip_prefix("  C/C++:"));
    line.unwrap_or_else(|| panic!("no C/C++ line: {stdout}"))
        .trim()
        .to_owned()
}

/// A sandbox, its home folder, and the ccache URL that the test used.
struct Machine(Sandbox, PathBuf, RefCell<Option<String>>);

/// The helper of ccache and the server end with the test.
impl Drop for Machine {
    fn drop(&mut self) {
        if let Some(url) = self.2.borrow().as_ref() {
            let mut c = self.ccache_command(&self.0.path(""));
            c.arg("--stop-storage-helpers");
            let _ = c.env("CCACHE_REMOTE_STORAGE", url).output();
        }
        let _ = self
            .command(&self.program("sccache"))
            .arg("--stop-server")
            .output();
    }
}

impl Machine {
    fn new() -> Machine {
        Machine::with_home("home")
    }

    /// A home folder with a space in its name: the quotes and the percent-encoding then work
    /// for real.
    fn with_space() -> Machine {
        Machine::with_home("my home")
    }

    fn with_home(name: &str) -> Machine {
        let sandbox = Sandbox::new();
        let home = sandbox.path(name);
        std::fs::create_dir_all(&home).unwrap();
        Machine(sandbox, home, RefCell::new(None))
    }

    fn home(&self) -> PathBuf {
        self.1.clone()
    }

    /// `ccache` in `cwd`, with its cache and an empty config in the sandbox.
    fn ccache_command(&self, cwd: &Path) -> Command {
        self.with_ccache_dirs("ccache", cwd)
    }

    /// `program` in `cwd`, with the cache and an empty config of ccache in the sandbox.
    fn with_ccache_dirs(&self, program: &str, cwd: &Path) -> Command {
        let config = self.0.path("ccache.conf");
        if !config.exists() {
            std::fs::write(&config, "").unwrap();
        }
        let mut c = self.command(program.as_ref());
        c.current_dir(cwd)
            .env("CCACHE_DIR", self.0.path("ccache"))
            .env("CCACHE_CONFIGPATH", config);
        c
    }

    fn program(&self, name: &str) -> PathBuf {
        self.home().join(".local/share/slicecache/bin").join(name)
    }

    fn command(&self, program: &std::path::Path) -> Command {
        let rustup = || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".rustup");
        let mut c = Command::new(program);
        c.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.home())
            // Drop stops the server. The idle end is only for a test that a signal stops; it
            // is far longer than a test, so the server does not end while a test needs its
            // numbers. Only sccache requests reset this time, not ccache or `stats` requests.
            .env("SCCACHE_IDLE_TIMEOUT", "1800")
            // The default mode of durability is lazy. These tests count puts, so they use
            // immediate; a test that wants lazy puts sets lazy itself, after this.
            .env("SLICECACHE_DURABILITY", "immediate")
            // Direct mode is on by default. The CMake tests count the hits and misses of C/C++
            // compiles with direct mode off. The value reaches each start of the server: the
            // `--start-server` of a test and a compile in `sh`.
            .env("SLICECACHE_DIRECT_MODE", "false")
            .env(
                "RUSTUP_HOME",
                std::env::var_os("RUSTUP_HOME").map_or_else(rustup, PathBuf::from),
            );
        if let Some(toolchain) = std::env::var_os("RUSTUP_TOOLCHAIN") {
            c.env("RUSTUP_TOOLCHAIN", toolchain);
        }
        c
    }

    fn setup(&self, flags: &[&str], input: &str) -> Output {
        self.setup_with(flags, input, &[])
    }

    /// `setup`, with more variables after the clean environment.
    fn setup_with(&self, flags: &[&str], input: &str, env: &[(&str, &str)]) -> Output {
        let mut c = self.command(env!("CARGO_BIN_EXE_slicecache").as_ref());
        c.arg("setup").args(flags).envs(env.iter().copied());
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        // It fails when the program does not read its input.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }

    fn good_setup(&self, flags: &[&str], input: &str) -> String {
        let out = self.setup(flags, input);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.home().join(file)).unwrap()
    }

    /// A clean build of a project that has no settings for a cache.
    fn build(&self, project: &str) {
        let folder = self.0.path(project);
        std::fs::create_dir_all(folder.join("src")).unwrap();
        let manifest =
            format!("[package]\nname = \"{project}\"\nedition = \"2024\"\n[workspace]\n");
        std::fs::write(folder.join("Cargo.toml"), manifest).unwrap();
        std::fs::write(folder.join("src/lib.rs"), "pub fn f() {}").unwrap();
        let _ = std::fs::remove_dir_all(folder.join("target"));
        let mut c = self.command(env!("CARGO").as_ref());
        let out = c.current_dir(&folder).arg("build").output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }

    /// Wait for the number, because puts go on after a build.
    fn wait_for(&self, name: &str, wanted: u64) {
        self.wait_until(&format!("{name} = {wanted}"), |s| s[name] == wanted);
    }

    /// One call of `stats --json`: the numbers, or why the call failed (for example, no
    /// server runs).
    fn stats(&self) -> Result<serde_json::Value, String> {
        let mut c = self.command(&self.program("slicecache"));
        let out = c.args(["stats", "--json"]).output().unwrap();
        match serde_json::from_slice(&out.stdout) {
            Ok(stats) if out.status.success() => Ok(stats),
            _ => Err(format!(
                "{}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            )),
        }
    }

    /// Wait for the numbers, because puts go on after a build. The server gives up a put at
    /// the latest 60 s after it came (a put does not wait for the open of the store), so a
    /// longer wait cannot change the answer.
    fn wait_until(
        &self,
        what: &str,
        test: impl Fn(&serde_json::Value) -> bool,
    ) -> serde_json::Value {
        // The first start of the new program must not count: on macOS it waits for a scan of
        // the new file, which took up to 106 s on a busy machine.
        warm_up(&self.program("slicecache"));
        let end = Instant::now() + Duration::from_secs(150);
        loop {
            let last = match self.stats() {
                Ok(stats) if test(&stats) => return stats,
                Ok(stats) => stats.to_string(),
                Err(e) => e,
            };
            assert!(Instant::now() < end, "not {what}: {last}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The default store of the sandbox.
    fn store(&self) -> PathBuf {
        let caches = if cfg!(target_os = "macos") {
            "Library/Caches"
        } else {
            ".cache"
        };
        self.home().join(caches).join("slicecache")
    }

    /// Start the server, and wait until it has opened the store: no compile waits for the
    /// open (late_cache.rs), so a compile before it is a miss and its put is lost.
    fn start_server(&self) {
        let mut start = self.command(&self.program("sccache"));
        let out = start.arg("--start-server").output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() || stderr.contains("Timed out"),
            "{out:?}"
        );
        self.wait_until("the store is open", |_| true);
    }

    /// The next compile must not meet a server that still holds the store.
    fn stop_server(&self) {
        let out = self
            .command(&self.program("sccache"))
            .arg("--stop-server")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        // The server has the lock to its end; an unlock (not a close) gives it back.
        common::wait_for_unlock(&self.store().join("daemon.lock")).unwrap();
    }

    /// `sh -c script`, with the paths as `$1`, `$2` and so on.
    fn sh(&self, script: &str, args: &[&Path]) -> Output {
        let mut c = self.command("sh".as_ref());
        c.arg("-c").arg(script).arg("sh").args(args);
        c.output().unwrap()
    }
}

#[test]
fn one_command_gives_all_projects_one_cache_and_one_command_stops_it() {
    let machine = Machine::new();
    machine.good_setup(&[], "");
    let on = machine.read(".cargo/config.toml");
    machine.start_server();
    machine.build("one");
    machine.build("two");
    machine.wait_for("puts", 2);
    machine.build("one");
    machine.build("two");
    machine.wait_for("hits", 2);

    machine.good_setup(&[], "");
    assert_eq!(machine.read(".cargo/config.toml"), on);

    machine.good_setup(&["--off"], "");
    assert!(!machine.read(".cargo/config.toml").contains("sccache"));
    machine.build("one"); // it works without the cache
    let stats = machine
        .command(&machine.program("slicecache"))
        .arg("stats")
        .output();
    assert!(!stats.unwrap().status.success(), "no server runs");
}

/// Setup stops the old server, and that stop can wait some seconds for its end. Setup must say
/// so. Here the test is the old server: it holds the lock of the store, closes each connection
/// with no reply, and gives back the store 2 s after the stop (the second connection).
#[test]
fn setup_says_when_it_waits_for_the_end_of_the_old_server() {
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    let machine = Machine::new();
    let store = machine.store();
    let socket = slicecache::sccache_socket(&store);
    for folder in [store.clone(), socket.parent().unwrap().to_owned()] {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(folder).unwrap();
    }
    let lock = std::fs::File::create(store.join("daemon.lock")).unwrap();
    lock.lock().unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let server = {
        let done = done.clone();
        std::thread::spawn(move || {
            let (mut connections, mut stop_at, mut lock) = (0, None, Some(lock));
            while !done.load(SeqCst) {
                if listener.accept().is_ok() {
                    connections += 1;
                    if connections == 2 {
                        stop_at = Some(Instant::now());
                    }
                }
                if stop_at.is_some_and(|at: Instant| at.elapsed() > Duration::from_secs(2))
                    && let Some(lock) = lock.take()
                {
                    common::give_back(lock).unwrap();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    };
    let out = machine.setup(&[], "");
    done.store(true, SeqCst);
    server.join().unwrap();
    std::fs::remove_file(&socket).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{out:?}");
    let waiting = "slicecache: waiting for the old cache server to end";
    assert!(stderr.lines().any(|line| line == waiting), "{stderr}");
}

#[test]
fn share_makes_one_private_key_and_join_takes_it() {
    let first = Machine::new();
    let config = ".config/slicecache/config.toml";
    let path = first.home().join(config);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "mdns = false").unwrap();
    let said = first.good_setup(&["--share"], "");
    let text = first.read(config);
    let key = text.split('"').nth(1).unwrap();
    assert_eq!(text, format!("group_key = \"{key}\"\nmdns = false"));
    assert!(said.contains(key));
    let mode = |path: PathBuf| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(path), 0o600);
    assert!(first.good_setup(&["--share"], "").contains(key));
    assert_eq!(first.read(config), text);

    let second = Machine::new();
    second.good_setup(&["--join"], &format!(" {key}\n"));
    assert_eq!(second.read(config), format!("group_key = \"{key}\"\n"));
    assert_eq!(mode(second.home().join(config)), 0o600);
    assert!(!second.setup(&["--join"], GROUP_KEY).status.success());
    assert_eq!(second.read(config), format!("group_key = \"{key}\"\n"));
}

#[test]
fn c_and_cxx_get_the_launcher_and_off_removes_it() {
    let machine = Machine::new();
    let said = machine.good_setup(&[], "");
    let sccache = machine.program("sccache");
    let sccache = sccache.to_str().unwrap();
    let env = machine.read(ENV);
    assert_eq!(
        env.lines().next(),
        Some("# Written by slicecache setup. slicecache setup --off removes this file.")
    );
    assert!(env.contains(sccache), "{env}");
    let line = source_line(&said);
    let print = |line: &str| {
        let script = format!(
            "{line} && printf '%s\\n%s\\n' \"$CMAKE_C_COMPILER_LAUNCHER\" \"$CMAKE_CXX_COMPILER_LAUNCHER\""
        );
        machine
            .command("sh".as_ref())
            .arg("-c")
            .arg(script)
            .output()
            .unwrap()
    };
    let out = print(&line);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("{sccache}\n{sccache}\n")
    );

    machine.good_setup(&[], "");
    assert_eq!(machine.read(ENV), env);

    let said = machine.good_setup(&["--off"], "");
    assert!(!machine.home().join(ENV).exists());
    assert!(machine.program("sccache").exists());
    assert!(machine.program("slicecache").exists());
    assert!(
        said.contains("unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER"),
        "{said}"
    );
    // A shell profile that keeps the line still starts with no error.
    let script = format!(
        "{line}; printf '%s%s' \"$CMAKE_C_COMPILER_LAUNCHER\" \"$CMAKE_CXX_COMPILER_LAUNCHER\""
    );
    let out = machine
        .command("sh".as_ref())
        .arg("-c")
        .arg(script)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
}

#[test]
fn setup_adds_one_line_to_the_shell_profile_and_off_removes_it() {
    let machine = Machine::new();
    let home = machine.home();
    let user = "alias ll='ls -l'\n";
    // An older setup put its line into .zshrc.
    let older = "[ -f '/old/env.sh' ] && . '/old/env.sh' # slicecache setup\n";
    std::fs::write(home.join(".zshrc"), format!("{user}{older}")).unwrap();
    std::fs::write(home.join(".zshenv"), user).unwrap();
    let good = |env: &[(&str, &str)]| {
        let out = machine.setup_with(&[], "", env);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let said = good(&[("SHELL", "/bin/zsh")]);
    let marked = format!("{} # slicecache setup\n", source_line(&said));
    let zshenv = machine.read(".zshenv");
    assert_eq!(zshenv, format!("{user}{marked}"));
    assert_eq!(machine.read(".zshrc"), user);
    let zshenv_path = home.join(".zshenv");
    assert!(said.contains(zshenv_path.to_str().unwrap()), "{said}");
    good(&[("SHELL", "/bin/zsh")]);
    assert_eq!(machine.read(".zshenv"), zshenv);
    // A zsh that is not interactive, as a script or an IDE runs it, gets the launcher.
    let sccache = machine.program("sccache");
    let zsh = machine
        .command("zsh".as_ref())
        .args(["-c", "printf %s \"$CMAKE_CXX_COMPILER_LAUNCHER\""])
        .output();
    match zsh {
        Ok(out) => assert_eq!(out.stdout, sccache.to_str().unwrap().as_bytes()),
        Err(e) => eprintln!("no zsh check: {e}"),
    }

    good(&[("SHELL", "/bin/bash")]);
    assert!(machine.read(".bashrc").contains(&marked));
    assert!(machine.read(".profile").contains(&marked));
    assert!(!home.join(".bash_profile").exists());
    let out = machine.sh(
        ". \"$HOME/.profile\" && printf %s \"$CMAKE_CXX_COMPILER_LAUNCHER\"",
        &[],
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, sccache.to_str().unwrap().as_bytes());

    // Also an old line in .zshrc goes.
    std::fs::write(home.join(".zshrc"), format!("{user}{older}")).unwrap();
    let said = machine.good_setup(&["--off"], "");
    assert_eq!(machine.read(".zshenv"), user);
    assert_eq!(machine.read(".zshrc"), user);
    let files = [
        ".zshenv",
        ".zshrc",
        ".bashrc",
        ".bash_profile",
        ".bash_login",
        ".profile",
    ];
    for file in files {
        let text = std::fs::read_to_string(home.join(file)).unwrap_or_default();
        assert!(!text.contains("slicecache"), "{file}: {text}");
    }
    assert!(said.contains("Setup removed its line from"), "{said}");
}

/// The XDG layout of zsh: `~/.zshenv` sets ZDOTDIR. A new zsh reads `~/.zshenv`, and then the
/// files in ZDOTDIR except `.zshenv`. A zsh that gets ZDOTDIR from its parent reads only
/// `$ZDOTDIR/.zshenv`. Each of them must get the launcher.
#[test]
fn zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell() {
    let machine = Machine::new();
    let home = machine.home();
    let zdot = home.join("z");
    std::fs::create_dir_all(&zdot).unwrap();
    let export = "export ZDOTDIR=$HOME/z\n";
    std::fs::write(home.join(".zshenv"), export).unwrap();
    let user = "alias ll='ls -l'\n";
    let older = "[ -f '/old/env.sh' ] && . '/old/env.sh' # slicecache setup\n";
    std::fs::write(zdot.join(".zshrc"), format!("{user}{older}")).unwrap();
    let zsh_env = [("SHELL", "/bin/zsh"), ("ZDOTDIR", zdot.to_str().unwrap())];
    let good = |flags: &[&str]| {
        let out = machine.setup_with(flags, "", &zsh_env);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    let said = good(&[]);
    let marked = format!("{} # slicecache setup\n", source_line(&said));
    assert_eq!(machine.read(".zshenv"), format!("{export}{marked}"));
    assert_eq!(machine.read("z/.zshenv"), marked);
    assert_eq!(machine.read("z/.zshrc"), user);
    for file in [home.join(".zshenv"), zdot.join(".zshenv")] {
        assert!(said.contains(file.to_str().unwrap()), "{said}");
    }
    good(&[]);
    assert_eq!(machine.read(".zshenv"), format!("{export}{marked}"));
    assert_eq!(machine.read("z/.zshenv"), marked);

    // A new terminal (`zsh -i`) and a script (`zsh -c`) start with no ZDOTDIR; a child shell
    // gets it from its parent.
    let sccache = machine.program("sccache");
    let wanted = format!("[{}]", sccache.display());
    let script = "printf '[%s]' \"$CMAKE_CXX_COMPILER_LAUNCHER\"";
    for (flags, inherited) in [
        (&["-c"][..], false),
        (&["-i", "-c"], false),
        (&["-c"], true),
    ] {
        let mut zsh = machine.command("zsh".as_ref());
        zsh.args(flags).arg(script).stdin(Stdio::null());
        if inherited {
            zsh.env("ZDOTDIR", &zdot);
        }
        match zsh.output() {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                assert!(stdout.contains(&wanted), "{flags:?} {inherited}: {out:?}");
            }
            Err(e) => eprintln!("no zsh check: {e}"),
        }
    }

    let said = good(&["--off"]);
    assert_eq!(machine.read(".zshenv"), export);
    assert_eq!(machine.read("z/.zshenv"), "");
    assert_eq!(machine.read("z/.zshrc"), user);
    for file in [home.join(".zshenv"), zdot.join(".zshenv")] {
        assert!(said.contains(file.to_str().unwrap()), "{said}");
    }
}

#[test]
fn a_profile_that_is_not_utf8_gets_and_loses_the_line() {
    let machine = Machine::new();
    let profile = machine.home().join(".profile");
    // A Latin-1 comment.
    let user = b"# caf\xe9\nexport A=1\n";
    std::fs::write(&profile, user).unwrap();
    let out = machine.setup_with(&[], "", &[("SHELL", "/bin/sh")]);
    assert!(out.status.success(), "{out:?}");
    let marked = format!(
        "{} # slicecache setup\n",
        source_line(&String::from_utf8_lossy(&out.stdout))
    );
    let on = std::fs::read(&profile).unwrap();
    assert_eq!(on, [&user[..], marked.as_bytes()].concat());
    machine.good_setup(&["--off"], "");
    assert_eq!(std::fs::read(&profile).unwrap(), user);
    assert!(!machine.read(".cargo/config.toml").contains("slicecache"));
}

#[test]
fn a_profile_that_cannot_be_written_does_not_stop_setup_or_off() {
    let machine = Machine::new();
    // As a manager of dotfiles links it into a store that cannot be written.
    let store = machine.0.path("ro");
    std::fs::create_dir_all(&store).unwrap();
    let marked = "OLD # slicecache setup\n";
    std::fs::write(store.join("profile"), marked).unwrap();
    std::os::unix::fs::symlink(store.join("profile"), machine.home().join(".profile")).unwrap();
    let mode = |mode| std::fs::set_permissions(&store, std::fs::Permissions::from_mode(mode));
    mode(0o555).unwrap();
    let sh = [("SHELL", "/bin/sh")];
    let on = machine.setup_with(&[], "", &sh);
    let off = machine.setup_with(&["--off"], "", &sh);
    mode(0o755).unwrap();
    for out in [&on, &off] {
        assert!(out.status.success(), "{out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("by hand"), "{stderr}");
    }
    // Cargo was switched on, and off again.
    assert!(!machine.read(".cargo/config.toml").contains("slicecache"));
    assert!(!machine.home().join(ENV).exists());
    assert_eq!(machine.read(".profile"), marked);
}

#[test]
fn join_asks_for_the_key_before_it_reads_a_file() {
    // A file that changes while setup waits for the key must not be written back with its old
    // text, so no file is read before the prompt: the key is refused first.
    let machine = Machine::new();
    let cargo = machine.home().join(".cargo");
    std::fs::create_dir_all(&cargo).unwrap();
    std::fs::write(cargo.join("config.toml"), "not toml").unwrap();
    let out = machine.setup(&["--join"], "no key\n");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not a group key"), "{stderr}");
}

#[test]
fn a_refusal_changes_nothing() {
    let machine = Machine::new();
    let env = machine.home().join(ENV);
    std::fs::create_dir_all(env.parent().unwrap()).unwrap();
    std::fs::write(&env, "export A=1\n").unwrap();
    assert!(!machine.setup(&[], "").status.success());
    assert_eq!(machine.read(ENV), "export A=1\n");
    assert!(!machine.home().join(".cargo/config.toml").exists());
    assert!(!machine.program("sccache").exists());
    assert!(!machine.setup(&["--off"], "").status.success());
    assert_eq!(machine.read(ENV), "export A=1\n");
    let zsh = [("SHELL", "/bin/zsh")];
    assert!(!machine.setup_with(&[], "", &zsh).status.success());
    assert!(!machine.home().join(".zshenv").exists());
    std::fs::remove_file(&env).unwrap();

    let cargo = machine.home().join(".cargo");
    std::fs::create_dir_all(&cargo).unwrap();
    let other = "[build]\nrustc-wrapper = \"other\"\n";
    std::fs::write(cargo.join("config.toml"), other).unwrap();
    assert!(!machine.setup(&[], "").status.success());
    assert_eq!(machine.read(".cargo/config.toml"), other);
    std::fs::remove_file(cargo.join("config.toml")).unwrap();
    assert!(!machine.setup(&["--join"], "no key\n").status.success());
    assert!(!cargo.join("config.toml").exists());
    std::fs::write(cargo.join("config"), "").unwrap();
    assert!(!machine.setup(&[], "").status.success());
    assert!(!machine.program("sccache").exists());
}

#[test]
fn cmake_uses_the_launcher_and_a_rebuild_gets_hits() {
    let found = |tool: &str| {
        let out = Command::new(tool).arg("--version").output();
        out.is_ok_and(|out| out.status.success())
    };
    if !found("cmake") || !found("make") {
        let note = "skip: cmake and make are needed for this test";
        if std::env::var_os("CI").is_some() {
            panic!("{note}");
        }
        eprintln!("{note}");
        return;
    }
    let machine = Machine::new();
    let proj = machine.0.path("proj");
    std::fs::create_dir_all(&proj).unwrap();
    let file = |name: &str, text: &str| std::fs::write(proj.join(name), text).unwrap();
    file(
        "CMakeLists.txt",
        "cmake_minimum_required(VERSION 3.17)\nproject(p C CXX)\nadd_library(p STATIC a.c b.cpp)\n",
    );
    file("a.c", "int a(int x) { return x + 1; }\n");
    let cpp = "int b(int x) { return x * 2; }\n";
    file("b.cpp", cpp);
    let ok = |out: Output| assert!(out.status.success(), "{out:?}");

    let line = source_line(&machine.good_setup(&[], ""));
    machine.start_server(); // the compiles of the configure and the build count
    let configure = format!("{line} && cmake -S \"$1\" -B \"$1/build\" -G \"Unix Makefiles\"");
    let build = format!("{line} && cmake --build \"$1/build\" -j 2");
    ok(machine.sh(
        &format!("{configure} && cmake --build \"$1/build\" -j 2"),
        &[&proj],
    ));
    let cache = std::fs::read_to_string(proj.join("build/CMakeCache.txt")).unwrap();
    let sccache = machine.program("sccache");
    let sccache = sccache.to_str().unwrap();
    for language in ["C", "CXX"] {
        let wanted = format!("CMAKE_{language}_COMPILER_LAUNCHER:STRING={sccache}");
        assert!(cache.lines().any(|line| line == wanted), "no {wanted}");
    }
    let number = |stats: &serde_json::Value, name: &str| stats[name].as_u64().unwrap_or_default();
    machine.wait_until("all misses put", |s| {
        number(s, "misses") >= 2 && number(s, "puts") == number(s, "misses")
    });

    machine.stop_server();
    std::fs::remove_dir_all(proj.join("build")).unwrap();
    ok(machine.sh(&configure, &[&proj]));
    // The store must be open before the build: the gets wait for the open at most 3 s in total,
    // and a put never waits (late_cache.rs). `stats` answers only after the open. The configure can have started the server, so the status of this
    // start does not count.
    let _ = machine
        .command(sccache.as_ref())
        .arg("--start-server")
        .output();
    let before = machine.wait_until("the store open", |s| s.get("uptime_seconds").is_some());
    let (h0, m0) = (number(&before, "hits"), number(&before, "misses"));
    ok(machine.sh(&build, &[&proj]));
    let after = machine.wait_until("2 more hits", |s| number(s, "hits") >= h0 + 2);
    assert_eq!(number(&after, "misses"), m0, "{after}");
    let out = machine
        .command(sccache.as_ref())
        .arg("--show-stats")
        .output()
        .unwrap();
    let shown = String::from_utf8(out.stdout).unwrap();
    let store = format!("slicecache: {}", machine.store().display());
    assert!(shown.contains(&store), "no {store}: {shown}");

    machine.good_setup(&["--off"], "");
    assert!(!machine.home().join(ENV).exists());
    assert!(machine.program("sccache").exists());
    file("b.cpp", &format!("{cpp}int c(int x) {{ return x * 3; }}\n"));
    // No launcher variable now: the old build folder keeps its launcher.
    ok(machine.sh("cmake --build \"$1/build\"", &[&proj]));
}

/// A fake ccache for a CMake guard: each call adds a line to `calls`, then it runs the
/// compiler. Returns its folder.
fn counting_ccache(machine: &Machine) -> PathBuf {
    let folder = machine.0.path("counting");
    std::fs::create_dir_all(&folder).unwrap();
    let calls = machine.0.path("ccache-calls");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\n[ \"$1\" = --version ] && {{ echo 'ccache version 4.14.0'; exit 0; }}\nexec \"$@\"\n",
        calls.display()
    );
    std::fs::write(folder.join("ccache"), script).unwrap();
    std::fs::set_permissions(
        folder.join("ccache"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    folder
}

/// A CMake project like clang2rust: after `project()`, ccache is the launcher only when no
/// launcher is set. One file names its path with `__FILE__`, and all compile with `-g`.
fn guarded_project(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    let file = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    file(
        "CMakeLists.txt",
        "cmake_minimum_required(VERSION 3.17)\nproject(g CXX)\n\
         find_program(CCACHE_PROGRAM ccache)\n\
         if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)\n\
         \x20 set(CMAKE_CXX_COMPILER_LAUNCHER ${CCACHE_PROGRAM})\nendif()\n\
         set(CMAKE_CXX_FLAGS \"${CMAKE_CXX_FLAGS} -g\")\n\
         add_library(g STATIC src/a.cpp src/b.cpp src/c.cpp)\n",
    );
    file("src/a.cpp", "const char *a() { return __FILE__; }\n");
    file("src/b.cpp", "int b(int x) { return x * 2; }\n");
    file("src/c.cpp", "int c(int x) { return x * 3; }\n");
}

/// Phase 7, truths 13 and 14: the launcher of the env file wins over the ccache guard of a
/// project, and a second worktree at another path gets a hit for each compile, with no path
/// of the first worktree in its objects.
#[test]
fn a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects() {
    let found = |tool: &str| {
        let out = Command::new(tool).arg("--version").output();
        out.is_ok_and(|out| out.status.success())
    };
    if !found("cmake") || !found("ninja") {
        let note = "skip: cmake and ninja are needed for this test";
        if std::env::var_os("CI").is_some() || required("ninja") {
            panic!("{note}");
        }
        eprintln!("{note}");
        return;
    }
    let machine = Machine::new();
    let fake = counting_ccache(&machine);
    let (one, two) = (machine.0.path("one/g"), machine.0.path("other/two/g"));
    guarded_project(&one);
    guarded_project(&two);
    let ok = |out: Output| assert!(out.status.success(), "{out:?}");
    let configure = "cmake -S \"$1\" -B \"$1/build\" -G Ninja";
    let with_fake = format!("PATH=\"$2:$PATH\" && export PATH && {configure}");

    // Without the env file, the guard sets the fake ccache: the test can see the guard fire.
    let control = machine.0.path("control/g");
    guarded_project(&control);
    ok(machine.sh(&with_fake, &[&control, &fake]));
    let cache = std::fs::read_to_string(control.join("build/CMakeCache.txt")).unwrap();
    let wanted = format!("CCACHE_PROGRAM:FILEPATH={}", fake.join("ccache").display());
    assert!(cache.lines().any(|line| line == wanted), "no {wanted}");
    // And the build of the control really goes through the fake ccache.
    let calls = machine.0.path("ccache-calls");
    let _ = std::fs::remove_file(&calls);
    ok(machine.sh("ninja -C \"$1/build\" -j 2", &[&control]));
    let called = std::fs::read_to_string(&calls).unwrap_or_default();
    let compiles = called.lines().filter(|line| line.contains(".cpp")).count();
    assert_eq!(
        compiles, 3,
        "the control build did not call ccache: {called:?}"
    );

    let line = source_line(&machine.good_setup(&[], ""));
    machine.start_server(); // the compiles of the configure and the build count
    let _ = std::fs::remove_file(&calls);
    let sccache = machine.program("sccache");
    let launcher = format!("CMAKE_CXX_COMPILER_LAUNCHER:STRING={}", sccache.display());
    let number = |stats: &serde_json::Value, name: &str| stats[name].as_u64().unwrap_or_default();
    let settled = |s: &serde_json::Value| number(s, "puts") == number(s, "misses");
    // The checks of CMake also compile, in folders with new names: they are not counted.
    let configure_and_build = |root: &Path| {
        ok(machine.sh(&format!("{line} && {with_fake}"), &[root, &fake]));
        let cache = std::fs::read_to_string(root.join("build/CMakeCache.txt")).unwrap();
        assert!(cache.lines().any(|line| line == launcher), "no {launcher}");
        let before = machine.wait_until("all misses put", settled);
        ok(machine.sh("ninja -C \"$1/build\" -j 2", &[root]));
        before
    };

    let before = configure_and_build(&one);
    let cold = machine.wait_until("3 misses put", |s| {
        number(s, "misses") == number(&before, "misses") + 3 && settled(s)
    });
    assert_eq!(number(&cold, "hits"), number(&before, "hits"), "{cold}");

    let before = configure_and_build(&two);
    let warm = machine.wait_until("3 more hits", |s| {
        number(s, "hits") >= number(&before, "hits") + 3
    });
    assert_eq!(number(&warm, "hits"), number(&before, "hits") + 3, "{warm}");
    assert_eq!(number(&warm, "misses"), number(&before, "misses"), "{warm}");
    assert!(
        !calls.exists(),
        "ccache ran: {:?}",
        std::fs::read_to_string(&calls)
    );

    let objects = two.join("build/CMakeFiles/g.dir/src");
    let first = [one.clone(), std::fs::canonicalize(&one).unwrap()];
    for name in ["a.cpp.o", "b.cpp.o", "c.cpp.o"] {
        let object = std::fs::read(objects.join(name)).unwrap();
        for path in &first {
            let path = path.to_str().unwrap();
            assert!(!common::cpp::holds(&object, path), "{name} names {path}");
        }
    }
}

#[test]
fn conflicts_are_warnings_that_ask_for_a_new_configure() {
    let machine = Machine::new();
    let (tools, masq) = (machine.0.path("tools"), machine.0.path("masq"));
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::create_dir_all(&masq).unwrap();
    std::fs::write(tools.join("ccache"), "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(tools.join("ccache"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink("../tools/ccache", masq.join("cc")).unwrap();
    let masq = masq.to_str().unwrap();
    let path = format!("{masq}:/usr/bin:/bin");
    let env = [
        ("PATH", path.as_str()),
        ("CC", "ccache clang"),
        ("CMAKE_CXX_COMPILER_LAUNCHER", "ccache"),
        ("CCACHE_DIR", "/x"),
    ];
    let out = machine.setup_with(&[], "", &env);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<&str> = said.lines().filter(|line| !line.is_empty()).collect();
    for wanted in [
        "warning: the variable CMAKE_CXX_COMPILER_LAUNCHER is ccache, and not the sccache of slicecache; the value that is set last wins".to_owned(),
        "warning: the variable CC names ccache, a compiler cache too; with the launcher, each compile goes through two caches; set CC to the compiler only".to_owned(),
        format!("warning: cc in PATH is ccache ({masq}/cc); with the launcher, each compile goes through two caches; remove {masq} from PATH"),
        "warning: the variable CCACHE_DIR of ccache is set; if ccache also wraps your compiler, each compile goes through two caches".to_owned(),
    ] {
        assert!(lines.contains(&wanted.as_str()), "no {wanted}: {said}");
    }
    assert_eq!(
        lines.last(),
        Some(
            &"warning: a build folder that exists keeps the launcher of its first configure; configure it again after you fix this"
        ),
        "{said}"
    );
}

#[test]
fn setup_ccache_asks_for_base_dir_and_the_prefix_map_and_not_hash_dir() {
    let machine = Machine::new();
    // A ccache that is new enough, so that the test runs on each machine.
    let fake = machine.0.path("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let script = "#!/bin/sh\necho 'ccache version 4.14.0'\n";
    std::fs::write(fake.join("ccache"), script).unwrap();
    std::fs::set_permissions(fake.join("ccache"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // Setup waits 30 s for the version. The first start of a new program can take longer on a
    // loaded macOS, and a fork of another test can hold the new file open for a short time.
    let start = std::time::Instant::now();
    while Command::new(fake.join("ccache")).output().is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "the fake ccache does not run"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let path = format!("{}:/usr/bin:/bin", fake.display());
    let env = [
        ("PATH", path.as_str()),
        ("CCACHE_BASEDIR", "/p"),
        ("CCACHE_NOHASHDIR", "1"),
        ("CC", "ccache clang"),
    ];
    let out = machine.setup_with(&["--ccache"], "", &env);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stdout).unwrap();
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    for wanted in [
        "Hits from another folder need ccache's base_dir set to the project folder \
         (CCACHE_BASEDIR) and -ffile-prefix-map=<project folder>=. in the compile flags. Do not \
         set hash_dir = false (CCACHE_NOHASHDIR).",
        "For a CMake project, use the launcher only: ccache in front of the compiler too sends \
         each compile through two caches.",
    ] {
        assert!(said.contains(wanted), "no {wanted}: {said}");
    }
    let warned = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<&str> = warned.lines().collect();
    assert!(!warned.contains("CCACHE_BASEDIR"), "{warned}");
    for wanted in [
        "warning: the variable CCACHE_NOHASHDIR is set; a ccache hit from another folder can then \
         hold the paths of that folder; unset it, and add -ffile-prefix-map=<project folder>=. to \
         the compile flags",
        "warning: the variable CC names ccache, a compiler cache too; with the launcher, each \
         compile goes through two caches; set CC to the compiler only",
    ] {
        assert!(lines.contains(&wanted), "no {wanted}: {warned}");
    }
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("of ccache") && line.contains("NOHASHDIR")),
        "not as a variable of two caches: {warned}"
    );
}

/// True when ccache 4.13 or later is on `PATH`. Else the test skips, or fails when the CI
/// variable requires ccache.
fn ccache_ready() -> bool {
    let out = Command::new("ccache").arg("--version").output();
    let text = out.map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
    if ccache_new_enough(&text.unwrap_or_default()) {
        return true;
    }
    assert!(!required("ccache"), "ccache 4.13 or later is not on PATH");
    eprintln!("skipped: no ccache 4.13 or later on PATH");
    false
}

/// The URL of the ccache group in the env file.
fn ccache_url(env: &str) -> String {
    let line = env
        .lines()
        .find_map(|line| line.trim().strip_prefix("export CCACHE_REMOTE_STORAGE="));
    let value = line.unwrap_or_else(|| panic!("no ccache group: {env}"));
    value.trim_matches('\'').to_owned()
}

const HELPER: &str = "ccache-storage-slicecache";
const CCACHE_GROUP: &str = "# slicecache: ccache storage helper";

#[test]
fn setup_ccache_gives_remote_hits_and_off_removes_the_lines() {
    if !ccache_ready() {
        return;
    }
    let machine = Machine::with_space();
    let said = machine.good_setup(&["--ccache"], "");
    assert!(said.contains("ccache:"), "{said}");
    let env = machine.read(ENV);
    assert!(env.contains(CCACHE_GROUP), "{env}");
    let url = ccache_url(&env);
    assert_eq!(
        url.matches(' ').count(),
        3,
        "spaces only between the parts: {url}"
    );
    assert!(url.contains("/my%20home/"), "{url}");
    *machine.2.borrow_mut() = Some(url.clone());
    for name in ["sccache", "slicecache", HELPER] {
        assert!(machine.program(name).exists(), "{name}");
    }
    for name in ["sccache", HELPER] {
        warm_up(&machine.program(name));
    }
    // The owner by hand, and its ccache socket before the first compile: the socket comes
    // after the open of the store, so the store is open when ccache asks.
    let started = machine
        .command(&machine.program("sccache"))
        .arg("--start-server")
        .output()
        .unwrap();
    assert!(started.status.success(), "{started:?}");
    let socket = crsh_socket(&machine.store());
    assert!(
        wait_for_file(&socket, Duration::from_secs(30)),
        "{}",
        socket.display()
    );

    let src = machine.0.path("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.c"), "int a(void) { return 2; }\n").unwrap();
    let env_file = machine.home().join(ENV);
    let in_shell = |script: &str| {
        let mut c = machine.with_ccache_dirs("sh", &src);
        let out = c.arg("-c").arg(format!(". \"$1\"; {script}"));
        let out = out.arg("sh").arg(&env_file).output().unwrap();
        assert!(out.status.success(), "{script}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    for _ in 0..2 {
        let _ = std::fs::remove_file(src.join("a.o"));
        in_shell("ccache cc -c a.c -o a.o");
        assert!(src.join("a.o").exists());
    }
    let stats = ccache_stats(&in_shell("ccache --print-stats"));
    assert!(
        stats.get("remote_storage_read_hit").copied().unwrap_or(0) >= 1,
        "{stats:?}"
    );
    let settings = in_shell("ccache -p");
    for line in [
        "(environment) compression = false",
        "(environment) remote_only = true",
    ] {
        assert!(settings.contains(line), "{line}: {settings}");
    }
    machine.wait_until("2 puts", |s| s["puts"].as_u64().unwrap_or(0) >= 2);

    let off = machine.good_setup(&["--off"], "");
    assert!(!env_file.exists());
    assert!(machine.program(HELPER).exists(), "the helper stays");
    let unset = "unset CCACHE_REMOTE_STORAGE CCACHE_REMOTE_ONLY CCACHE_NOCOMPRESS";
    assert!(off.contains(unset), "{off}");
}

#[test]
fn setup_ccache_refuses_and_changes_nothing() {
    let machine = Machine::new();
    let fake = machine.0.path("fake");
    std::fs::create_dir_all(&fake).unwrap();
    std::fs::write(
        fake.join("ccache"),
        "#!/bin/sh\necho 'ccache version 4.12.1'\n",
    )
    .unwrap();
    std::fs::set_permissions(fake.join("ccache"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    let unchanged = |out: Output, says: &str| {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{stderr}");
        assert!(stderr.contains(says), "{says}: {stderr}");
        assert!(!machine.home().join(ENV).exists());
        assert!(!machine.home().join(".cargo/config.toml").exists());
        assert!(!machine.program("sccache").exists());
    };
    let old = format!("{}:{path}", fake.display());
    unchanged(
        machine.setup_with(&["--ccache"], "", &[("PATH", &old)]),
        "4.13",
    );
    if !Path::new("/usr/bin/ccache").exists() && !Path::new("/bin/ccache").exists() {
        let none = format!("{}:/usr/bin:/bin", machine.0.path("empty").display());
        let out = machine.setup_with(&["--ccache"], "", &[("PATH", &none)]);
        unchanged(out, "ccache is not on PATH");
    }
    if ccache_ready() {
        let alone = machine.0.path("alone");
        std::fs::create_dir_all(&alone).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_slicecache"), alone.join("slicecache")).unwrap();
        warm_up(&alone.join("slicecache"));
        let mut c = machine.command(&alone.join("slicecache"));
        let out = c.args(["setup", "--ccache"]).output().unwrap();
        unchanged(out, HELPER);
    }
}

#[test]
fn a_plain_setup_keeps_the_ccache_group() {
    if !ccache_ready() {
        return;
    }
    let machine = Machine::new();
    machine.good_setup(&["--ccache"], "");
    let env = machine.read(ENV);
    assert!(env.contains(CCACHE_GROUP), "{env}");
    machine.good_setup(&[], "");
    assert_eq!(machine.read(ENV), env);
}

#[test]
fn a_plain_setup_installs_the_helper_too() {
    let machine = Machine::new();
    machine.good_setup(&[], "");
    for name in ["sccache", "slicecache", HELPER] {
        assert!(machine.program(name).exists(), "{name}");
    }
    assert!(!machine.read(ENV).contains(CCACHE_GROUP));
}

/// A folder with a fake ccache 4.14 in the sandbox, and a `PATH` with it first. The fake
/// answers each call with its version, so the tests run on each machine.
fn fake_ccache(machine: &Machine) -> String {
    let fake = machine.0.path("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let script = "#!/bin/sh\necho 'ccache version 4.14.0'\n";
    std::fs::write(fake.join("ccache"), script).unwrap();
    std::fs::set_permissions(fake.join("ccache"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // Setup waits 30 s for the version; the first start of a new program can take longer.
    let start = std::time::Instant::now();
    while Command::new(fake.join("ccache")).output().is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "the fake ccache does not run"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    format!("{}:/usr/bin:/bin", fake.display())
}

fn stderr_lines(out: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&out.stderr);
    text.lines().map(str::to_owned).collect()
}

#[test]
fn setup_ccache_off_removes_only_the_ccache_group() {
    let machine = Machine::new();
    let path = fake_ccache(&machine);
    let on = machine.setup_with(&["--ccache"], "", &[("PATH", &path)]);
    assert!(on.status.success(), "{on:?}");
    let env = machine.read(ENV);
    assert!(env.contains(CCACHE_GROUP), "{env}");
    let cargo = machine.read(".cargo/config.toml");

    // A plain setup keeps the group, and says how to change it.
    let plain = machine.setup_with(&[], "", &[("PATH", &path)]);
    assert!(plain.status.success(), "{plain:?}");
    let said = String::from_utf8(plain.stdout).unwrap();
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(said.contains("ccache: still uses this cache"), "{said}");
    assert!(said.contains("run setup --ccache --off"), "{said}");
    assert_eq!(machine.read(ENV), env);

    let off = machine.setup_with(&["--ccache", "--off"], "", &[("PATH", &path)]);
    assert!(off.status.success(), "{off:?}");
    let said = String::from_utf8(off.stdout).unwrap();
    assert!(said.contains("slicecache is off for ccache"), "{said}");
    assert!(
        said.contains("unset CCACHE_REMOTE_STORAGE CCACHE_REMOTE_ONLY CCACHE_NOCOMPRESS"),
        "{said}"
    );
    let left = machine.read(ENV);
    assert!(!left.contains(CCACHE_GROUP), "{left}");
    assert!(!left.contains("CCACHE_"), "{left}");
    assert!(
        left.contains("CMAKE_C_COMPILER_LAUNCHER"),
        "the launcher stays: {left}"
    );
    assert_eq!(machine.read(".cargo/config.toml"), cargo, "cargo stays");

    // Again, and with no ccache on PATH: nothing to do.
    let none = format!("{}:/usr/bin:/bin", machine.0.path("empty").display());
    let again = machine.setup_with(&["--ccache", "--off"], "", &[("PATH", &none)]);
    assert!(again.status.success(), "{again:?}");
    let said = String::from_utf8(again.stdout).unwrap();
    assert!(said.contains("has no ccache lines"), "{said}");
    assert_eq!(machine.read(ENV), left);

    // The variables that open shells keep are a warning now, because no group sets them.
    let url = ccache_url(&env);
    let kept = [
        ("PATH", path.as_str()),
        ("CCACHE_REMOTE_STORAGE", url.as_str()),
        ("CCACHE_REMOTE_ONLY", "1"),
        ("CCACHE_NOCOMPRESS", "1"),
    ];
    let plain = machine.setup_with(&[], "", &kept);
    assert!(plain.status.success(), "{plain:?}");
    let wanted = "warning: the variables CCACHE_NOCOMPRESS, CCACHE_REMOTE_ONLY, \
                  CCACHE_REMOTE_STORAGE of ccache are set; if ccache also wraps your compiler, \
                  each compile goes through two caches";
    let lines = stderr_lines(&plain);
    assert!(lines.iter().any(|line| line == wanted), "{lines:?}");
}

#[test]
fn another_remote_storage_of_ccache_is_a_warning() {
    let machine = Machine::new();
    let path = fake_ccache(&machine);
    let env = [
        ("PATH", path.as_str()),
        ("CCACHE_REMOTE_STORAGE", "redis://other"),
    ];
    let out = machine.setup_with(&["--ccache"], "", &env);
    assert!(out.status.success(), "{out:?}");
    let wanted = "warning: the variable CCACHE_REMOTE_STORAGE of ccache is set; if ccache also \
                  wraps your compiler, each compile goes through two caches";
    let lines = stderr_lines(&out);
    assert!(lines.iter().any(|line| line == wanted), "{lines:?}");
    // The values of the group are no warning.
    let url = ccache_url(&machine.read(ENV));
    let env = [
        ("PATH", path.as_str()),
        ("CCACHE_REMOTE_STORAGE", url.as_str()),
        ("CCACHE_REMOTE_ONLY", "1"),
        ("CCACHE_NOCOMPRESS", "1"),
    ];
    let out = machine.setup_with(&[], "", &env);
    assert!(out.status.success(), "{out:?}");
    let lines = stderr_lines(&out);
    assert!(
        !lines.iter().any(|line| line.contains("CCACHE_")),
        "{lines:?}"
    );
}

#[test]
fn hash_dir_false_in_the_config_file_of_ccache_is_a_warning() {
    let machine = Machine::new();
    let path = fake_ccache(&machine);
    let default = if cfg!(target_os = "macos") {
        "Library/Preferences/ccache/ccache.conf"
    } else {
        ".config/ccache/ccache.conf"
    };
    let default = machine.home().join(default);
    std::fs::create_dir_all(default.parent().unwrap()).unwrap();
    std::fs::write(&default, "max_size = 1G\nhash_dir = false\n").unwrap();
    let other = machine.0.path("other.conf");
    std::fs::write(&other, "hash_dir = false\n").unwrap();
    let warning = |file: &Path| {
        format!(
            "warning: {} sets hash_dir = false; a ccache hit from another folder can then hold \
             the paths of that folder; remove this line, and add -ffile-prefix-map=<project \
             folder>=. to the compile flags",
            file.display()
        )
    };
    let out = machine.setup_with(&["--ccache"], "", &[("PATH", &path)]);
    assert!(out.status.success(), "{out:?}");
    let lines = stderr_lines(&out);
    assert!(lines.contains(&warning(&default)), "{lines:?}");
    let other_str = other.to_str().unwrap();
    let env = [("PATH", path.as_str()), ("CCACHE_CONFIGPATH", other_str)];
    let out = machine.setup_with(&[], "", &env);
    let lines = stderr_lines(&out);
    assert!(lines.contains(&warning(&other)), "{lines:?}");
    // A variable wins over the file.
    let env = [("PATH", path.as_str()), ("CCACHE_HASHDIR", "1")];
    let out = machine.setup_with(&[], "", &env);
    let lines = stderr_lines(&out);
    assert!(
        !lines.iter().any(|line| line.contains("hash_dir")),
        "{lines:?}"
    );
}

#[test]
fn setup_ccache_refuses_a_config_file_that_is_not_there() {
    let machine = Machine::new();
    let path = fake_ccache(&machine);
    let absent = machine.0.path("typo/config.toml");
    let out = machine.setup_with(
        &["--ccache", "--config", absent.to_str().unwrap()],
        "",
        &[("PATH", &path)],
    );
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("does not exist"), "{stderr}");
    assert!(!machine.home().join(ENV).exists());
    assert!(!machine.home().join(".cargo/config.toml").exists());
}

#[test]
fn setup_ccache_stops_when_the_helper_cannot_start() {
    let machine = Machine::new();
    let path = fake_ccache(&machine);
    // The programs to install, with a helper that is no program.
    let alone = machine.0.path("alone");
    std::fs::create_dir_all(&alone).unwrap();
    for name in ["slicecache", "sccache"] {
        let built = Path::new(env!("CARGO_BIN_EXE_slicecache")).with_file_name(name);
        std::fs::copy(built, alone.join(name)).unwrap();
        warm_up(&alone.join(name));
    }
    std::fs::write(alone.join(HELPER), [0u8, 1, 2, 3]).unwrap();
    std::fs::set_permissions(alone.join(HELPER), std::fs::Permissions::from_mode(0o755)).unwrap();
    let setup = |flags: &[&str]| {
        let mut c = machine.command(&alone.join("slicecache"));
        c.arg("setup").args(flags).env("PATH", &path);
        c.stdin(Stdio::null()).output().unwrap()
    };
    let out = setup(&["--ccache"]);
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    // Linux cannot start it; macOS gives it to `sh`, which ends with 126.
    assert!(
        stderr.contains("cannot start") || stderr.contains("does not run"),
        "{stderr}"
    );
    assert!(stderr.contains("ccache cannot use the cache"), "{stderr}");
    let helper_lines = stderr.lines().filter(|line| line.contains(HELPER));
    assert!(
        !helper_lines
            .clone()
            .any(|line| line.contains("did not end")),
        "{stderr}"
    );
    assert!(!machine.home().join(ENV).exists());
    assert!(!machine.home().join(".cargo/config.toml").exists());
    // A plain setup does not need the helper, and says nothing about it.
    let out = setup(&[]);
    assert!(out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains(HELPER), "{stderr}");
}

#[test]
fn the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start() {
    let machine = Machine::new();
    let path = fake_ccache(&machine);
    let plain = machine.setup_with(&[], "", &[("PATH", &path)]);
    assert!(plain.status.success(), "{plain:?}");
    // A new install warms sccache, and says nothing about it when that works (a unit test
    // shows that). On a busy machine the first start of the new file can take longer than its
    // time (macOS scans a new program), and that warning is the only allowed line about it.
    let stderr = String::from_utf8_lossy(&plain.stderr);
    for line in stderr.lines().filter(|line| line.contains("sccache")) {
        assert!(line.contains("did not end within"), "{stderr}");
    }
    let helper = machine.program(HELPER);
    std::fs::write(&helper, [0u8, 1, 2, 3]).unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    // The installed program copies nothing; it checks the helper that is there.
    let mut c = machine.command(&machine.program("slicecache"));
    let out = c
        .args(["setup", "--ccache"])
        .env("PATH", &path)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("ccache cannot use the cache"), "{stderr}");
    assert!(!machine.read(ENV).contains(CCACHE_GROUP));
}

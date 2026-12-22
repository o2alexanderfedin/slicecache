//! `slicecache setup` with a real cargo, in a home folder of its own.

mod common;

use common::{GROUP_KEY, Sandbox};
use std::fs::File;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

struct Machine(Sandbox);

/// The server ends with the test.
impl Drop for Machine {
    fn drop(&mut self) {
        let _ = self
            .command(&self.program("sccache"))
            .arg("--stop-server")
            .output();
    }
}

impl Machine {
    fn new() -> Machine {
        let sandbox = Sandbox::new();
        std::fs::create_dir_all(sandbox.path("home")).unwrap();
        Machine(sandbox)
    }

    fn program(&self, name: &str) -> PathBuf {
        self.0.path("home/.local/share/slicecache/bin").join(name)
    }

    fn command(&self, program: &std::path::Path) -> Command {
        let rustup = || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".rustup");
        let mut c = Command::new(program);
        c.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.0.path("home"))
            .env("SCCACHE_IDLE_TIMEOUT", "60") // a failed test leaves no server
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
        std::fs::read_to_string(self.0.path("home").join(file)).unwrap()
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
        let mut stats = serde_json::Value::Null;
        for _ in 0..200 {
            let mut c = self.command(&self.program("slicecache"));
            let out = c.args(["stats", "--json"]).output().unwrap();
            stats = serde_json::from_slice(&out.stdout).unwrap_or_default();
            if stats[name] == wanted {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{name} is not {wanted}: {stats}");
    }

    /// One call of `stats --json`. With no server, all numbers are 0.
    fn stats(&self) -> serde_json::Value {
        let mut c = self.command(&self.program("slicecache"));
        let out = c.args(["stats", "--json"]).output().unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| serde_json::json!({"hits": 0, "misses": 0, "puts": 0}))
    }

    /// Wait for the numbers, because puts go on after a build.
    fn wait_until(
        &self,
        what: &str,
        test: impl Fn(&serde_json::Value) -> bool,
    ) -> serde_json::Value {
        let mut stats = serde_json::Value::Null;
        for _ in 0..200 {
            stats = self.stats();
            if test(&stats) {
                return stats;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("not {what}: {stats}");
    }

    /// The default store of the sandbox.
    fn store(&self) -> PathBuf {
        let caches = if cfg!(target_os = "macos") {
            "home/Library/Caches"
        } else {
            "home/.cache"
        };
        self.0.path(caches).join("slicecache")
    }

    /// The next compile must not meet a server that still holds the store.
    fn stop_server(&self) {
        let out = self
            .command(&self.program("sccache"))
            .arg("--stop-server")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        {
            let lock = File::open(self.store().join("daemon.lock")).unwrap();
            lock.lock().unwrap(); // the server has it to its end
        }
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

#[test]
fn share_makes_one_private_key_and_join_takes_it() {
    let first = Machine::new();
    let config = ".config/slicecache/config.toml";
    let path = first.0.path("home").join(config);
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
    assert_eq!(mode(second.0.path("home").join(config)), 0o600);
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
    assert!(!machine.0.path("home").join(ENV).exists());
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
    let home = machine.0.path("home");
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
    let home = machine.0.path("home");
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
    let profile = machine.0.path("home/.profile");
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
    std::os::unix::fs::symlink(store.join("profile"), machine.0.path("home/.profile")).unwrap();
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
    assert!(!machine.0.path("home").join(ENV).exists());
    assert_eq!(machine.read(".profile"), marked);
}

#[test]
fn join_asks_for_the_key_before_it_reads_a_file() {
    // A file that changes while setup waits for the key must not be written back with its old
    // text, so no file is read before the prompt: the key is refused first.
    let machine = Machine::new();
    let cargo = machine.0.path("home/.cargo");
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
    let env = machine.0.path("home").join(ENV);
    std::fs::create_dir_all(env.parent().unwrap()).unwrap();
    std::fs::write(&env, "export A=1\n").unwrap();
    assert!(!machine.setup(&[], "").status.success());
    assert_eq!(machine.read(ENV), "export A=1\n");
    assert!(!machine.0.path("home/.cargo/config.toml").exists());
    assert!(!machine.program("sccache").exists());
    assert!(!machine.setup(&["--off"], "").status.success());
    assert_eq!(machine.read(ENV), "export A=1\n");
    let zsh = [("SHELL", "/bin/zsh")];
    assert!(!machine.setup_with(&[], "", &zsh).status.success());
    assert!(!machine.0.path("home/.zshenv").exists());
    std::fs::remove_file(&env).unwrap();

    let cargo = machine.0.path("home/.cargo");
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
    let before = machine.stats();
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
    assert!(!machine.0.path("home").join(ENV).exists());
    assert!(machine.program("sccache").exists());
    file("b.cpp", &format!("{cpp}int c(int x) {{ return x * 3; }}\n"));
    // No launcher variable now: the old build folder keeps its launcher.
    ok(machine.sh("cmake --build \"$1/build\"", &[&proj]));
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

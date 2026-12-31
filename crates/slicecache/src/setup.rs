//! `slicecache setup`: install the programs, and switch the cache on for all cargo projects of
//! the user. The switch is in the config file of cargo, so it also works in an IDE, which does
//! not read the variables of a shell.
//!
//! For C/C++, setup writes the file `~/.local/share/slicecache/env.sh`, which sets the compiler
//! launcher of CMake to the installed `sccache`. It adds one marked line that sources this file
//! to the shell profile of the user, and prints the line for the shells that are open. It warns
//! about settings that get in the way of the launcher. `--off` removes the file and the line.
//!
//! With `--ccache`, the env file also points ccache 4.13 or later at the cache, through the
//! storage helper `ccache-storage-slicecache` next to `sccache` (see `setup/ccache.rs`).

mod ccache;
mod conflicts;
mod launcher;

use crate::config::{self, ConfigArgs};
use anyhow::{Context, Result, bail};
use clap::Args;
use conflicts::Programs;
use slicecache_net_libp2p::GroupKey;
use std::fs::{File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The end of each line that setup writes into the file of cargo. `--off` removes these lines.
const MARK: &str = "# slicecache setup";

/// The programs that setup installs, from the folder of this program.
const PROGRAMS: [&str; 3] = ["sccache", "slicecache", ccache::HELPER];

/// The time that a call of ccache may take. It is long, because a busy machine can hold a start
/// for seconds: at a load average of 677, `ccache --version` did not end in 5 s. A ccache that
/// hangs costs this time one time.
const CCACHE_LIMIT: Duration = Duration::from_secs(30);

/// The time that the first run of each new program may take (see [`warm`]).
const WARM_LIMIT: Duration = Duration::from_secs(30);

const INSTALL: &str = "curl -fsSL https://github.com/o2alexanderfedin/slicecache/releases/latest/download/install.sh | sh";

#[derive(Args)]
pub struct SetupArgs {
    /// Also share the cache with your other machines. Makes a group key, or shows the present one
    #[arg(long, conflicts_with_all = ["join", "off"])]
    share: bool,
    /// Also share the cache with a group that exists. Asks for its group key
    #[arg(long, conflicts_with = "off")]
    join: bool,
    /// Also point ccache (4.13 or later) at the cache: its entries go to the same store, with
    /// ccache compression off. Run it again after a change of --store or --config. With --off,
    /// switch off only the ccache part
    #[arg(long)]
    ccache: bool,
    /// Switch the cache off for cargo and C/C++. The programs and the cache stay. With
    /// --ccache, only ccache is switched off
    #[arg(long)]
    off: bool,
}

pub fn run(args: SetupArgs, config_args: &ConfigArgs) -> Result<()> {
    // The prompt waits for the user, so it comes before any file is read: a file that changes
    // while setup waits is then not written back with its old text.
    let joined = if args.join {
        Some(ask_group_key()?)
    } else {
        None
    };
    let programs = config::programs_folder()?;
    let sccache = programs.join("sccache");
    let cargo_file = cargo_file()?;
    let cargo_text = read(&cargo_file)?;
    let env_file = config::env_file()?;
    let env_old = read(&env_file)?;
    let vars = config::variables();
    let home = config::home()?;
    let path_programs = conflicts::PathPrograms::new(vars.get("PATH").map(String::as_str));
    let ccache_program = path_programs.find("ccache");
    let old_url = ccache::url_in(&env_old);
    if args.off && args.ccache {
        return ccache_off(
            &env_file,
            &env_old,
            ccache_program.as_deref(),
            old_url.as_deref(),
        );
    }
    if args.off {
        launcher::check_ours(&env_old)
            .with_context(|| format!("cannot remove {}", env_file.display()))?;
        let mut profiles = Vec::new();
        for path in launcher::all_profile_files(&vars, &home) {
            let Some(old) = read_profile(&path, REMOVE_BY_HAND) else {
                continue;
            };
            let text = without_our_lines_in_bytes(&old);
            if text != old {
                profiles.push((path, text, REMOVE_BY_HAND.to_owned()));
            }
        }
        // An old helper would serve until its idle time ends.
        if let (Some(program), Some(url)) = (&ccache_program, &old_url) {
            stop_helpers(program, url);
        }
        match std::fs::remove_file(&env_file) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                return Err(e).with_context(|| format!("cannot remove {}", env_file.display()));
            }
            _ => {}
        }
        // Only the marked lines go. A file that is empty now stays.
        let removed = write_profiles(&profiles);
        let text = without_our_lines(&cargo_text);
        if text != cargo_text {
            write(&cargo_file, &text, 0o644)?;
        }
        stop_server(&sccache);
        if text.contains("slicecache") {
            bail!(
                "{} still names slicecache in lines that setup did not write; remove them by hand",
                cargo_file.display()
            );
        }
        println!(
            "slicecache is off for cargo ({}) and for C/C++ ({} is removed).",
            cargo_file.display(),
            env_file.display()
        );
        if !removed.is_empty() {
            let files = removed.iter().map(|path| path.display().to_string());
            let files = files.collect::<Vec<_>>().join(", ");
            println!("Setup removed its line from {files}.");
        }
        println!(
            "Shells that are open keep the launcher variables. In them, run: \
             unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER"
        );
        if old_url.is_some() {
            println!(
                "Shells that are open keep the ccache variables. In them, run: unset {}",
                ccache::VARIABLES.join(" ")
            );
        }
        println!(
            "A build folder that was configured with the launcher keeps it, and still uses the \
             cache, until you configure it again."
        );
        println!("The programs are still in {}.", programs.display());
        return Ok(());
    }

    // All that can be refused comes before the first change.
    let wrapper = sccache.to_str().context("the home folder is not UTF-8")?;
    let env_str = env_file.to_str().context("the home folder is not UTF-8")?;
    let new_cargo_text = with_our_lines(&cargo_text, wrapper)
        .with_context(|| format!("cannot change {}", cargo_file.display()))?;
    let helper = programs.join(ccache::HELPER);
    let helper = helper.to_str().context("the home folder is not UTF-8")?;
    let ccache_group = match args.ccache {
        true => Some(ccache_group(
            ccache_program.as_deref(),
            helper,
            config_args,
        )?),
        false => None,
    };
    let mut new_env = launcher::env_text(wrapper, &env_old)
        .with_context(|| format!("cannot change {}", env_file.display()))?;
    if let Some(group) = &ccache_group {
        new_env = launcher::with_group(&new_env, ccache::GROUP, group)?;
    }
    let source_line = launcher::source_line(env_str)?;
    let mut profile_files = launcher::profile_files(&vars, &home, |path| path.exists());
    let add_by_hand = format!("add this line to it by hand: {source_line}");
    let mut profiles = Vec::new();
    profile_files.retain(|path| {
        let Some(old) = read_profile(path, &add_by_hand) else {
            return false;
        };
        let text = launcher::with_profile_line(&old, &source_line);
        if text != old {
            profiles.push((path.clone(), text, add_by_hand.clone()));
        }
        true
    });
    // The line of an older setup in a file that the shell no longer gets it from.
    for path in launcher::old_profile_files(&vars, &home) {
        let Some(old) = read_profile(&path, REMOVE_BY_HAND) else {
            continue;
        };
        let text = without_our_lines_in_bytes(&old);
        if text != old {
            profiles.push((path, text, REMOVE_BY_HAND.to_owned()));
        }
    }
    let key = if args.share || args.join {
        Some(new_group_key(joined, config_args)?)
    } else {
        None
    };

    let helper_use = if args.ccache {
        HelperUse::Required
    } else if ccache::url_in(&new_env).is_some() {
        HelperUse::Used
    } else {
        HelperUse::Unused
    };
    install(&programs, helper_use)?;
    if let Some(key) = &key {
        key.save()?;
    }
    if new_cargo_text != cargo_text {
        write(&cargo_file, &new_cargo_text, 0o644)?;
    }
    if new_env != env_old {
        write(&env_file, &new_env, 0o644)?;
    }
    let written = write_profiles(&profiles);
    // A profile that should get the line and could not be written does not run it.
    profile_files.retain(|path| {
        let failed = profiles.iter().any(|(p, ..)| p == path) && !written.contains(path);
        !failed
    });
    stop_server(&sccache); // the next build starts the new program with the new settings
    // The endpoint of a helper does not depend on its path, so an old helper would serve on
    // until its idle time ends.
    if let Some(program) = &ccache_program {
        let new_url = ccache::url_in(&new_env);
        let urls = new_url
            .iter()
            .chain(old_url.iter().filter(|url| Some(*url) != new_url.as_ref()));
        for url in urls {
            stop_helpers(program, url);
        }
    }

    let slicecache = programs.join("slicecache");
    let slicecache = slicecache.display();
    println!("slicecache is on for all cargo projects of this user. They share one cache.");
    println!("  switch:   {}", cargo_file.display());
    println!("  C/C++:    {source_line}");
    if profile_files.is_empty() {
        println!(
            "            Run this line now, and add it to your shell profile. CMake then uses \
             slicecache in new build folders."
        );
    } else {
        let files = profile_files.iter().map(|path| path.display().to_string());
        let files = files.collect::<Vec<_>>().join(", ");
        println!(
            "            Run this line now in the shells that are open. New shells run it from \
             {files}. CMake then uses slicecache in new build folders."
        );
    }
    if ccache_group.is_some() {
        println!(
            "  ccache:   ccache 4.13 or later uses this cache through {helper} (remote_only, \
             compression off); new shells get it from {}",
            env_file.display()
        );
        println!(
            "            Hits from another folder need ccache's base_dir set to the project \
             folder (CCACHE_BASEDIR) and -ffile-prefix-map=<project folder>=. in the compile \
             flags. Do not set hash_dir = false (CCACHE_NOHASHDIR)."
        );
        println!(
            "            For a CMake project, use the launcher only: ccache in front of the \
             compiler too sends each compile through two caches."
        );
    } else if let Some(url) = &old_url {
        println!(
            "  ccache:   still uses this cache, as an earlier setup --ccache set it ({}). To \
             use the settings of this run, run setup --ccache again. To switch off only \
             ccache, run setup --ccache --off",
            url.escape_debug()
        );
    }
    let quoted = launcher::quote(wrapper);
    println!(
        "            A build folder that exists keeps its old launcher: delete its \
         CMakeCache.txt, or configure it with -DCMAKE_C_COMPILER_LAUNCHER={quoted} \
         -DCMAKE_CXX_COMPILER_LAUNCHER={quoted}"
    );
    println!("  numbers:  {slicecache} stats");
    println!("  off:      {slicecache} setup --off");
    if let Some(key) = key {
        println!("\nThis machine shares its cache with all machines that have this group key:");
        println!("  {}", key.key);
        println!("Give it only to machines that you trust. On each of them, run:");
        println!("  {INSTALL} -s -- --join");
    }
    for name in config::cargo_overrides(wrapper) {
        eprintln!("warning: the variable {name} is set and wins over this switch; unset it");
    }
    // Also for a group that an earlier `setup --ccache` wrote and this run kept.
    let new_url = ccache::url_in(&new_env);
    if new_url.is_some() {
        let file = conflicts::ccache_config_file(&vars, &home, Path::is_dir);
        // An absent file, or one that cannot be read, sets nothing.
        let text = std::fs::read_to_string(&file).ok();
        let config = text.as_deref().map(|text| (file.as_path(), text));
        if let Some(off) = conflicts::hash_dir_off(&vars, config) {
            eprintln!("warning: {off}");
        }
    }
    let found = conflicts::conflicts(&vars, &path_programs, wrapper, new_url.as_deref());
    for conflict in &found {
        eprintln!("warning: {conflict}");
    }
    if !found.is_empty() {
        eprintln!("warning: {}", conflicts::RECONFIGURE);
    }
    Ok(())
}

/// `setup --ccache --off`: remove only the ccache group from the env file, and stop its
/// helpers. The launcher, the cargo switch and the profile line stay.
fn ccache_off(
    env_file: &Path,
    env_old: &str,
    program: Option<&Path>,
    old_url: Option<&str>,
) -> Result<()> {
    let text = launcher::without_group(env_old, ccache::GROUP)
        .with_context(|| format!("cannot change {}", env_file.display()))?;
    let Some(url) = old_url else {
        println!(
            "ccache does not use slicecache: {} has no ccache lines.",
            env_file.display()
        );
        return Ok(());
    };
    write(env_file, &text, 0o644)?;
    if let Some(program) = program {
        stop_helpers(program, url);
    }
    println!(
        "slicecache is off for ccache: setup removed the ccache lines from {}. The cargo \
         switch and the launcher for CMake stay on.",
        env_file.display()
    );
    println!(
        "Shells that are open keep the ccache variables. In them, run: unset {}",
        ccache::VARIABLES.join(" ")
    );
    Ok(())
}

/// The folder of this program. Not a link to it, which can have other programs next to it.
fn own_folder() -> Result<PathBuf> {
    let own = std::env::current_exe().and_then(|own| own.canonicalize());
    let own = own.context("the path of this program")?;
    Ok(own
        .parent()
        .context("the folder of this program")?
        .to_owned())
}

/// What ccache needs of the helper after this setup.
#[derive(Clone, Copy, PartialEq)]
enum HelperUse {
    /// `--ccache`: a helper that does not run fails setup.
    Required,
    /// The env file keeps a ccache group of an earlier setup: a fault is a warning.
    Used,
    /// No ccache group: the helper is installed, and nothing is said about it.
    Unused,
}

/// Copy the programs of the folder of this program. A running program keeps its old file.
/// A missing helper is skipped unless ccache uses it. Each new `sccache` and helper runs one
/// time (see [`warm`]).
fn install(folder: &Path, helper_use: HelperUse) -> Result<()> {
    install_from(&own_folder()?, folder, helper_use, WARM_LIMIT)
}

/// [`install`] from the folder `from`. Each warm run may take `limit`.
fn install_from(from: &Path, folder: &Path, helper_use: HelperUse, limit: Duration) -> Result<()> {
    std::fs::create_dir_all(folder).with_context(|| folder.display().to_string())?;
    if from == folder.canonicalize()? {
        // Nothing to copy, but ccache must be able to start the helper that is there.
        if helper_use != HelperUse::Unused {
            check_helper(&folder.join(ccache::HELPER), helper_use, limit)?;
        }
        return Ok(());
    }
    for name in PROGRAMS {
        let source = from.join(name);
        if name == ccache::HELPER && helper_use != HelperUse::Required && !source.exists() {
            if helper_use == HelperUse::Used {
                eprintln!(
                    "warning: {} is missing, so the ccache helper is not updated; install \
                     the programs again",
                    source.display()
                );
            }
            continue;
        }
        let part = folder.join(format!(".{name}.{}", std::process::id()));
        let copied =
            std::fs::copy(&source, &part).and_then(|_| std::fs::rename(&part, folder.join(name)));
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&part);
            return Err(e).with_context(|| format!("cannot install {}", source.display()));
        }
        let path = folder.join(name);
        if name == "sccache" {
            // It ends at once, and starts no server.
            let warmed = warm(&path, &["--version"], limit);
            if let Some(fault) = sccache_fault(&path, warmed, limit) {
                eprintln!("warning: {fault}");
            }
        } else if name == ccache::HELPER {
            check_helper(&path, helper_use, limit)?;
        }
    }
    Ok(())
}

/// What is wrong with the warm run of a new `sccache` at `path`, or `None` when it ran.
fn sccache_fault(path: &Path, warmed: Warm, limit: Duration) -> Option<String> {
    let shown = path.display();
    Some(match warmed {
        Warm::Ended(status) if status.success() => return None,
        Warm::Ended(status) => format!("{shown} --version ended with {status}"),
        Warm::TimedOut => format!(
            "a first run of {shown} did not end within {} s; the first compile can miss the \
             cache",
            limit.as_secs()
        ),
        Warm::CannotStart(e) => format!("{shown} cannot start: {e}"),
    })
}

/// Run the helper one time (see [`warm`]). A helper that does not run fails `--ccache`, and is
/// a warning when the env file keeps a ccache group. With no group, nothing is said.
fn check_helper(path: &Path, helper_use: HelperUse, limit: Duration) -> Result<()> {
    let shown = path.display();
    // With no `CRSH_IPC_ENDPOINT`, the helper ends at once with the status 2.
    let fault = match warm(path, &[], limit) {
        Warm::Ended(status) if status.code() == Some(2) => return Ok(()),
        _ if helper_use == HelperUse::Unused => return Ok(()),
        Warm::TimedOut => {
            eprintln!(
                "warning: a first run of {shown} did not end within {} s; the first ccache \
                 compile can miss the cache",
                limit.as_secs()
            );
            return Ok(());
        }
        Warm::Ended(status) => format!("{shown} does not run: it ended with {status}"),
        Warm::CannotStart(e) => format!("{shown} cannot start: {e}"),
    };
    if helper_use == HelperUse::Required {
        bail!("{fault}; ccache cannot use the cache, so setup stops");
    }
    eprintln!("warning: {fault}; ccache cannot use the cache");
    Ok(())
}

/// How the first run of a new program went.
#[derive(Debug)]
enum Warm {
    Ended(ExitStatus),
    /// It did not end before the time, and was killed.
    TimedOut,
    CannotStart(std::io::Error),
}

/// Run the new `program` one time with `args`, so that the first start of a new file is over
/// before a build starts it. On macOS that start waits for a scan of the new file
/// (XprotectService); on a busy machine it can take longer than the 10 s that ccache waits for
/// its helper. A kill does not stop the scan; its result stays.
/// The program runs with no variables, so it cannot touch the state of the user, and is killed
/// when it runs longer than `limit`. Each call has its own time: a slow first program must not
/// take the time of the next one.
fn warm(program: &Path, args: &[&str], limit: Duration) -> Warm {
    let end = Instant::now() + limit;
    let mut child = loop {
        let started = Command::new(program)
            .args(args)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match started {
            Ok(child) => break child,
            // Linux: another thread forked while the file was open for the copy.
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Warm::CannotStart(e),
        }
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Warm::Ended(status),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Warm::TimedOut;
            }
        }
    }
}

/// The ccache group for the installed `helper`. It refuses, before any change, when ccache is
/// not on PATH or older than 4.13, or when the helper is not next to this program.
fn ccache_group(program: Option<&Path>, helper: &str, config_args: &ConfigArgs) -> Result<String> {
    let program = program.context("ccache is not on PATH; install ccache 4.13 or later first")?;
    match ccache_version(program, CCACHE_LIMIT)? {
        version if ccache::new_enough(version) => (),
        (major, minor, patch) => bail!(
            "{} is ccache {major}.{minor}.{patch}; slicecache needs ccache 4.13 or later, the \
             first one with storage helpers",
            program.display()
        ),
    }
    let source = own_folder()?.join(ccache::HELPER);
    let runs = std::fs::metadata(&source).is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0);
    if !runs {
        bail!(
            "{} is not next to this program, so ccache cannot use the cache; install the \
             programs again",
            source.display()
        );
    }
    let (config, store) = config::config_and_store(config_args)?;
    let config = config
        .to_str()
        .context("the path of the config file is not UTF-8")?;
    let store = store
        .to_str()
        .context("the path of the store is not UTF-8")?;
    ccache::group(helper, &ccache::remote_storage(helper, config, store))
}

/// The version of the ccache `program`, from `program --version`, which may take `limit`.
fn ccache_version(program: &Path, limit: Duration) -> Result<(u32, u32, u32)> {
    let mut c = Command::new(program);
    c.arg("--version");
    let Some((_, out)) = run_for(c, limit, true) else {
        bail!(
            "`{} --version` did not start or did not end in {} s, so setup cannot check that \
             it is ccache 4.13 or later",
            program.display(),
            limit.as_secs()
        );
    };
    ccache::version(&String::from_utf8_lossy(&out)).with_context(|| {
        format!(
            "cannot read the version of {}; slicecache needs ccache 4.13 or later",
            program.display()
        )
    })
}

/// Stop the storage helpers of ccache for `url`. Best effort: a fault is ignored.
fn stop_helpers(program: &Path, url: &str) {
    let mut c = Command::new(program);
    c.arg("--stop-storage-helpers")
        .env("CCACHE_REMOTE_STORAGE", url);
    // No output: a helper that ccache starts keeps a pipe open, and setup would wait for it.
    let _ = run_for(c, CCACHE_LIMIT, false);
}

/// Run `c` with no input, and kill it after `limit`. Its status, and with `output` its stdout
/// as far as it came before `limit`, or `None` when it did not start or did not end in time. A
/// program that leaves a process behind that holds stdout does not hold setup.
fn run_for(mut c: Command, limit: Duration, output: bool) -> Option<(ExitStatus, Vec<u8>)> {
    let end = Instant::now() + limit;
    let stdout = if output {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut child = c
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = Arc::new(Mutex::new(Vec::new()));
    let (done_tx, done) = mpsc::channel::<()>();
    if let Some(mut pipe) = child.stdout.take() {
        let out = Arc::clone(&out);
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut buf) {
                out.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .extend_from_slice(&buf[..n]);
            }
            drop(done_tx);
        });
    } else {
        drop(done_tx);
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    // The rest of the output, until the pipe closes or the time ends.
    let _ = done.recv_timeout(end.saturating_duration_since(Instant::now()));
    let out = std::mem::take(&mut *out.lock().unwrap_or_else(|e| e.into_inner()));
    Some((status, out))
}

/// It fails when no server runs, and then there is nothing to do. The output of sccache is not
/// shown, but the lines of slicecache are, when they come: the stop can wait some seconds for
/// the end of the old server, and it says so.
fn stop_server(sccache: &Path) {
    let child = Command::new(sccache)
        .arg("--stop-server")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return;
    };
    if let Some(stderr) = child.stderr.take() {
        let lines = std::io::BufRead::lines(std::io::BufReader::new(stderr));
        for line in lines.map_while(Result::ok) {
            if line.starts_with("slicecache: ") {
                eprintln!("{line}");
            }
        }
    }
    let _ = child.wait();
}

struct NewKey {
    key: String,
    file: PathBuf,
    /// The new text of the file. `None`: the file has this key already.
    text: Option<String>,
}

impl NewKey {
    fn save(&self) -> Result<()> {
        match &self.text {
            Some(text) => write(&self.file, text, 0o600),
            None => Ok(()),
        }
    }
}

/// Ask for the group key of `--join`.
fn ask_group_key() -> Result<String> {
    eprint!("Group key: ");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let line = line.trim();
    GroupKey::parse(line).context("this is not a group key, which has 64 hex characters")?;
    Ok(line.to_owned())
}

/// The key to save: `joined` (the key of `--join`), else the present one, else a new one.
fn new_group_key(joined: Option<String>, config_args: &ConfigArgs) -> Result<NewKey> {
    let (file, present) = config::group_key_in_file(config_args)?;
    let key = if let Some(joined) = joined {
        joined
    } else if let Some(present) = &present {
        present.clone()
    } else {
        let mut bytes = [0; 32];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        hex::encode(bytes)
    };
    let text = match present {
        Some(present) if present == key => None,
        Some(_) => bail!(
            "{} has another group key; remove it there first",
            file.display()
        ),
        // First, because a key at the end could belong to a table.
        None => Some(format!("group_key = \"{key}\"\n{}", read(&file)?)),
    };
    Ok(NewKey { key, file, text })
}

fn cargo_file() -> Result<PathBuf> {
    let folder = config::cargo_home()?;
    let old = folder.join("config");
    if old.exists() {
        bail!(
            "cargo reads {} and not config.toml; rename it to config.toml first",
            old.display()
        );
    }
    Ok(folder.join("config.toml"))
}

fn without_our_lines(text: &str) -> String {
    // Whole lines go, so the rest is UTF-8 still.
    String::from_utf8_lossy(&without_our_lines_in_bytes(text.as_bytes())).into_owned()
}

/// [`without_our_lines`] for a shell profile, which need not be UTF-8.
fn without_our_lines_in_bytes(text: &[u8]) -> Vec<u8> {
    let lines = text.split_inclusive(|&b| b == b'\n');
    lines
        .filter(|line| !line.trim_ascii_end().ends_with(MARK.as_bytes()))
        .flatten()
        .copied()
        .collect()
}

fn with_our_lines(text: &str, wrapper: &str) -> Result<String> {
    let mut text = without_our_lines(text);
    let value = |text: &str, key: &str| -> Result<Option<toml::Value>> {
        let table: toml::Table = toml::from_str(text)?;
        Ok(table.get("build").and_then(|build| build.get(key)).cloned())
    };
    let on = toml::Value::Boolean(false);
    let mut lines = String::new();
    match value(&text, "rustc-wrapper")? {
        // A JSON string is a TOML string too.
        None => {
            lines += &format!(
                "rustc-wrapper = {} {MARK}\n",
                serde_json::to_string(wrapper)?
            )
        }
        Some(other) if other.as_str() == Some(wrapper) => {}
        Some(other) => bail!("it has another `rustc-wrapper`: {other:?}; remove it first"),
    }
    match value(&text, "incremental")? {
        None => lines += &format!("incremental = false {MARK}\n"),
        Some(other) if other == on => {}
        Some(_) => bail!("it has `incremental = true`, which stops the cache; remove it first"),
    }
    if lines.is_empty() {
        return Ok(text);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let mut end = 0;
    let header = text.split_inclusive('\n').find_map(|line| {
        end += line.len();
        let code = line.split('#').next().unwrap_or_default();
        (code.trim() == "[build]").then_some(end)
    });
    match header {
        Some(end) => text.insert_str(end, &lines),
        None => text += &format!("[build]\n{lines}"),
    }
    // For example `build = {}` or `build.jobs = 4` has no header, and takes no second table.
    let right = value(&text, "rustc-wrapper")
        .is_ok_and(|v| v.is_some_and(|v| v.as_str() == Some(wrapper)))
        && value(&text, "incremental").is_ok_and(|v| v == Some(on));
    if !right {
        bail!("write its `build` settings as a table `[build]`, and run setup again");
    }
    Ok(text)
}

/// What the user does by hand when setup cannot remove its line from a profile.
const REMOVE_BY_HAND: &str = "remove the line that ends in `# slicecache setup` by hand";

/// A shell profile, or `None` with a warning when it cannot be read. A profile is not needed
/// for cargo, so a fault there does not stop setup; `by_hand` says what to do instead.
fn read_profile(path: &Path, by_hand: &str) -> Option<Vec<u8>> {
    match read_bytes(path) {
        Ok(text) => Some(text),
        Err(e) => {
            eprintln!("warning: cannot read {}: {e:#}; {by_hand}", path.display());
            None
        }
    }
}

/// Write the new texts of shell profiles. A fault is a warning that says what to do by hand,
/// and the other files are still written. Returns the files that were written.
fn write_profiles(profiles: &[(PathBuf, Vec<u8>, String)]) -> Vec<PathBuf> {
    let mut written = Vec::new();
    for (path, text, by_hand) in profiles {
        match write(path, text, 0o644) {
            Ok(()) => written.push(path.clone()),
            Err(e) => eprintln!("warning: {e:#}; {by_hand}"),
        }
    }
    written
}

/// An absent file is empty.
fn read(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        other => other.with_context(|| path.display().to_string()),
    }
}

/// [`read`] for a shell profile, which need not be UTF-8.
fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    match std::fs::read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        other => other.with_context(|| path.display().to_string()),
    }
}

/// Replace the file in one step. An old file keeps its permissions, but never more than `mode`.
/// A file with more than one hard link is written in place, so that all its names keep it.
fn write(path: &Path, text: impl AsRef<[u8]>, mode: u32) -> Result<()> {
    let text = text.as_ref();
    // The file can be a link into a folder of dotfiles, and the link must stay.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let metadata = std::fs::metadata(&path);
    let links = metadata.as_ref().map_or(1, |old| old.nlink());
    let old = metadata.map_or(mode, |old| old.permissions().mode());
    if links > 1 {
        // Not one step, and no backup: a crash in the write leaves a part of the text.
        let in_place = || -> std::io::Result<()> {
            let mut file = OpenOptions::new().write(true).truncate(true).open(&path)?;
            // Before the text, which can be a key.
            file.set_permissions(Permissions::from_mode(old & mode))?;
            file.write_all(text)?;
            file.sync_all()
        };
        return in_place().with_context(|| format!("cannot write {}", path.display()));
    }
    let write = || -> std::io::Result<()> {
        let folder = path.parent().unwrap_or(Path::new("/"));
        std::fs::create_dir_all(folder)?;
        let part = folder.join(format!(".slicecache-setup.{}", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)?;
        let done = file
            .write_all(text)
            .and_then(|()| file.set_permissions(Permissions::from_mode(old & mode)))
            .and_then(|()| file.sync_all())
            .and_then(|()| std::fs::rename(&part, &path));
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        done
    };
    write().with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: &str = "rustc-wrapper = \"/p/sccache\" # slicecache setup\nincremental = false # slicecache setup\n";

    /// A program `name` in `folder` that runs the shell `script`.
    fn script(folder: &Path, name: &str, script: &str) -> PathBuf {
        let path = folder.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn warm_runs_the_helper_one_time_with_no_variables() {
        let folder = tempfile::tempdir().unwrap();
        let marker = folder.path().join("ran");
        let m = marker.display();
        let helper = script(
            folder.path(),
            "helper",
            &format!("echo \"[$HOME][$CARGO][$CRSH_IPC_ENDPOINT][$*]\" >> '{m}'; exit 2"),
        );
        // The first exec of a new file can take longer than the limit on a busy Mac; this
        // test checks what `warm` runs, not that time.
        crate::compiler_version::tests::first_run(&helper, "first");
        std::fs::remove_file(&marker).unwrap();
        let warmed = warm(&helper, &["--version"], Duration::from_secs(30));
        assert!(
            matches!(warmed, Warm::Ended(s) if s.code() == Some(2)),
            "{warmed:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap(),
            "[][][][--version]\n"
        );
    }

    #[test]
    fn warm_stops_waiting_for_a_slow_helper() {
        let folder = tempfile::tempdir().unwrap();
        // The helper writes `done` after its sleep, so `warm` must end before that file is
        // there. A limit on the time of the test would also count the first exec of the new
        // script, which macOS checks: at load 600 the call took 13 s with a limit of 300 ms.
        let done = folder.path().join("done");
        let body = format!("sleep 60\ntouch '{}'", done.display());
        let helper = script(folder.path(), "helper", &body);
        let warmed = warm(&helper, &[], Duration::from_millis(300));
        assert!(matches!(warmed, Warm::TimedOut), "{warmed:?}");
        assert!(!done.exists(), "warm waited for the slow helper");
    }

    #[test]
    fn warm_tells_a_helper_that_does_not_start_from_a_slow_one() {
        let folder = tempfile::tempdir().unwrap();
        let warmed = warm(&folder.path().join("none"), &[], Duration::from_secs(1));
        assert!(matches!(warmed, Warm::CannotStart(_)), "{warmed:?}");
        let not_a_program = folder.path().join("data");
        std::fs::write(&not_a_program, [0u8, 1, 2, 3]).unwrap();
        std::fs::set_permissions(&not_a_program, Permissions::from_mode(0o755)).unwrap();
        // Linux refuses it; macOS gives it to `sh`, which ends with 126. Both end at once after
        // the start, so the limit only guards the test: at load 600 the first exec of the new
        // file took more than 5 s.
        let warmed = warm(&not_a_program, &[], Duration::from_secs(120));
        let refused = matches!(warmed, Warm::CannotStart(_))
            || matches!(warmed, Warm::Ended(s) if s.code() == Some(126));
        assert!(refused, "{warmed:?}");
    }

    /// The first start of a new sccache can take all of its time (on macOS, a check of the new
    /// file that is slow on a busy machine). The check of the helper after it must
    /// still get time of its own.
    #[test]
    fn a_slow_first_sccache_does_not_take_the_time_of_the_helper_check() {
        let from = tempfile::tempdir().unwrap();
        script(from.path(), "sccache", "exec /bin/sleep 30");
        script(from.path(), "slicecache", "exit 0");
        let helper = from.path().join(ccache::HELPER);
        std::fs::write(&helper, [0u8, 1, 2, 3]).unwrap();
        std::fs::set_permissions(&helper, Permissions::from_mode(0o755)).unwrap();
        let to = tempfile::tempdir().unwrap();
        let limit = Duration::from_secs(3);
        let start = Instant::now();
        match install_from(from.path(), to.path(), HelperUse::Required, limit) {
            Err(fault) => {
                let fault = format!("{fault:#}");
                assert!(fault.contains("ccache cannot use the cache"), "{fault}");
            }
            // On a busy machine the first exec of the helper can also take more than its limit
            // (at load 600 it did), and the check only warns. Then the check had all of its own
            // time: the sccache took its limit, and the helper one more.
            Ok(()) => assert!(start.elapsed() >= 2 * limit, "{:?}", start.elapsed()),
        }
    }

    #[test]
    fn a_new_sccache_that_runs_gets_no_warning() {
        use std::os::unix::process::ExitStatusExt;
        let (path, limit) = (Path::new("/p/sccache"), Duration::from_secs(30));
        let fault = |warmed| sccache_fault(path, warmed, limit);
        assert_eq!(fault(Warm::Ended(ExitStatus::from_raw(0))), None);
        let failed = fault(Warm::Ended(ExitStatus::from_raw(1 << 8))).unwrap();
        assert!(failed.contains("--version ended with"), "{failed}");
        let slow = fault(Warm::TimedOut).unwrap();
        assert!(slow.contains("did not end within 30 s"), "{slow}");
    }

    #[test]
    fn a_ccache_that_does_not_answer_in_time_is_named_so() {
        let folder = tempfile::tempdir().unwrap();
        let ccache = script(
            folder.path(),
            "ccache",
            "[ \"$1\" = --version ] && /bin/sleep 30\necho 'ccache version 4.14.0'",
        );
        crate::compiler_version::tests::first_run(&ccache, "first");
        let start = Instant::now();
        let e = ccache_version(&ccache, Duration::from_secs(1)).unwrap_err();
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
        let e = format!("{e:#}");
        assert!(
            e.contains("--version` did not start or did not end in 1 s"),
            "{e}"
        );

        let ccache = script(folder.path(), "old", "echo 'ccache version 4.12.1'");
        crate::compiler_version::tests::first_run(&ccache, "first");
        assert_eq!(ccache_version(&ccache, CCACHE_LIMIT).unwrap(), (4, 12, 1));
        let ccache = script(folder.path(), "other", "echo 'other 1.0'");
        crate::compiler_version::tests::first_run(&ccache, "first");
        let e = format!("{:#}", ccache_version(&ccache, CCACHE_LIMIT).unwrap_err());
        assert!(e.contains("cannot read the version of"), "{e}");
    }

    #[test]
    fn run_for_does_not_wait_for_a_process_that_the_program_leaves() {
        let folder = tempfile::tempdir().unwrap();
        let ccache = script(
            folder.path(),
            "ccache",
            "echo 'ccache version 4.14.0'; /bin/sleep 30 & exit 0",
        );
        // macOS can hold the first start of a new program for some seconds (it checks the
        // file), which is longer than the 2 s limit below. Start it once with no limit first.
        Command::new(&ccache)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        for output in [false, true] {
            let start = Instant::now();
            let ran = run_for(Command::new(&ccache), Duration::from_secs(2), output);
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{output}: {:?}",
                start.elapsed()
            );
            let (status, out) = ran.expect("it ended");
            assert!(status.success());
            if output {
                assert_eq!(out, b"ccache version 4.14.0\n");
            }
        }
    }

    #[test]
    fn each_kind_of_file_gets_the_lines_one_time_and_loses_them_again() {
        for (before, on) in [
            ("", format!("[build]\n{OURS}")),
            (
                "[net]\nretry = 3",
                format!("[net]\nretry = 3\n[build]\n{OURS}"),
            ),
            (
                "[build] # mine\njobs = 4\n\n[net]\nretry = 3\n",
                format!("[build] # mine\n{OURS}jobs = 4\n\n[net]\nretry = 3\n"),
            ),
        ] {
            assert_eq!(with_our_lines(before, "/p/sccache").unwrap(), on);
            assert_eq!(with_our_lines(&on, "/p/sccache").unwrap(), on);
            let off = without_our_lines(&on);
            assert!(!off.contains("sccache"), "{off}");
            assert_eq!(with_our_lines(&off, "/p/sccache").unwrap(), on);
        }
    }

    #[test]
    fn a_file_with_a_hard_link_keeps_it() {
        let folder = tempfile::tempdir().unwrap();
        let (file, link) = (folder.path().join("profile"), folder.path().join("copy"));
        std::fs::write(&file, "old\n").unwrap();
        std::fs::hard_link(&file, &link).unwrap();
        std::fs::set_permissions(&file, Permissions::from_mode(0o644)).unwrap();
        // As for the key file: never more than the mode that is asked for.
        write(&file, "new\n", 0o600).unwrap();
        assert_eq!(std::fs::read_to_string(&link).unwrap(), "new\n");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
        let mode = std::fs::metadata(&link).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_profile_that_is_a_link_stays_a_link() {
        // As a manager of dotfiles links a profile into its own folder.
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("dotfiles");
        let link = folder.path().join(".profile");
        std::fs::write(&target, "old\n").unwrap();
        std::fs::set_permissions(&target, Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        write(&link, "new\n", 0o644).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new\n");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
    }

    #[test]
    fn settings_of_the_user_are_not_changed() {
        for text in [
            "[build]\nrustc-wrapper = \"other\"\n",
            "[build]\nincremental = true\n",
            "build.jobs = 4\n",
            "build = { jobs = 4 }\n",
            "not toml",
        ] {
            assert!(with_our_lines(text, "/p/sccache").is_err(), "{text}");
        }
        let by_hand = "[build]\nrustc-wrapper = \"/p/sccache\"\nincremental = false\n";
        assert_eq!(with_our_lines(by_hand, "/p/sccache").unwrap(), by_hand);
        assert_eq!(without_our_lines(by_hand), by_hand);
    }
}

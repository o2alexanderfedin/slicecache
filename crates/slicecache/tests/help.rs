//! `--help` of the real binary and the settings table of docs/setup.md name the same settings:
//! each flag, variable and key in the file of the table is in each help, and each variable of a
//! help is in the table.

mod common;

use common::Sandbox;

/// One row of the settings table of docs/setup.md.
#[derive(Debug)]
struct Row {
    /// `None`: the setting has no flag.
    flag: Option<String>,
    variable: String,
    /// `None`: the setting has no key in the config file.
    key: Option<String>,
}

/// The text in the first pair of backticks of `cell`, when the cell starts with one.
fn code(cell: &str) -> Option<String> {
    let rest = cell.trim().strip_prefix('`')?;
    Some(rest[..rest.find('`')?].to_owned())
}

/// The rows of the table under `## Settings` in docs/setup.md.
fn rows() -> Vec<Row> {
    let doc = include_str!("../../../docs/setup.md");
    let (_, after) = doc
        .split_once("\n## Settings\n")
        .expect("a section Settings");
    let mut rows = Vec::new();
    for line in after.lines().skip_while(|line| !line.starts_with('|')) {
        let Some(line) = line.strip_prefix('|') else {
            break;
        };
        let cells: Vec<&str> = line.split('|').collect();
        let Some(variable) = code(cells[2]) else {
            continue; // the head and the line below it
        };
        // A flag cell is `--name VALUE`; the flag is its first word.
        let flag = code(cells[1]).map(|text| text.split(' ').next().unwrap().to_owned());
        let key = code(cells[3]);
        if flag.is_none() || key.is_none() {
            let reasons = [(&flag, cells[1]), (&key, cells[3])];
            for (value, cell) in reasons {
                if value.is_none() {
                    assert!(cell.trim().starts_with("none, because"), "{line}");
                }
            }
        }
        rows.push(Row {
            flag,
            variable,
            key,
        });
    }
    assert!(rows.len() > 10, "{rows:?}");
    rows
}

/// The help of `args` (`--help` and the subcommands before it).
fn help(sandbox: &Sandbox, args: &[&str]) -> String {
    let out = sandbox.client().command(args).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The parts of `help` that each describe one setting. A part starts at a line with less than
/// 10 spaces before its text: the head of an option (`--store <DIR>`) or a variable with no flag.
fn parts(help: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for line in help.lines() {
        let text = line.trim_start();
        let head = !text.is_empty() && line.len() - text.len() < 10;
        if head || parts.is_empty() {
            parts.push(String::new());
        }
        let part = parts.last_mut().unwrap();
        part.push_str(text);
        part.push(' ');
    }
    parts
}

/// The part of `help` for `row`: the option with `[env: <variable>=]`, or the part that starts
/// with the variable.
fn part_of<'a>(parts: &'a [String], row: &Row) -> &'a str {
    let env = format!("[env: {}=", row.variable);
    let found = parts.iter().find(|part| match &row.flag {
        Some(flag) => part.starts_with(&format!("{flag} ")) && part.contains(&env),
        None => part.starts_with(&format!("{} ", row.variable)),
    });
    found.unwrap_or_else(|| panic!("no part for {row:?}"))
}

/// Each `SLICECACHE_*` name in `text`.
fn variables(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (at, _) in text.match_indices("SLICECACHE_") {
        let rest = &text[at..];
        let end = rest
            .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
            .unwrap_or(rest.len());
        names.push(rest[..end].to_owned());
    }
    names
}

#[test]
fn each_help_has_each_setting_of_the_docs_with_its_key_in_the_file() {
    let sandbox = Sandbox::new();
    let rows = rows();
    let commands: [&[&str]; 7] = [
        &["--help"],
        &["setup", "--help"],
        &["daemon", "--help"],
        &["put", "--help"],
        &["get", "--help"],
        &["stats", "--help"],
        &["share-target", "--help"],
    ];
    for args in commands {
        let help = help(&sandbox, args);
        let parts = parts(&help);
        for row in &rows {
            let part = part_of(&parts, row);
            let key = match &row.key {
                Some(key) => format!("[key in the file: {key}]"),
                None => "[key in the file: none, because".to_owned(),
            };
            assert!(part.contains(&key), "{args:?}: {key} not in: {part}");
            assert!(
                part.contains("[default: "),
                "{args:?}: no default in: {part}"
            );
        }
        for name in variables(&help) {
            let known = rows.iter().any(|row| row.variable == name);
            assert!(
                known,
                "{args:?}: {name} is in the help but not in docs/setup.md"
            );
        }
    }
}

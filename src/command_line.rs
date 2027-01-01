//! What each command of `zeno` takes on its command line, and the
//! refusal of a word it does not (decision 74).
//!
//! `main` pulls each option out of the words wherever it stands, for
//! every command, so a word no command knows used to be dropped in
//! silence: `zeno build --no-colector` built with a collector, and said
//! nothing. Here, before anything is read, built, checked, formatted or
//! run, each word of the command line is held against what that
//! command uses. A word that is not one is refused, with the nearest
//! option of the command when one is a letter or two away, and an
//! option of another command is refused naming the command it belongs
//! to.
//!
//! The commands that already say what they take (`new`, `search`,
//! `publish`, `registry`, `convert`, `repl`) keep their own words, and
//! are not in the table.

/// What a command takes: options that stand alone, options followed by
/// a value, and how many files or folders.
struct Takes {
    alone: &'static [&'static str],
    valued: &'static [&'static str],
    files: Files,
}

#[derive(Clone, Copy, PartialEq)]
enum Files {
    /// No file at all (`zeno lsp`, `zeno playground`).
    None,
    /// At most one (`zeno fetch [folder]`).
    AtMostOne,
    /// One: what more there is, is refused (`zeno build x.zeno`).
    One,
    /// Any number (`zeno test`, `zeno format`).
    Many,
}

/// The options of a build that `zeno test` takes only with `--build`,
/// which builds the tests as `zeno build` builds a program. `--fast`,
/// `--minimal`, `--web` and `--target` are among them only so that
/// `main` can say why `zeno test --build` refuses each.
const TEST_BUILD_ALONE: &[&str] = &[
    "--firmware", "--no-collector", "--llvm", "--release", "--memory", "--owned", "--collector", "--debug", "--fast", "--minimal",
    "--web",
];
const TEST_BUILD_VALUED: &[&str] = &["--board", "--pool", "--text-room", "--stack", "--target"];

/// The commands of the table, in the order `zeno --help` lists them.
const COMMANDS: &[(&str, Takes)] = &[
    ("run", Takes { alone: &["--strict", "--vm", "--owned", "--collector"], valued: &[], files: Files::One }),
    (
        "check",
        Takes { alone: &["--strict", "--firmware", "--no-collector", "--owned", "--collector"], valued: &["--board"], files: Files::One },
    ),
    ("tokens", Takes { alone: &[], valued: &[], files: Files::One }),
    ("parse", Takes { alone: &[], valued: &[], files: Files::One }),
    ("join", Takes { alone: &[], valued: &[], files: Files::One }),
    ("bytecode", Takes { alone: &[], valued: &[], files: Files::One }),
    (
        "build",
        Takes {
            // `--strict` does nothing here (a build is always strict),
            // but the help long said it may stand after any command.
            alone: &[
                "--strict", "--firmware", "--no-collector", "--owned", "--collector", "--release", "--fast", "--minimal", "--memory",
                "--debug", "--llvm", "--web",
            ],
            valued: &["--board", "--target", "--pool", "--text-room", "--stack", "-o"],
            files: Files::One,
        },
    ),
    ("test", Takes { alone: &["--strict", "--build", "--cover", "--time"], valued: &["--only"], files: Files::Many }),
    ("format", Takes { alone: &["--check"], valued: &[], files: Files::Many }),
    ("lsp", Takes { alone: &["--stdio"], valued: &[], files: Files::None }),
    ("playground", Takes { alone: &[], valued: &[], files: Files::None }),
    ("fetch", Takes { alone: &["--update"], valued: &[], files: Files::AtMostOne }),
];

/// Why this command line is refused, or `None` when every word of it is
/// one its command takes. `words` begins with the command; for `run`
/// they stop at the program's file, since what follows it is the
/// program's own. A value that is wrong (`--pool abc`, `--target nim`)
/// is left to the code that reads it, which says why.
pub fn refused(words: &[String]) -> Option<String> {
    let command = words.first()?.as_str();
    let (_, takes) = COMMANDS.iter().find(|(name, _)| *name == command)?;
    let building = command == "test" && words.iter().any(|word| word == "--build");
    let mut files = 0;
    let mut outputs = 0;
    let mut seen: Vec<&str> = Vec::new();
    let mut at = 1;
    while at < words.len() {
        let word = words[at].as_str();
        at += 1;
        if !word.starts_with('-') || word == "-" {
            files += 1;
            continue;
        }
        // `--target=js` is `--target js`.
        let (name, joined) = match word.split_once('=') {
            Some((name, _)) if name.starts_with("--") => (name, true),
            _ => (word, false),
        };
        let valued = takes.valued.contains(&name) || (building && TEST_BUILD_VALUED.contains(&name));
        if takes.alone.contains(&name) && !joined || building && TEST_BUILD_ALONE.contains(&name) && !joined {
            continue;
        }
        if valued {
            if name == "-o" {
                outputs += 1;
                if outputs > 1 {
                    return Some("zeno: `-o` names the one file a build writes, so it is given once".to_string());
                }
                match words.get(at) {
                    Some(given) if !given.starts_with('-') && !given.is_empty() => {}
                    _ => return Some("zeno: `-o` is followed by the name of the file to build, e.g. `zeno build -o build/blink blink.zeno`".to_string()),
                }
            }
            // A second `--target` or `--board` was dropped without a word
            // (audit TOOLS-20).
            if matches!(name, "--target" | "--board") {
                if seen.contains(&name) {
                    return Some(format!("zeno: `{name}` is given once: a build makes one program"));
                }
                seen.push(name);
            }
            if !joined && words.get(at).is_some_and(|value| !value.starts_with("--")) {
                at += 1;
            }
            continue;
        }
        return Some(not_taken(command, name, takes, building));
    }
    match takes.files {
        Files::None if files > 0 => Some(format!("zeno: `zeno {command}` takes no file")),
        Files::AtMostOne if files > 1 => Some(format!("zeno: `zeno {command}` takes one folder at most")),
        Files::One if files > 1 && command != "run" => {
            Some(format!("zeno: `zeno {command}` takes one file. A program of several files is named by the one that imports the others"))
        }
        _ => None,
    }
}

/// The words for an option that `command` does not take.
fn not_taken(command: &str, option: &str, takes: &Takes, building: bool) -> String {
    // A build option of `zeno test` without `--build`.
    if command == "test" && !building && (TEST_BUILD_ALONE.contains(&option) || TEST_BUILD_VALUED.contains(&option)) {
        return format!("zeno: `zeno test` takes `{option}` only with `--build`, which builds the tests as `zeno build` builds a program");
    }
    if command == "test" && option == "-o" {
        return "zeno: `-o` names what `zeno build` writes. `zeno test --build` builds each file it tests, and runs it where it is built".to_string();
    }
    // An option of other commands.
    let mut owners: Vec<String> = COMMANDS
        .iter()
        .filter(|(name, other)| *name != command && (other.alone.contains(&option) || other.valued.contains(&option)))
        .map(|(name, _)| format!("`zeno {name}`"))
        .collect();
    // What `zeno test --build` takes of a build, but for the four it
    // takes only to say why it refuses them.
    let refused_there = ["--fast", "--minimal", "--web", "--target"];
    if command != "test" && (TEST_BUILD_ALONE.contains(&option) || TEST_BUILD_VALUED.contains(&option)) && !refused_there.contains(&option) {
        owners.push("`zeno test --build`".to_string());
    }
    if !owners.is_empty() {
        return format!("zeno: `zeno {command}` has no option `{option}`: it is an option of {}", listed(&owners));
    }
    let own: Vec<&str> = takes.alone.iter().chain(takes.valued.iter()).copied().collect();
    if let Some(near) = own.iter().filter(|known| distance(option, known) <= 2).min_by_key(|known| distance(option, known)) {
        return format!("zeno: `zeno {command}` has no option `{option}`. Did you mean `{near}`?");
    }
    match own.len() {
        0 => format!("zeno: `zeno {command}` has no option `{option}`: it takes none"),
        _ => {
            let named: Vec<String> = own.iter().map(|known| format!("`{known}`")).collect();
            let (word, are) = if named.len() == 1 { ("option", "is") } else { ("options", "are") };
            format!("zeno: `zeno {command}` has no option `{option}`. Its {word} {are} {}", listed(&named))
        }
    }
}

/// `a`, `a and b`, `a, b and c`.
/// What `zeno` says of a command it does not have: one line, with the
/// nearest command when there is one, not the whole help, where the line
/// scrolled away above 170 others (audit docs-13).
pub fn unknown_command(word: &str) -> String {
    const ALL: [&str; 17] = [
        "build", "bytecode", "check", "convert", "fetch", "format", "join", "lsp", "new", "parse", "playground", "publish", "registry",
        "repl", "run", "search", "test",
    ];
    let near = ALL.iter().filter(|known| distance(word, known) <= 2).min_by_key(|known| distance(word, known));
    match near {
        Some(near) => format!("zeno: there is no command `{word}`. Did you mean `{near}`? `zeno --help` shows them all"),
        None => format!("zeno: there is no command `{word}`. `zeno --help` shows them all"),
    }
}

fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// How many letters must be put in, taken out or changed to make one
/// word the other.
pub(crate) fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let here = row[j + 1];
            row[j + 1] = (last + usize::from(x != *y)).min(row[j] + 1).min(here + 1);
            last = here;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(line: &str) -> Option<String> {
        refused(&line.split_whitespace().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn a_word_no_command_knows_is_refused_with_the_nearest() {
        assert_eq!(said("build x.zeno --no-colector").unwrap(), "zeno: `zeno build` has no option `--no-colector`. Did you mean `--no-collector`?");
        assert_eq!(said("build --minimla x.zeno").unwrap(), "zeno: `zeno build` has no option `--minimla`. Did you mean `--minimal`?");
        assert_eq!(said("check x.zeno --frobnicate").unwrap(), "zeno: `zeno check` has no option `--frobnicate`. Its options are `--strict`, `--firmware`, `--no-collector`, `--owned`, `--collector` and `--board`");
        assert_eq!(said("tokens x.zeno --frob").unwrap(), "zeno: `zeno tokens` has no option `--frob`: it takes none");
        assert_eq!(said("format --frob x.zeno").unwrap(), "zeno: `zeno format` has no option `--frob`. Its option is `--check`");
        assert_eq!(said("lsp --stdio"), None);
        assert_eq!(said("playground --frob").unwrap(), "zeno: `zeno playground` has no option `--frob`: it takes none");
    }

    #[test]
    fn an_option_of_another_command_names_it() {
        assert_eq!(said("run --firmware x.zeno").unwrap(), "zeno: `zeno run` has no option `--firmware`: it is an option of `zeno check`, `zeno build` and `zeno test --build`");
        assert_eq!(said("check --llvm x.zeno").unwrap(), "zeno: `zeno check` has no option `--llvm`: it is an option of `zeno build` and `zeno test --build`");
        assert_eq!(said("build --vm x.zeno").unwrap(), "zeno: `zeno build` has no option `--vm`: it is an option of `zeno run`");
        assert_eq!(said("run -o y x.zeno").unwrap(), "zeno: `zeno run` has no option `-o`: it is an option of `zeno build`");
        assert_eq!(said("test --release x.zeno").unwrap(), "zeno: `zeno test` takes `--release` only with `--build`, which builds the tests as `zeno build` builds a program");
        assert_eq!(said("test --build --release x.zeno"), None);
        assert!(said("test --build -o y x.zeno").unwrap().starts_with("zeno: `-o` names what `zeno build` writes"));
    }

    #[test]
    fn what_each_command_takes_still_passes() {
        for line in [
            "build x.zeno",
            "build --strict x.zeno",
            "build --target js x.zeno",
            "build --target=js x.zeno",
            "build --board boards/lm3s6965evb --minimal x.zeno",
            "build --no-collector --pool 4096 --text-room=512 x.zeno",
            "build x.zeno -o build/x",
            "build -o build/x x.zeno",
            "check --no-collector x.zeno",
            "check --firmware x.zeno",
            "run --strict --vm x.zeno",
            "test",
            "test --only empty a.zeno b.zeno",
            "test --build --firmware --no-collector --board boards/q x.zeno",
            "format --check a.zeno folder",
            "fetch",
            "fetch --update folder",
        ] {
            assert_eq!(said(line), None, "{line}");
        }
    }

    #[test]
    fn files_are_counted() {
        assert!(said("check a.zeno b.zeno").unwrap().starts_with("zeno: `zeno check` takes one file"));
        assert!(said("build a.zeno b.zeno").unwrap().starts_with("zeno: `zeno build` takes one file"));
        assert_eq!(said("lsp x").unwrap(), "zeno: `zeno lsp` takes no file");
        assert_eq!(said("fetch a b").unwrap(), "zeno: `zeno fetch` takes one folder at most");
    }

    #[test]
    fn o_is_given_once_and_with_a_name() {
        assert_eq!(said("build -o a -o b x.zeno").unwrap(), "zeno: `-o` names the one file a build writes, so it is given once");
        assert!(said("build x.zeno -o").unwrap().starts_with("zeno: `-o` is followed by the name"));
        assert!(said("build -o --llvm x.zeno").unwrap().starts_with("zeno: `-o` is followed by the name"));
    }

    #[test]
    fn the_distance_counts_letters() {
        assert_eq!(distance("--no-colector", "--no-collector"), 1);
        assert_eq!(distance("--minimla", "--minimal"), 2);
        assert_eq!(distance("abc", "abc"), 0);
    }
}

//! The part of Zeno's library that is written in Zeno.
//!
//! Most of what comes with Zeno is written twice or more: in Rust for
//! `zeno run`, in C for a compiled program, and again for every language
//! `zeno build --target` writes. A function in this part is written
//! once, in Zeno, in a file of the folder `library/`. Those files are
//! kept inside the `zeno` program itself, so nothing has to be installed
//! beside it.
//!
//! `modules.rs` treats such a file as one more file of the program: it
//! is read when a file of the program imports its module and names
//! something it declares, its names get the module's name in front
//! (`math.hypot`), and it is joined in ahead of the program's own files.
//! Of its functions, only the ones the program reaches are kept. So a
//! program that names nothing from this part is, to every stage after
//! `modules.rs`, the program it was before there was such a part.
//!
//! See docs/library-in-zeno.md, and chapter 33 of docs/decisions.md.

/// One module's part written in Zeno.
pub struct Part {
    /// The module: `math`.
    pub module: &'static str,
    /// What the file is called where a message names it.
    pub path: &'static str,
    /// The text of the file.
    pub source: &'static str,
    /// What the file declares for programs to use. A file of the
    /// program that spells none of these cannot be using the part, and
    /// the part is then not even read for it. A test holds this list to
    /// the file.
    pub names: &'static [&'static str],
    /// True if the module also has a part that is built in, as `math`
    /// has `math.sqrt`. A name the file does not declare is then left
    /// for the checker, which knows the built-in ones.
    pub built_in_too: bool,
}

/// Every part, in the order they are joined into a program.
pub const PARTS: &[Part] = &[
    Part {
        module: "math",
        path: "library/math.zeno",
        source: include_str!("../library/math.zeno"),
        names: &["hypot", "sinh", "cosh", "tanh", "gcd", "clamp"],
        built_in_too: true,
    },
    Part {
        module: "files",
        path: "library/files.zeno",
        source: include_str!("../library/files.zeno"),
        names: &["join", "Reader", "Writer", "read_from", "write_to", "append_to"],
        built_in_too: true,
    },
    Part {
        module: "random",
        path: "library/random.zeno",
        source: include_str!("../library/random.zeno"),
        names: &["seed", "number", "between", "pick"],
        built_in_too: false,
    },
    Part {
        module: "tasks",
        path: "library/tasks.zeno",
        source: include_str!("../library/tasks.zeno"),
        names: &["Queue", "Task", "every", "after", "queue", "when", "when_edge", "current", "stop", "run"],
        built_in_too: false,
    },
    Part {
        module: "bench",
        path: "library/bench.zeno",
        source: include_str!("../library/bench.zeno"),
        names: &["voltage", "high", "low", "is_high", "duty", "frequency", "advance", "watchdog_bites", "reset", "i2c_device", "i2c_function", "i2c_registers", "i2c_write", "i2c_read", "i2c_write_read", "i2c_answers", "i2c_reset", "spi_function", "spi_transfer", "spi_write", "spi_read", "spi_reset", "buses_reset", "serial_function", "serial_receive", "serial_write", "serial_write_bytes", "serial_read_byte", "serial_has_byte", "serial_ended", "serial_reset", "i2c_serial_reset", "spi_serial_reset", "buses_serial_reset"],
        built_in_too: false,
    },
    Part {
        module: "order",
        path: "library/order.zeno",
        source: include_str!("../library/order.zeno"),
        names: &["Heap", "heap", "place", "has"],
        built_in_too: false,
    },
    Part {
        module: "memory",
        path: "library/memory.zeno",
        source: include_str!("../library/memory.zeno"),
        names: &["pool_taken", "pool_size", "text_most", "text_size", "stack_most", "stack_size"],
        built_in_too: false,
    },
    Part {
        module: "hash",
        path: "library/hash.zeno",
        source: include_str!("../library/hash.zeno"),
        names: &["crc32", "Sha256", "sha256_begin", "sha256", "hex"],
        built_in_too: false,
    },
    Part {
        module: "date",
        path: "library/date.zeno",
        source: include_str!("../library/date.zeno"),
        names: &["leap", "days_in", "Stamp", "from_seconds", "read", "now"],
        built_in_too: false,
    },
    Part {
        module: "sets",
        path: "library/sets.zeno",
        source: include_str!("../library/sets.zeno"),
        names: &["Set", "empty", "of"],
        built_in_too: false,
    },
    Part {
        module: "keep",
        path: "library/keep.zeno",
        source: include_str!("../library/keep.zeno"),
        names: &["room", "turn", "load", "save"],
        built_in_too: false,
    },
    Part {
        module: "journal",
        path: "library/journal.zeno",
        source: include_str!("../library/journal.zeno"),
        names: &["room", "Journal", "open"],
        built_in_too: false,
    },
    Part {
        module: "blood",
        path: "library/blood.zeno",
        source: include_str!("../library/blood.zeno"),
        names: &["Reader", "count", "entries", "filled", "stopped", "same", "write_int", "write_u64", "write_float", "write_bool", "write_text", "write_bytes", "write_error", "read_int", "read_u64", "read_float", "read_bool", "read_bytes", "read_text"],
        built_in_too: false,
    },
];

/// The part of `module` that is written in Zeno, if it has one.
pub fn part(module: &str) -> Option<&'static Part> {
    PARTS.iter().find(|part| part.module == module)
}

/// The mistake of a program built as a page (`--web`, `--target html`)
/// that imports `tasks`: the loop of `tasks.run()` sleeps until the next
/// task is due, and a page that sleeps stands still. A page has a loop
/// of its own (decision 68.12).
pub fn refused_on_a_page(program: &crate::ast::Program) -> Option<crate::error::Error> {
    let tasks = program.modules.iter().find(|file| file.path == "library/tasks.zeno")?;
    Some(crate::error::Error::new(
        "a page cannot have `tasks`: its loop sleeps until the next task is due, and the page would stand still. \
         A page has a loop of its own: `web.every(10 ms, ...)` and `web.after(500 ms, ...)` call a function later",
        tasks.asked?,
    ))
}

/// The mistake of a build for a board (`--board`, a board header) whose
/// program imports `bench`: the bench is the outside of the simulated
/// board, and a real board has real pins and a real clock (decision
/// 78.5). Said at the `import` line.
pub fn refused_on_a_board(program: &crate::ast::Program) -> Option<crate::error::Error> {
    bench_refused(
        program,
        "a build for a board cannot have `bench`: the bench is the outside of the simulated board, for `zeno run` and \
         `zeno test`, and a real board has real pins and a real clock. Keep the bench in a test file of its own",
    )
}

/// What a build for a board whose `zeno.board` says it lacks something
/// the program asks for says when the board's build stops: one line for
/// each. A module (`lacks "files"`, decision 86.3) is asked for by its
/// import, and said at the program's first. A part of `board`
/// (`lacks "analog_pin"`, 89.2) is asked for when the built C has it
/// (`parts`, from `emit_c::board_parts_in_c`), and said where the
/// program imports it from `board`. `file` is the board's file as it is
/// shown.
pub fn lacked_on_a_board(
    program: &crate::ast::Program,
    lacks: &[(String, usize)],
    file: &str,
    parts: &[&str],
) -> Vec<crate::error::Error> {
    let mut errors = Vec::new();
    for (word, line) in lacks {
        let (what, at) = match word.as_str() {
            "analog_pin" => ("this board has no analog pin", parts.contains(&"ZENO_ANALOG_PINS").then(|| from_board(program, &["analog_pin"])).flatten()),
            "pwm_pin" => ("this board has no PWM pin", parts.contains(&"ZENO_PWM_PINS").then(|| from_board(program, &["pwm_pin"])).flatten()),
            "interrupt" => (
                "this board cannot count a pin's edges",
                parts.contains(&"ZENO_INTERRUPTS").then(|| from_board(program, &["rising", "falling", "either"])).flatten(),
            ),
            module => {
                let Some(at) = imported_at(program, module) else { continue };
                errors.push(crate::error::Error::new(
                    format!(
                        "this board has nothing under `{module}`, which is why the build stopped: line {line} of `{file}` \
                         says the board lacks it. Keep what calls `{module}` in a program for a computer"
                    ),
                    at,
                ));
                continue;
            }
        };
        let Some(at) = at else { continue };
        errors.push(crate::error::Error::new(
            format!("{what}, which is why the build stopped: line {line} of `{file}` says the board lacks `{word}`"),
            at,
        ));
    }
    errors
}

/// Where the program imports one of `names` from `board`, or else where
/// it first imports from `board` at all: a part of `board` is reached
/// through `board.` as well.
fn from_board(program: &crate::ast::Program, names: &[&str]) -> Option<crate::token::Span> {
    let imports: Vec<(&Vec<String>, crate::token::Span)> = program
        .statements
        .iter()
        .filter_map(|statement| match &statement.kind {
            crate::ast::StmtKind::Import { module, names, .. } if module.join(".") == "board" => Some((names, statement.span)),
            _ => None,
        })
        .collect();
    imports
        .iter()
        .find(|(imported, _)| imported.iter().any(|name| names.contains(&name.as_str())))
        .or(imports.first())
        .map(|(_, at)| *at)
        .or_else(|| program.statements.first().map(|statement| statement.span))
}

/// Where the program first imports `module`: the line a part of the
/// library keeps, or the program's own `import` line.
fn imported_at(program: &crate::ast::Program, module: &str) -> Option<crate::token::Span> {
    let part = part(module).map(|part| part.path);
    if let Some(at) = program.modules.iter().find(|file| Some(file.path.as_str()) == part).and_then(|file| file.asked) {
        return Some(at);
    }
    program
        .statements
        .iter()
        .filter_map(|statement| match &statement.kind {
            crate::ast::StmtKind::Import { module: named, .. } if named.join(".") == module => Some(statement.span),
            _ => None,
        })
        .min_by_key(|span| (span.file(), span.line, span.col))
}

/// The same for a build for another language (`--target`), which has
/// no simulated board: said at the program's own `import bench`, not at
/// the `import board` inside the part.
pub fn refused_for_a_target(program: &crate::ast::Program) -> Option<crate::error::Error> {
    bench_refused(
        program,
        "a program built for another language cannot use `bench`. The bench is the outside of the simulated board, \
         which `zeno run`, `zeno test` and `zeno build` have: build it without `--target`",
    )
}

fn bench_refused(program: &crate::ast::Program, message: &str) -> Option<crate::error::Error> {
    let bench = program.modules.iter().find(|file| file.path == "library/bench.zeno")?;
    Some(crate::error::Error::new(message, bench.asked?))
}

/// True for a module that is written in Zeno and nothing else, such as
/// `random`. No stage after `modules.rs` ever sees its `import` line.
pub fn all_in_zeno(module: &str) -> bool {
    part(module).is_some_and(|part| !part.built_in_too)
}

impl Part {
    /// True if `source`, the text of a file that imports the module,
    /// spells one of the names this part declares. Only then can the
    /// file be using it.
    pub fn spelt_in(&self, source: &str) -> bool {
        self.names.iter().any(|name| source.contains(name))
    }
}

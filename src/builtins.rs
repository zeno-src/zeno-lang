//! Everything a Zeno program can use without defining it: functions like
//! `print` and `len`, methods on strings and lists, the built-in error
//! types, the modules (`math`, `time`, `board`, `files`, `program`), and
//! f-string formatting.
//!
//! These are written in Rust because they cannot be written in Zeno yet.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::BinaryOp;
use crate::board;
use crate::checker::Pointee;
use crate::error::{counted, were};
use crate::interpreter::{Env, Scope};
use crate::ints::{self, Width};
use crate::layout;
use crate::ops;
use crate::token::Span;
use crate::value::*;

type Result<T = Value> = std::result::Result<T, Control>;

pub const ERROR_TYPES: &[&str] =
    &["Error", "ValueError", "IndexError", "KeyError", "ZeroDivisionError", "OverflowError", "FileError"];

/// The end of the message for an `import` of a module there is not.
pub const MODULES: &str = "So far Zeno has `math`, `time`, `board`, `files`, `program`, `json`, `web`, `python`, `node`, `java`, `random`, `ruby`, `php`, `lua`, `csharp`, `c`, `tasks`, `bench`, `order`, `memory`, `hash`, `date`, `sets`, `keep`, `journal` and `blood`";

/// True for the name of a module that comes with Zeno. Any other module
/// is a file of the program: see `modules.rs`.
pub fn comes_with_zeno(name: &str) -> bool {
    matches!(name, "math" | "time" | "board" | "files" | "program" | "json" | "web" | "python" | "node" | "java" | "random" | "ruby" | "php" | "lua" | "csharp" | "c" | "tasks" | "bench" | "order" | "memory" | "hash" | "date" | "sets" | "keep" | "journal" | "blood" | crate::blood::C)
}

/// True for a module that came with Zeno after programs could already
/// have a file or a package of that name. Such a file or package still
/// wins: `import tasks` reads the program's own `tasks.zeno` when there
/// is one, and a package may be called `tasks`, so that no program that
/// ran before means something else now (decision 68.8).
pub fn came_later(name: &str) -> bool {
    name == "tasks" || name == "order" || name == "memory" || name == "hash" || name == "date" || name == "sets" || name == "keep" || name == "journal" || name == "blood"
}

/// Every built-in name and what it stands for.
pub fn all() -> Vec<(&'static str, Value)> {
    let functions: &[Builtin] = &[
        Builtin { name: "print", call: print },
        Builtin { name: "len", call: len },
        Builtin { name: "range", call: range },
        Builtin { name: "int", call: int },
        Builtin { name: "float", call: float },
        Builtin { name: "f32", call: f32_of },
        Builtin { name: "u64", call: u64_of },
        Builtin { name: "u64..of", call: u64_bits },
        Builtin { name: "str..from_bytes", call: str_from_bytes },
        Builtin { name: "int..base", call: int_base },
        Builtin { name: "int..read", call: int_read },
        Builtin { name: "float..read", call: float_read },
        Builtin { name: "f32..bits", call: f32_bits },
        Builtin { name: "f32..from_bits", call: f32_from_bits },
        Builtin { name: "float..bits", call: float_bits },
        Builtin { name: "float..from_bits", call: float_from_bits },
        Builtin { name: "json..fit", call: json_fit },
        Builtin { name: "json..scan", call: json_scan },
        Builtin { name: "json..object", call: json_object },
        Builtin { name: "json..member", call: json_member },
        Builtin { name: "json..need", call: json_need },
        Builtin { name: "json..int", call: json_int },
        Builtin { name: "json..float", call: json_float },
        Builtin { name: "json..f32", call: json_f32 },
        Builtin { name: "json..bool", call: json_bool },
        Builtin { name: "json..str", call: json_str },
        Builtin { name: "json..list", call: json_list },
        Builtin { name: "json..first", call: json_first },
        Builtin { name: "json..next", call: json_next },
        Builtin { name: "json..value", call: json_value },
        Builtin { name: "json..null", call: json_null },
        Builtin { name: "u64..add", call: u64_wrapping::<0> },
        Builtin { name: "u64..sub", call: u64_wrapping::<1> },
        Builtin { name: "u64..mul", call: u64_wrapping::<2> },
        Builtin { name: "u64..shl", call: u64_wrapping::<3> },
        Builtin { name: "str", call: str },
        Builtin { name: "abs", call: abs },
        Builtin { name: "min", call: min },
        Builtin { name: "max", call: max },
        Builtin { name: "sum", call: sum },
        Builtin { name: "allocate", call: allocate },
        Builtin { name: "free", call: free },
        Builtin { name: "char", call: char_of },
        Builtin { name: "input", call: input },
    ];

    let mut all: Vec<(&'static str, Value)> =
        functions.iter().map(|builtin| (builtin.name, Value::Builtin(*builtin))).collect();
    // `u8(n)` and the other sized whole numbers.
    for (index, width) in ints::WIDTHS.iter().enumerate() {
        all.push((width.name, Value::Builtin(Builtin { name: width.name, call: FITS[index] })));
    }
    // `u3(n)`, `u12(n)`: every other size from 1 to 63 bits (72.2).
    for bits in 1..64 {
        if let Some(width) = ints::width(&format!("u{bits}")).filter(|width| !width.in_runtimes()) {
            all.push((width.name, Value::Builtin(Builtin { name: width.name, call: FIT_BITS[bits] })));
        }
    }
    all.extend(ERROR_TYPES.iter().map(|kind| (*kind, Value::ErrorType(Rc::from(*kind)))));
    all
}

/// The outermost scope of the interpreter, holding every built-in name.
pub fn globals() -> Env {
    let env = Scope::root();
    for (name, value) in all() {
        env.declare(name, value, false);
    }
    env
}

/// Check how many arguments a built-in was given.
fn arity(name: &str, args: &[Value], min: usize, max: usize, span: Span) -> Result<()> {
    if (min..=max).contains(&args.len()) {
        return Ok(());
    }
    let wanted = if min == max { counted(min, "argument") } else { format!("{min} to {max} arguments") };
    fatal(format!("`{name}` takes {wanted}, but {} given", were(args.len())), span)
}

fn wrong_type<T>(name: &str, wanted: &str, got: &Value, span: Span) -> Result<T> {
    fatal(format!("`{name}` needs {wanted}, but this is {}", got.type_name()), span)
}

// ------------------------------------------------------------------ Functions

fn print(machine: &mut dyn Machine, args: Vec<Value>, _: Span) -> Result {
    let words: Vec<String> = args.iter().map(Value::to_string).collect();
    machine.write_line(&words.join(" "));
    Ok(Value::None)
}

/// `input()`, `input("Name: ")`: one line from the keyboard, without
/// its line end. `none` when there are no more lines, which is how a
/// program that reads to the end knows it is there.
fn input(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("input", &args, 0, 1, span)?;
    // A page has no keyboard to read a line from. The browser asks the
    // person in a small window of its own, with the question in it.
    #[cfg(target_arch = "wasm32")]
    {
        let _ = machine;
        let question = match args.first() {
            Some(question) => text("input", question, span)?,
            None => "",
        };
        Ok(crate::web_host::input(question).map_or(Value::None, Value::str))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(question) = args.first() {
            machine.write(text("input", question, span)?);
        }
        let line = machine.outside().line();
        // A read that waits is looked at when it returns (88.2).
        watchdog_look(machine, 0, span)?;
        Ok(match line {
            Some(line) => Value::str(line),
            None => Value::None,
        })
    }
}

/// The simulated board looks at its watchdog when the program sleeps,
/// waits or feeds it (decision 88.2): if it bites within the next
/// `micros`, the board sleeps up to that moment and bites. It would start
/// again; it has one life, so it says so, and the program ends with 1.
fn watchdog_look(machine: &mut dyn Machine, micros: i64, span: Span) -> std::result::Result<(), crate::value::Control> {
    let Some(left) = board::watchdog_bites_within(micros) else {
        return Ok(());
    };
    #[cfg(not(target_arch = "wasm32"))]
    if left > 0 {
        std::thread::sleep(std::time::Duration::from_micros(left as u64));
    }
    // A web page cannot sleep: there the bite comes at once.
    #[cfg(target_arch = "wasm32")]
    let _ = left;
    let time = Value::Quantity(board::watchdog_time() as f64 / 1000.0, Rc::from("ms")).to_string();
    machine.write_line(&format!(
        "watchdog: not fed for {time}, so the board would start again. The simulated board has one life, so the program ends here"
    ));
    // In `zeno test` the next test goes on in the same program: its time
    // begins again, so one bite fails one test.
    board::watchdog_feed();
    Err(crate::value::bitten_at(&time, span))
}

/// `program.arguments()`: the words the program was started with, after
/// its own name. A new list at each call.
fn program_arguments(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("arguments", &args, 0, 0, span)?;
    Ok(Value::list(machine.outside().arguments.iter().map(Value::str).collect()))
}

/// `program.exit(code)`: end the program here, and give `code` to what
/// started it: 0 says that all went well, and 1 to 255 that something
/// did not. It is not an error, so no `try` stops it (decision 34.1).
fn program_exit(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("exit", &args, 1, 1, span)?;
    let code = whole("exit", &args[0], span)?;
    match u8::try_from(code) {
        Ok(status) => Err(crate::value::exit_with(status, span)),
        Err(_) => raise("ValueError", format!("a program ends with a number from 0 to 255, not {code}"), span),
    }
}

/// `program.environment(name)`: what the environment the program was
/// started in says `name` is (`HOME`, `PATH`), or `none` if it does not
/// say (decision 34.2).
fn program_environment(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("environment", &args, 1, 1, span)?;
    let name = text("environment", &args[0], span)?;
    Ok(machine.outside().variable(name).map_or(Value::None, Value::str))
}

/// `program.warn(text)`: the text and a line end on the error stream,
/// which the shell keeps apart from what `print` prints (decision 34.3).
/// A reading of library/memory.zeno: `program.pool_taken()` and the
/// rest. `zeno run` and the VM have no pool of a fixed size, no room
/// for text and no stack of a board to read, so each is none (decision
/// 99.2).
fn memory_reading(_machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("pool_taken", &args, 0, 0, span)?;
    Ok(Value::None)
}

fn program_warn(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("warn", &args, 1, 1, span)?;
    machine.warn(text("warn", &args[0], span)?);
    Ok(Value::None)
}

/// `program.run(name, words)`: start another program with these words,
/// wait until it ends, and give the number it ended with (0 says that
/// all went well, by custom).
///
/// The words go to the other program one by one, exactly as they are:
/// no shell reads them, so a blank or a quote inside a word is part of
/// that word and nothing else. The other program uses this program's
/// keyboard and screen while it runs.
fn program_run(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("run", &args, 2, 2, span)?;
    let name = text("run", &args[0], span)?;
    let Value::List(items) = &args[1] else {
        return wrong_type("run", "a list of str", &args[1], span);
    };
    let mut words = Vec::new();
    for item in items.borrow().iter() {
        words.push(text("run", item, span)?.to_string());
    }
    // A page is inside a browser, which starts no programs.
    #[cfg(target_arch = "wasm32")]
    {
        let _ = words;
        file_error(format!("cannot run `{name}`: a page cannot start a program"), span)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write;
        // What this program printed so far is on the screen before the
        // other one prints.
        let _ = std::io::stdout().flush();
        match std::process::Command::new(name).args(&words).status() {
            Ok(status) => Ok(Value::Int(ended_with(status))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                file_error(format!("there is no program `{name}` to run"), span)
            }
            Err(_) => file_error(format!("cannot run `{name}`"), span),
        }
    }
}

/// `python.module("yt_dlp")`: a module of Python, as `import yt_dlp`
/// gives it there. It stays in Python, which Zeno starts beside the
/// program the first time one is asked for (`bridge.rs`).
fn python_module(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("module", &args, 1, 1, span)?;
    crate::bridge::module(crate::bridge::Lang::Python, text("module", &args[0], span)?, span)
}

/// `python.copy(thing)`: a list, a tuple or a dict of Python as a list
/// or a dict of Zeno, with everything in it. A value that is one of
/// Zeno's already is given back as it is.
fn python_copy(_: &mut dyn Machine, mut args: Vec<Value>, span: Span) -> Result {
    arity("copy", &args, 1, 1, span)?;
    match args.remove(0) {
        Value::Foreign(foreign) => crate::bridge::copy(&foreign, span),
        other => Ok(other),
    }
}

/// `node.module("fs")`: a module of JavaScript, as `require("fs")`
/// gives it in Node. It stays in Node, which Zeno starts beside the
/// program the first time it is asked for (`bridge.rs`).
fn node_module(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("module", &args, 1, 1, span)?;
    crate::bridge::module(crate::bridge::Lang::Node, text("module", &args[0], span)?, span)
}

/// `node.global("JSON")`: what JavaScript has under that name with no
/// module asked for: `JSON`, `Math`, `Date`, `fetch`, `console`.
fn node_global(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("global", &args, 1, 1, span)?;
    crate::bridge::global(crate::bridge::Lang::Node, text("global", &args[0], span)?, span)
}

/// `node.new(Date, 2026, 10, 18)`: what `new Date(2026, 10, 18)` is in
/// JavaScript. The class comes first, then what it is made from.
fn node_new(_: &mut dyn Machine, mut args: Vec<Value>, span: Span) -> Result {
    if args.is_empty() {
        return fatal("`new` takes the class to make an object of, and then what it is made from, but nothing was given", span);
    }
    match args.remove(0) {
        Value::Foreign(class) if class.lang == crate::bridge::Lang::Node => crate::bridge::new(&class, &args, span),
        other => wrong_type("new", "a class of JavaScript", &other, span),
    }
}

/// `java.type("java.util.ArrayList")`: a class of Java, by its whole
/// name. Calling it makes an object, and a dot after it is something
/// `static`. It stays in Java, which Zeno starts beside the program the
/// first time it is asked for (`bridge.rs`).
fn java_type(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("type", &args, 1, 1, span)?;
    crate::bridge::module(crate::bridge::Lang::Java, text("type", &args[0], span)?, span)
}

/// `java.jar("lib/gson.jar")`: a jar where Java then finds classes, or
/// a folder, which is its classes and every jar in it.
fn java_jar(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("jar", &args, 1, 1, span)?;
    crate::bridge::jar(crate::bridge::Lang::Java, text("jar", &args[0], span)?, span)?;
    Ok(Value::None)
}

/// `ruby.require("date")`: a library of Ruby, or a gem, as `require`
/// loads it there. What it brings is then reached by `ruby.constant`.
/// Ruby is started beside the program the first time it is asked for
/// (`bridge.rs`).
fn ruby_require(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("require", &args, 1, 1, span)?;
    crate::bridge::module(crate::bridge::Lang::Ruby, text("require", &args[0], span)?, span)?;
    Ok(Value::None)
}

/// `ruby.constant("Date")`: a class, a module or another constant of
/// Ruby, by its name as Ruby writes it: `"Net::HTTP"`.
fn ruby_constant(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("constant", &args, 1, 1, span)?;
    crate::bridge::global(crate::bridge::Lang::Ruby, text("constant", &args[0], span)?, span)
}

/// `ruby.symbol("name")`: what `:name` is in Ruby.
fn ruby_symbol(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("symbol", &args, 1, 1, span)?;
    crate::bridge::symbol(crate::bridge::Lang::Ruby, text("symbol", &args[0], span)?, span)
}

/// `php.type("DateTime")`: a class of PHP, by its name with its
/// namespace. Calling it makes an object, and a dot after it is a
/// constant or something `static`. PHP is started beside the program
/// the first time it is asked for (`bridge.rs`).
fn php_type(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("type", &args, 1, 1, span)?;
    crate::bridge::module(crate::bridge::Lang::Php, text("type", &args[0], span)?, span)
}

/// `php.callable("strrev")`: a function of PHP, by its name.
fn php_callable(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("callable", &args, 1, 1, span)?;
    crate::bridge::named(crate::bridge::Lang::Php, "function", text("callable", &args[0], span)?, span)
}

/// `php.constant("PHP_VERSION")`: a constant of PHP, by its name.
fn php_constant(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("constant", &args, 1, 1, span)?;
    crate::bridge::named(crate::bridge::Lang::Php, "constant", text("constant", &args[0], span)?, span)
}

/// `php.require("helper.php")`: a file of PHP, read once, from the
/// folder of the program.
fn php_require(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("require", &args, 1, 1, span)?;
    crate::bridge::named(crate::bridge::Lang::Php, "require", text("require", &args[0], span)?, span)?;
    Ok(Value::None)
}

/// `php.variable(value)`: a variable of PHP that holds the value. A
/// function of PHP that changes what it is given changes this, and
/// `.value` reads it after.
fn php_variable(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("variable", &args, 0, 1, span)?;
    crate::bridge::variable(crate::bridge::Lang::Php, args.first().unwrap_or(&Value::None), span)
}

/// `lua.require("lpeg")`: a module of Lua, as `require` gives it
/// there. Lua is started beside the program the first time it is
/// asked for (`bridge.rs`).
fn lua_require(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("require", &args, 1, 1, span)?;
    crate::bridge::module(crate::bridge::Lang::Lua, text("require", &args[0], span)?, span)
}

/// `lua.global("string")`: what Lua has under that name with no
/// module asked for: `string`, `table`, `math`, `os`, `io`.
fn lua_global(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("global", &args, 1, 1, span)?;
    crate::bridge::global(crate::bridge::Lang::Lua, text("global", &args[0], span)?, span)
}

/// `csharp.type("System.Text.StringBuilder")`: a type of .NET, by its
/// name with its namespace. Calling it makes an object, and a dot after
/// it is something `static`. .NET is started beside the program the
/// first time it is asked for (`bridge.rs`).
fn csharp_type(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("type", &args, 1, 1, span)?;
    crate::bridge::module(crate::bridge::Lang::CSharp, text("type", &args[0], span)?, span)
}

/// `csharp.assembly("lib/Humanizer.dll")`: a .dll, or a folder of them,
/// where .NET then finds types.
fn csharp_assembly(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("assembly", &args, 1, 1, span)?;
    crate::bridge::jar(crate::bridge::Lang::CSharp, text("assembly", &args[0], span)?, span)?;
    Ok(Value::None)
}

/// What an `inline` block is to the VM: a function called with the
/// block's language and its text, where the block is written (decision
/// 61). No program can name it.
pub fn inline_block() -> Value {
    fn start(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
        match (&args[0], &args[1]) {
            (Value::Str(language), Value::Str(text)) => crate::inline::run(language, text, span),
            _ => fatal("an `inline` block is a language and its text", span),
        }
    }
    Value::Builtin(Builtin { name: "inline", call: start })
}

/// `c.library(library, declarations)`: a library of C, and the
/// functions of it that the declarations name (decision 44).
fn c_library(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("library", &args, 2, 2, span)?;
    crate::bridge_c::library(&args[0], &args[1], span)
}

/// The number a program ended with. One that was stopped from outside
/// (Ctrl-C, `kill`) has no number of its own: it gets 128 plus the
/// number of the signal that stopped it, which is what a shell says.
#[cfg(not(target_arch = "wasm32"))]
fn ended_with(status: std::process::ExitStatus) -> i64 {
    if let Some(code) = status.code() {
        return code as i64;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal as i64;
        }
    }
    1
}

fn len(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("len", &args, 1, 1, span)?;
    match &args[0] {
        Value::Str(text) => Ok(Value::Int(text.chars().count() as i64)),
        Value::List(items) => Ok(Value::Int(items.borrow().len() as i64)),
        Value::Dict(dict) => Ok(Value::Int(dict.borrow().len() as i64)),
        Value::Foreign(foreign) => crate::bridge::len(foreign, span),
        other => wrong_type("len", "a str, a list or a dict", other, span),
    }
}

/// `range(stop)`, `range(start, stop)`, `range(start, stop, step)`
fn range(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("range", &args, 1, 3, span)?;
    let mut ints = Vec::new();
    for arg in &args {
        match arg {
            Value::Int(n) => ints.push(*n),
            other => return wrong_type("range", "ints", other, span),
        }
    }
    let (start, stop, step) = match ints[..] {
        [stop] => (0, stop, 1),
        [start, stop] => (start, stop, 1),
        [start, stop, step] => (start, stop, step),
        _ => unreachable!(),
    };
    if step == 0 {
        return raise("ValueError", "the step of a range cannot be 0", span);
    }

    let mut items = Vec::new();
    let mut i = start;
    while (step > 0 && i < stop) || (step < 0 && i > stop) {
        items.push(Value::Int(i));
        // A step past the last int there is ends the range.
        match i.checked_add(step) {
            Some(next) => i = next,
            None => break,
        }
    }
    Ok(Value::list(items))
}

fn int(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("int", &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(n) => Ok(Value::Int(*n)),
        Value::Float(x) if x.is_finite() => Ok(Value::Int(x.trunc() as i64)),
        Value::Float(x) => raise("ValueError", format!("cannot turn {x} into an int"), span),
        Value::F32(x) if x.is_finite() => Ok(Value::Int(x.trunc() as i64)),
        Value::F32(x) => raise("ValueError", format!("cannot turn {x} into an int"), span),
        Value::U64(n) => match i64::try_from(*n) {
            Ok(n) => Ok(Value::Int(n)),
            Err(_) => raise("OverflowError", format!("{n} does not fit in an int ({} to {})", i64::MIN, i64::MAX), span),
        },
        Value::Str(text) => match strip(text).replace('_', "").parse() {
            Ok(n) => Ok(Value::Int(n)),
            Err(_) => raise("ValueError", format!("cannot turn {} into an int", crate::value::quoted(text)), span),
        },
        other => wrong_type("int", "a number or a str", other, span),
    }
}

/// `int(text, base = 16)`, which the checker names `int..base` (decision
/// 92.6): the text `int(text)` takes, in base 2, 10 or 16. In base 10 it
/// is `int(text)`.
fn int_base(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("int", &args, 2, 2, span)?;
    let base = match &args[1] {
        Value::Int(base @ (2 | 10 | 16)) => *base as u32,
        Value::Int(base) => return raise("ValueError", format!("the base of `int` is 2, 10 or 16, not {base}"), span),
        other => return wrong_type("int", "a base that is an int", other, span),
    };
    if base == 10 {
        return int(machine, vec![args[0].clone()], span);
    }
    let Value::Str(text) = &args[0] else { return wrong_type("int", "a str", &args[0], span) };
    match read_int_base(text, base) {
        Some(n) => Ok(Value::Int(n)),
        None => raise("ValueError", format!("cannot turn {} into an int in base {base}", crate::value::quoted(text)), span),
    }
}

/// `int.read(text)` and `int.read(text, base = 16)`, which the checker
/// names `int..read` (113): the int `int(text)` or `int(text, base = 16)`
/// gives, or `none` where that raises a ValueError. A base worked out as
/// the program runs that is not 2, 10 or 16 reads nothing: `none`.
fn int_read(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("int.read", &args, 1, 2, span)?;
    let base = match args.get(1) {
        None | Some(Value::Int(10)) => 10,
        Some(Value::Int(base @ (2 | 16))) => *base as u32,
        Some(Value::Int(_)) => return Ok(Value::None),
        Some(other) => return wrong_type("int.read", "a base that is an int", other, span),
    };
    let Value::Str(text) = &args[0] else { return wrong_type("int.read", "a str", &args[0], span) };
    let read = match base {
        10 => strip(text).replace('_', "").parse().ok(),
        base => read_int_base(text, base),
    };
    Ok(read.map_or(Value::None, Value::Int))
}

/// `float.read(text)`, which the checker names `float..read` (113): the
/// float `float(text)` gives, or `none` where that raises a ValueError.
fn float_read(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("float.read", &args, 1, 1, span)?;
    let Value::Str(text) = &args[0] else { return wrong_type("float.read", "a str", &args[0], span) };
    Ok(strip(text).parse().map_or(Value::None, Value::Float))
}

/// A whole number in base 2 or 16, as `int(text)` reads one in base 10:
/// blanks round it, every `_` taken out, a sign, and then `0x` (16) or
/// `0b` (2) if it is there, in either case, as the lexer takes them.
pub fn read_int_base(text: &str, base: u32) -> Option<i64> {
    let digits = strip(text).replace('_', "");
    let (negative, rest) = match digits.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, digits.strip_prefix('+').unwrap_or(&digits)),
    };
    let prefix = if base == 16 { ["0x", "0X"] } else { ["0b", "0B"] };
    let rest = prefix.iter().find_map(|prefix| rest.strip_prefix(prefix)).unwrap_or(rest);
    if rest.is_empty() || !rest.chars().all(|c| c.is_digit(base)) {
        return None;
    }
    let n = u64::from_str_radix(rest, base).ok()?;
    match negative {
        false => i64::try_from(n).ok(),
        true if n <= 1 << 63 => Some((n as i64).wrapping_neg()),
        true => None,
    }
}

fn float(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("float", &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(n) => Ok(Value::Float(*n as f64)),
        Value::Float(x) => Ok(Value::Float(*x)),
        Value::F32(x) => Ok(Value::Float(*x as f64)),
        Value::U64(n) => Ok(Value::Float(*n as f64)),
        Value::Str(text) => match strip(text).parse() {
            Ok(x) => Ok(Value::Float(x)),
            Err(_) => raise("ValueError", format!("cannot turn {} into a float", crate::value::quoted(text)), span),
        },
        other => wrong_type("float", "a number or a str", other, span),
    }
}

/// `f32(x)`: the nearest f32 to a number (decision 41.5). A float too
/// big for 32 bits is an OverflowError, as 300 is for `u8( )`.
fn f32_of(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("f32", &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(n) => Ok(Value::F32(*n as f64 as f32)),
        Value::F32(x) => Ok(Value::F32(*x)),
        Value::Float(x) => match crate::value::to_f32(*x) {
            Some(near) => Ok(Value::F32(near)),
            None => raise("OverflowError", crate::value::too_big_for_f32(*x), span),
        },
        other => wrong_type("f32", "a number", other, span),
    }
}

/// `f32.bits(x)`, which the checker names `f32..bits` (120): the 32 bits
/// IEEE 754 keeps an f32 in, as a u32. Every NaN gives the one quiet NaN,
/// so that every engine gives the same (120.3).
fn f32_bits(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("f32.bits", &args, 1, 1, span)?;
    match &args[0] {
        Value::F32(x) => Ok(Value::Int(i64::from(crate::value::f32_bits(*x)))),
        other => wrong_type("f32.bits", "an f32", other, span),
    }
}

/// `f32.from_bits(n)`: the f32 those 32 bits are (120).
fn f32_from_bits(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("f32.from_bits", &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(n) if (0..=i64::from(u32::MAX)).contains(n) => Ok(Value::F32(f32::from_bits(*n as u32))),
        other => wrong_type("f32.from_bits", "a u32", other, span),
    }
}

/// `float.bits(x)`: the 64 bits of a float, as a u64 (120).
fn float_bits(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("float.bits", &args, 1, 1, span)?;
    match &args[0] {
        Value::Float(x) => Ok(Value::U64(crate::value::float_bits(*x))),
        other => wrong_type("float.bits", "a float", other, span),
    }
}

/// `float.from_bits(n)`: the float those 64 bits are (120). A u64 written
/// out below the largest int comes as an int.
fn float_from_bits(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("float.from_bits", &args, 1, 1, span)?;
    match &args[0] {
        Value::U64(n) => Ok(Value::Float(f64::from_bits(*n))),
        Value::Int(n) if *n >= 0 => Ok(Value::Float(f64::from_bits(*n as u64))),
        other => wrong_type("float.from_bits", "a u64", other, span),
    }
}

/// `u64(n)`: `n` itself if it is not below 0 (decision 42.4).
fn u64_of(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("u64", &args, 1, 1, span)?;
    match &args[0] {
        Value::U64(n) => Ok(Value::U64(*n)),
        Value::Int(n) => match u64::try_from(*n) {
            Ok(n) => Ok(Value::U64(n)),
            Err(_) => raise("OverflowError", format!("{n} does not fit in a u64 (0 to {})", u64::MAX), span),
        },
        other => wrong_type("u64", "a whole number", other, span),
    }
}

/// `u64.wrap(n)`, which the checker names `u64..of`: the 64 bits of an
/// int read as a u64, so -1 is the largest (decision 42.6). A u64 written
/// out past the largest int comes here as the int with its bits.
/// `str.from_bytes(bytes)`, which the checker names `str..from_bytes`:
/// the text those bytes are in UTF-8, or `none` where `files.read` would
/// say a file of them does not hold text (decision 84.3).
fn str_from_bytes(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("str.from_bytes", &args, 1, 1, span)?;
    let bytes = byte_list("str.from_bytes", &args[0], span)?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Value::str(text),
        _ => Value::None,
    })
}

fn u64_bits(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("u64.wrap", &args, 1, 1, span)?;
    match &args[0] {
        Value::U64(n) => Ok(Value::U64(*n)),
        Value::Int(n) => Ok(Value::U64(*n as u64)),
        other => wrong_type("u64.wrap", "a whole number", other, span),
    }
}

/// `+`, `-`, `*` and `<<` of u64s written straight inside `u64.wrap( )`:
/// the answer cut to 64 bits, where it would have failed (42.6).
fn u64_wrapping<const N: usize>(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let name = ["u64.wrap", "u64.wrap", "u64.wrap", "u64.wrap"][N];
    arity(name, &args, 2, 2, span)?;
    // A shift is by a count, an int or a u64, as `<<` takes (42.6).
    if let (3, Some(a), Value::Int(_) | Value::U64(_)) = (N, args[0].unsigned(), &args[1]) {
        let count = match &args[1] {
            Value::Int(n) => *n as i128,
            Value::U64(n) => *n as i128,
            _ => 0,
        };
        if !(0..64).contains(&count) {
            return raise("ValueError", format!("cannot shift by {count}. A u64 has 64 bits, so a shift is 0 to 63"), span);
        }
        return Ok(Value::U64(a << count));
    }
    let (Some(a), Some(b)) = (args[0].unsigned(), args[1].unsigned()) else {
        return wrong_type(name, "u64s", if args[0].unsigned().is_none() { &args[0] } else { &args[1] }, span);
    };
    Ok(Value::U64(match N {
        0 => a.wrapping_add(b),
        1 => a.wrapping_sub(b),
        2 => a.wrapping_mul(b),
        _ => a << b.min(63),
    }))
}

fn str(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("str", &args, 1, 1, span)?;
    Ok(Value::str(args[0].to_string()))
}

fn abs(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("abs", &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(n) => match n.checked_abs() {
            Some(n) => Ok(Value::Int(n)),
            None => raise("OverflowError", "the result is too big for an int", span),
        },
        Value::Float(x) => Ok(Value::Float(x.abs())),
        Value::F32(x) => Ok(Value::F32(x.abs())),
        Value::U64(n) => Ok(Value::U64(*n)),
        Value::Quantity(x, unit) => Ok(Value::Quantity(x.abs(), unit.clone())),
        other => wrong_type("abs", "a number", other, span),
    }
}

/// What `sum` says to quantities, here and in the checker.
pub const SUM_OF_QUANTITIES: &str = "`sum` works on plain numbers, and these have a unit. Add quantities with `+`, \
                                     which keeps the unit: start from `var total = 0 V` and add each in a loop";

/// How much a number or a quantity is, without its unit.
fn amount(value: &Value) -> Option<f64> {
    match value {
        Value::Quantity(x, _) => Some(*x),
        other => other.number(),
    }
}

/// The numbers `min`, `max` and `sum` work on: one list, or several
/// arguments. They are all plain numbers, or all quantities in one
/// unit, and the unit is given back with them.
fn numbers(name: &str, args: Vec<Value>, span: Span) -> Result<(Vec<Value>, Option<Rc<str>>)> {
    let items = match args.as_slice() {
        [Value::List(items)] => items.borrow().clone(),
        _ => args,
    };
    let mut unit: Option<Rc<str>> = None;
    for (place, item) in items.iter().enumerate() {
        match item {
            Value::Quantity(_, its) => match &unit {
                Some(first) if first != its => {
                    return fatal(
                        format!(
                            "`{name}` needs quantities in one unit, but these are in {first} and in {its}. \
                             Turn one into the other first, as in `x.{first}`"
                        ),
                        span,
                    )
                }
                None if place > 0 => {
                    return fatal(format!("`{name}` needs all plain numbers or all quantities, but these are both"), span)
                }
                _ => unit = Some(its.clone()),
            },
            _ if item.number().is_none() => return wrong_type(name, "numbers", item, span),
            _ if unit.is_some() => {
                return fatal(format!("`{name}` needs all plain numbers or all quantities, but these are both"), span)
            }
            _ => {}
        }
    }
    Ok((items, unit))
}

/// Shared by `min` and `max`: keep the item that `better` prefers.
fn pick(name: &str, args: Vec<Value>, span: Span, better: fn(f64, f64) -> bool) -> Result {
    let items = numbers(name, args, span)?.0;
    // f32s with ints: the answer is an f32, whichever it is (41.2).
    let singles = items.iter().any(|item| matches!(item, Value::F32(_)))
        && items.iter().all(|item| matches!(item, Value::F32(_) | Value::Int(_)));
    let mut items = items.into_iter().map(|item| match (singles, item) {
        (true, Value::Int(n)) => Value::F32(n as f64 as f32),
        (_, item) => item,
    });
    let Some(mut best) = items.next() else {
        return raise("ValueError", format!("`{name}` of nothing"), span);
    };
    for item in items {
        // Two u64s are compared as they are: as floats, the large ones
        // would be rounded and could look equal (42.2).
        let wins = match (&item, &best) {
            (Value::U64(a), Value::U64(b)) if name == "min" => a < b,
            (Value::U64(a), Value::U64(b)) => a > b,
            // So are two ints: above 2^53 a float cannot tell them apart
            // (156.8).
            (Value::Int(a), Value::Int(b)) if name == "min" => a < b,
            (Value::Int(a), Value::Int(b)) => a > b,
            _ => better(amount(&item).unwrap(), amount(&best).unwrap()),
        };
        if wins {
            best = item;
        }
    }
    Ok(best)
}

fn min(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    pick("min", args, span, |a, b| a < b)
}

fn max(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    pick("max", args, span, |a, b| a > b)
}

fn sum(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let (items, unit) = numbers("sum", args, span)?;
    // Not quantities: the sum of an empty list would have no unit to
    // be in (decision 17.3).
    if unit.is_some() {
        return fatal(SUM_OF_QUANTITIES, span);
    }
    // f32s, perhaps with ints, are added in 32 bits, one at a time.
    if items.iter().any(|item| matches!(item, Value::F32(_))) && items.iter().all(|item| matches!(item, Value::F32(_) | Value::Int(_))) {
        let mut total = 0.0f32;
        for item in &items {
            total += match item {
                Value::F32(x) => *x,
                Value::Int(n) => *n as f64 as f32,
                _ => 0.0,
            };
        }
        return Ok(Value::F32(total));
    }
    // u64s are added as u64s, and must fit (42.2).
    if items.iter().any(|item| matches!(item, Value::U64(_))) {
        let mut total = 0u64;
        for item in &items {
            let n = item.unsigned().unwrap_or(0);
            total = match total.checked_add(n) {
                Some(total) => total,
                None => return raise("OverflowError", crate::ops::TOO_BIG_FOR_U64, span),
            };
        }
        return Ok(Value::U64(total));
    }
    // Stay an int while every item is an int.
    let mut int_total: Option<i64> = Some(0);
    let mut float_total = 0.0;
    for item in &items {
        float_total += item.number().unwrap();
        int_total = match (int_total, item) {
            (Some(total), Value::Int(n)) => match total.checked_add(*n) {
                Some(total) => Some(total),
                None => return raise("OverflowError", "the result is too big for an int", span),
            },
            _ => None,
        };
    }
    Ok(int_total.map_or(Value::Float(float_total), Value::Int))
}

// ----------------------------------------------------------------- Sized ints

// ------------------------------------------------------------ Manual memory
//
// `allocate` and `free`, for the lines inside `unsafe { }`. See
// docs/unsafe.md. A compiled program gets real memory. Here a block is a
// list of values with a note of whether it has been freed, so that a
// mistake stops the program with its reason instead of damaging something.

/// The most items one block may have here. A compiled program has no
/// such limit. This one keeps a slip such as `allocate(u8, 1 << 40)`
/// from taking the whole computer along.
const MOST_ITEMS: i64 = 1 << 24;

/// The type a built-in such as `u8` or `float` names, where one is
/// written as the first argument of `allocate` or `register`.
fn named_type(name: &str, value: &Value, span: Span) -> Result<Pointee> {
    match value {
        Value::Builtin(builtin) if Pointee::named(builtin.name).is_some() => {
            Ok(Pointee::named(builtin.name).unwrap_or(Pointee::Int))
        }
        other => wrong_type(name, "a type first, such as u8", other, span),
    }
}

/// `allocate(u8, 16)`: a block of sixteen bytes, all zero.
fn allocate(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("allocate", &args, 2, 2, span)?;
    let pointee = named_type("allocate", &args[0], span)?;
    let count = match &args[1] {
        Value::Int(count) if (1..=MOST_ITEMS).contains(count) => *count as usize,
        Value::Int(count) if *count < 1 => {
            return fatal(format!("`allocate` needs at least one item, and this asks for {count}"), span)
        }
        Value::Int(count) => {
            return fatal(format!("`zeno run` allocates at most {MOST_ITEMS} items at once, and this asks for {count}"), span)
        }
        other => return wrong_type("allocate", "how many items, as an int", other, span),
    };
    let zero = if pointee == Pointee::Float { Value::Float(0.0) } else { Value::Int(0) };
    let memory = Memory { pointee, items: RefCell::new(vec![zero; count]), freed: std::cell::Cell::new(false) };
    Ok(Value::Pointer(Rc::new(memory), 0))
}

/// `free(p)`: give the block back. Every pointer into it is dead from
/// here on, and `zeno run` remembers that.
fn free(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("free", &args, 1, 1, span)?;
    match &args[0] {
        Value::Pointer(memory, _) if memory.freed.get() => fatal(
            "this memory was freed already. `zeno run` checks every `free`. \
             A compiled program does not: freeing twice damages the memory it hands out next",
            span,
        ),
        Value::Pointer(_, at) if *at != 0 => fatal(
            format!(
                "`free` needs the pointer that `allocate` gave, and this one points {} further on. \
                 `zeno run` checks every `free`. A compiled program does not",
                counted(*at as usize, "item")
            ),
            span,
        ),
        Value::Pointer(memory, _) => {
            memory.freed.set(true);
            memory.items.borrow_mut().clear();
            Ok(Value::None)
        }
        other => wrong_type("free", "a pointer that `allocate` gave", other, span),
    }
}

/// `register(u32, 0x4002_0014)`: the register of the board at that address.
fn register(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("register", &args, 2, 2, span)?;
    let width = match named_type("register", &args[0], span)? {
        Pointee::Sized(width) if !width.signed => width,
        _ => return fatal("a register is a u8, a u16 or a u32", span),
    };
    match &args[1] {
        Value::Int(address) => Ok(Value::Register(*address, width)),
        other => wrong_type("register", "an address, as an int", other, span),
    }
}

// A sized whole number is an ordinary `Value::Int` that is known to be in
// range: nothing about it is different once it exists. So all the work is
// in the two ways of making one.

/// `u8(n)`: `n` itself if a u8 can hold it, and an OverflowError if not.
fn fit_in(width: Width, args: Vec<Value>, span: Span) -> Result {
    arity(width.name, &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(n) if width.holds(*n) => Ok(Value::Int(*n)),
        Value::Int(n) => raise("OverflowError", width.does_not_fit(n), span),
        other => wrong_type(width.name, "a whole number", other, span),
    }
}

/// `u8.wrap(n)`: the low eight bits of `n`. Never an error.
fn wrap_to(width: Width, args: Vec<Value>, span: Span) -> Result {
    arity(width.wrap, &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(n) => Ok(Value::Int(width.wrap(*n))),
        other => wrong_type(width.wrap, "a whole number", other, span),
    }
}

// A built-in is a plain function pointer, which cannot remember which size
// it is for. So there is one function for each size, stamped out from
// these two by the number in `::<N>`: `fit::<0>` is `u8( )`, because `u8`
// is first in `ints::WIDTHS`.

fn fit<const N: usize>(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    fit_in(ints::WIDTHS[N], args, span)
}

fn wrap<const N: usize>(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    wrap_to(ints::WIDTHS[N], args, span)
}

type Call = fn(&mut dyn Machine, Vec<Value>, Span) -> Result;
const FITS: [Call; 6] = [fit::<0>, fit::<1>, fit::<2>, fit::<3>, fit::<4>, fit::<5>];
const WRAPS: [Call; 6] = [wrap::<0>, wrap::<1>, wrap::<2>, wrap::<3>, wrap::<4>, wrap::<5>];

// The other sizes, stamped out the same way by their number of bits:
// `fit_bits::<3>` is `u3( )` (decision 72.2). The one at 0 is never used.

fn fit_bits<const BITS: usize>(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    fit_in(bits_wide(BITS), args, span)
}

fn wrap_bits<const BITS: usize>(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    wrap_to(bits_wide(BITS), args, span)
}

fn bits_wide(bits: usize) -> Width {
    ints::width(&format!("u{bits}")).expect("a size from 1 to 63 bits")
}

macro_rules! stamped {
    ($function:ident: $($bits:literal)*) => { [$($function::<$bits> as Call),*] };
}
const FIT_BITS: [Call; 64] = stamped!(fit_bits: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28
    29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63);
const WRAP_BITS: [Call; 64] = stamped!(wrap_bits: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28
    29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63);

/// `u8.wrap`, given the built-in `u8`. `None` for any other built-in.
pub fn wrapping(sized: &Builtin) -> Option<Value> {
    // `u8` could also be a function of the program's own. Only the real
    // one has a `.wrap`.
    if let Some(index) = ints::WIDTHS.iter().position(|width| width.name == sized.name) {
        return (sized.call as usize == FITS[index] as usize)
            .then(|| Value::Builtin(Builtin { name: ints::WIDTHS[index].wrap, call: WRAPS[index] }));
    }
    let width = ints::width(sized.name)?;
    let bits = width.bits as usize;
    (sized.call as usize == FIT_BITS[bits] as usize).then(|| Value::Builtin(Builtin { name: width.wrap, call: WRAP_BITS[bits] }))
}

// -------------------------------------------------------------------- Methods

/// The blank characters that `strip`, `split`, `int` and `float` skip:
/// space, tab, the two line endings and the form feed. Only these, so that
/// the compiled program needs no table of the world's other blanks.
fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C')
}

/// The lines of a text. A line ends at "\n", and a "\r" just before
/// that "\n" goes with it. A "\r" anywhere else stays in its line. The
/// last line need not end, and an end at the very end starts no line.
fn lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find('\n') {
            Some(at) => {
                let line = &rest[..at];
                out.push(line.strip_suffix('\r').unwrap_or(line));
                rest = &rest[at + 1..];
            }
            None => {
                out.push(rest);
                rest = "";
            }
        }
    }
    out
}

/// `text` without the blanks at either end.
fn strip(text: &str) -> &str {
    text.trim_matches(is_blank)
}

const STR_METHODS: &[&str] =
    &["upper", "lower", "strip", "split", "lines", "replace", "starts_with", "ends_with", "find", "slice", "code", "bytes"];
const LIST_METHODS: &[&str] = &[
    "append", "pop", "map", "filter", "reduce", "insert", "reverse", "swap", "sort", "clear", "find", "slice", "join", "put", "cut",
];
const DICT_METHODS: &[&str] = &["get", "pop", "keys", "values", "clear"];
const PIN_METHODS: &[&str] = &["on", "off", "toggle", "is_on"];
const REGISTER_METHODS: &[&str] = &["read", "write"];
pub const ELEMENT_METHODS: &[&str] = &[
    "on", "fire", "append", "remove", "clear", "get", "set", "add_class", "remove_class", "has_class", "show", "hide",
    "get_style", "set_style", "draw_rect", "draw_circle", "draw_line", "draw_text", "erase",
];
/// What an element has that is read and given a new value like a field
/// of an object: `title.text = "Hello"`.
pub const ELEMENT_FIELDS: &[&str] = &["text", "value"];

pub fn has_method(receiver: &Value, name: &str) -> bool {
    match receiver {
        Value::Str(_) => STR_METHODS.contains(&name),
        Value::List(_) => LIST_METHODS.contains(&name),
        Value::Dict(_) => DICT_METHODS.contains(&name),
        Value::Pin(_) => PIN_METHODS.contains(&name),
        Value::InputPin(_) => matches!(name, "is_high" | "is_low" | "interrupt"),
        Value::Interrupt(_) => name == "wait" || name == "edges",
        Value::Serial(_) => matches!(name, "write" | "write_bytes" | "read_byte" | "has_byte" | "ended"),
        Value::I2C(_) => matches!(name, "write" | "read" | "write_read" | "answers"),
        Value::SPI(_) => matches!(name, "transfer" | "write" | "read"),
        Value::Storage(_) => matches!(name, "read" | "write" | "erase"),
        Value::Watchdog => name == "feed",
        Value::Encoder(..) => name == "steps",
        Value::AnalogPin(_) => name == "voltage" || name == "count",
        Value::PwmPin(_) => name == "duty" || name == "pulse",
        Value::Ticker(..) => matches!(name, "wait" | "ticks" | "restart"),
        Value::Register(..) => REGISTER_METHODS.contains(&name),
        Value::Element(..) => ELEMENT_METHODS.contains(&name),
        Value::Timer(_) => name == "stop",
        _ => false,
    }
}

/// The text inside a str argument of a string method.
fn text<'a>(method: &str, arg: &'a Value, span: Span) -> Result<&'a str> {
    match arg {
        Value::Str(text) => Ok(text),
        other => wrong_type(method, "a str", other, span),
    }
}

/// A whole number given to a method.
fn whole(method: &str, arg: &Value, span: Span) -> Result<i64> {
    match arg {
        Value::Int(n) => Ok(*n),
        other => wrong_type(method, "a whole number", other, span),
    }
}

/// Where `slice(from)` or `slice(from, to)` begins and ends, in something
/// `length` long. The end is not part of the slice, as in `range`.
fn ends(args: &[Value], length: usize, what: &str, span: Span) -> Result<(usize, usize)> {
    ends_of("slice", args, length, what, span)
}

/// The same for `cut` (93.2), whose numbers are `slice`'s: its message
/// names `cut`.
fn ends_of(method: &str, args: &[Value], length: usize, what: &str, span: Span) -> Result<(usize, usize)> {
    let from = whole(method, &args[0], span)?;
    let to = match args.get(1) {
        Some(to) => whole(method, to, span)?,
        None => length as i64,
    };
    if from < 0 || to < from || to > length as i64 {
        return raise(
            "IndexError",
            format!("{method} {from} to {to} is out of range for a {what} of length {length}"),
            span,
        );
    }
    Ok((from as usize, to as usize))
}

/// Put `items` in order, smallest first, with `<`.
///
/// This is heapsort, and it is the same heapsort as `zeno_list_sort` in
/// runtime.c, step for step. Any way of sorting gives the same answer
/// for numbers that can all be told apart. Writing the same steps twice
/// means the two also agree on the ones that cannot (`0.0` and `-0.0`),
/// so a compiled program prints what `zeno run` prints.
///
/// Heapsort needs no second list and never calls itself, which is what
/// a firmware build wants (see docs/library.md).
fn sort(items: &mut [Value], span: Span) -> Result<()> {
    let before = |a: &Value, b: &Value| -> Result<bool> {
        match ops::binary(BinaryOp::Lt, a.clone(), b.clone(), span)? {
            Value::Bool(before) => Ok(before),
            _ => Ok(false),
        }
    };
    // Move the item at `root` down until both items below it are smaller.
    let sift = |items: &mut [Value], mut root: usize, end: usize| -> Result<()> {
        loop {
            let mut child = 2 * root + 1;
            if child >= end {
                return Ok(());
            }
            if child + 1 < end && before(&items[child], &items[child + 1])? {
                child += 1;
            }
            if !before(&items[root], &items[child])? {
                return Ok(());
            }
            items.swap(root, child);
            root = child;
        }
    };
    let len = items.len();
    for root in (0..len / 2).rev() {
        sift(items, root, len)?;
    }
    for end in (1..len).rev() {
        items.swap(0, end);
        sift(items, 0, end)?;
    }
    Ok(())
}

/// What `sort` says when the function it was given changed how many
/// items the list has. runtime.c says the same.
pub const SORT_CHANGED: &str = "the function given to `sort` changed how many items the list has";

/// Put `items` in the order of `keys`, smallest key first: `sort` with
/// a function, which gave one key for each item. Items with keys that
/// are neither before the other stay in the order they were in, which
/// is what `places` is for: where each item was.
///
/// The same heapsort as `sort` above, and as `zeno_list_sort_by` in
/// runtime.c, step for step.
fn sort_by(items: &mut [Value], keys: &mut [Value], span: Span) -> Result<()> {
    let mut places: Vec<usize> = (0..items.len()).collect();
    let less = |a: &Value, b: &Value| -> Result<bool> {
        match ops::binary(BinaryOp::Lt, a.clone(), b.clone(), span)? {
            Value::Bool(less) => Ok(less),
            _ => Ok(false),
        }
    };
    let before = |keys: &[Value], places: &[usize], a: usize, b: usize| -> Result<bool> {
        if less(&keys[a], &keys[b])? {
            return Ok(true);
        }
        if less(&keys[b], &keys[a])? {
            return Ok(false);
        }
        Ok(places[a] < places[b])
    };
    let sift = |items: &mut [Value], keys: &mut [Value], places: &mut [usize], mut root: usize, end: usize| -> Result<()> {
        loop {
            let mut child = 2 * root + 1;
            if child >= end {
                return Ok(());
            }
            if child + 1 < end && before(keys, places, child, child + 1)? {
                child += 1;
            }
            if !before(keys, places, root, child)? {
                return Ok(());
            }
            items.swap(root, child);
            keys.swap(root, child);
            places.swap(root, child);
            root = child;
        }
    };
    let len = items.len();
    for root in (0..len / 2).rev() {
        sift(items, keys, &mut places, root, len)?;
    }
    for end in (1..len).rev() {
        items.swap(0, end);
        keys.swap(0, end);
        places.swap(0, end);
        sift(items, keys, &mut places, 0, end)?;
    }
    Ok(())
}

pub fn call_method(
    machine: &mut dyn Machine,
    receiver: &Value,
    name: &str,
    mut args: Vec<Value>,
    span: Span,
) -> Result {
    match receiver {
        Value::Str(this) => match name {
            "upper" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::str(this.to_ascii_uppercase()))
            }
            "lower" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::str(this.to_ascii_lowercase()))
            }
            "strip" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::str(strip(this)))
            }
            "split" => {
                arity(name, &args, 0, 1, span)?;
                let parts: Vec<Value> = match args.first() {
                    // With no separator, split on any run of spaces.
                    None => this.split(is_blank).filter(|word| !word.is_empty()).map(Value::str).collect(),
                    Some(separator) => match text(name, separator, span)? {
                        "" => return raise("ValueError", "cannot split on an empty str", span),
                        separator => this.split(separator).map(Value::str).collect(),
                    },
                };
                Ok(Value::list(parts))
            }
            // The lines of a text: what a file holds, read one at a time.
            // A line ends at "\n", and a "\r" just before it (a file
            // from Windows) goes with it. The last line need not end.
            "lines" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::list(lines(this).into_iter().map(Value::str).collect()))
            }
            "replace" => {
                arity(name, &args, 2, 2, span)?;
                let (old, new) = (text(name, &args[0], span)?, text(name, &args[1], span)?);
                Ok(Value::str(this.replace(old, new)))
            }
            "starts_with" => {
                arity(name, &args, 1, 1, span)?;
                Ok(Value::Bool(this.starts_with(text(name, &args[0], span)?)))
            }
            "ends_with" => {
                arity(name, &args, 1, 1, span)?;
                Ok(Value::Bool(this.ends_with(text(name, &args[0], span)?)))
            }
            // Where `part` first begins, counted in characters, or
            // `none` if it is not there.
            "find" => {
                arity(name, &args, 1, 1, span)?;
                Ok(match this.find(text(name, &args[0], span)?) {
                    Some(byte) => Value::Int(this[..byte].chars().count() as i64),
                    None => Value::None,
                })
            }
            "slice" => {
                arity(name, &args, 1, 2, span)?;
                let (from, to) = ends(&args, this.chars().count(), "str", span)?;
                Ok(Value::str(this.chars().skip(from).take(to - from).collect::<String>()))
            }
            // The number Unicode gives to a character: 65 for "A".
            "code" => {
                arity(name, &args, 0, 0, span)?;
                let mut chars = this.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Ok(Value::Int(c as i64)),
                    _ => raise(
                        "ValueError",
                        format!(
                            "`code` needs a str of exactly one character, and this one has {}",
                            this.chars().count()
                        ),
                        span,
                    ),
                }
            }
            // The text as UTF-8, a new list of bytes (84.3).
            "bytes" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::list(this.bytes().map(|byte| Value::Int(i64::from(byte))).collect()))
            }
            _ => fatal(format!("a str has no method `{name}`"), span),
        },
        Value::Dict(dict) => match name {
            // `get(key)` is the value, or `none` for a key that is not
            // there. `get(key, 0)` is the value, or the 0.
            "get" => {
                arity(name, &args, 1, 2, span)?;
                let found = dict.borrow().get(&ops::key(&args[0], span)?).cloned();
                Ok(found.or_else(|| args.get(1).cloned()).unwrap_or(Value::None))
            }
            // `pop(key)` takes the key out, and gives its value.
            "pop" => {
                arity(name, &args, 1, 1, span)?;
                let key = ops::key(&args[0], span)?;
                match dict.borrow_mut().remove(&key) {
                    Some(value) => Ok(value),
                    None => ops::no_key(&args[0], span),
                }
            }
            // New lists, in the order the keys were put in.
            "keys" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::list(dict.borrow().entries().iter().map(|(key, _)| key.clone()).collect()))
            }
            "values" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::list(dict.borrow().entries().iter().map(|(_, value)| value.clone()).collect()))
            }
            "clear" => {
                arity(name, &args, 0, 0, span)?;
                dict.borrow_mut().clear();
                Ok(Value::None)
            }
            _ => fatal(format!("a dict has no method `{name}`"), span),
        },
        Value::List(items) => match name {
            "append" => {
                arity(name, &args, 1, 1, span)?;
                items.borrow_mut().push(args.remove(0));
                Ok(Value::None)
            }
            "pop" => {
                arity(name, &args, 0, 1, span)?;
                // `pop(2)` takes out the item at position 2.
                if let Some(at) = args.first() {
                    let len = items.borrow().len();
                    let at = ops::position(at, len, "list", span)?;
                    return Ok(items.borrow_mut().remove(at));
                }
                match items.borrow_mut().pop() {
                    Some(item) => Ok(item),
                    None => raise("IndexError", "cannot pop from an empty list", span),
                }
            }
            // `insert(0, x)` puts `x` in front. The position may be one
            // past the last item, which is what `append` does.
            "insert" => {
                arity(name, &args, 2, 2, span)?;
                let (at, len) = (whole(name, &args[0], span)?, items.borrow().len());
                if at < 0 || at > len as i64 {
                    return raise(
                        "IndexError",
                        format!("cannot insert at {at} in a list of length {len}"),
                        span,
                    );
                }
                items.borrow_mut().insert(at as usize, args.remove(1));
                Ok(Value::None)
            }
            // `block.put(32, entry)`: the items of `entry` written over
            // the items of `block` from position 32. Nothing changes length,
            // and nothing is written unless all of them fit. The items are
            // read first, so a list put into itself is as if copied (85.1).
            "put" => {
                arity(name, &args, 2, 2, span)?;
                let at = whole(name, &args[0], span)?;
                let given: Vec<Value> = match &args[1] {
                    Value::List(given) => given.borrow().clone(),
                    other => return wrong_type(name, "a list", other, span),
                };
                let len = items.borrow().len();
                let to = at.saturating_add(given.len() as i64);
                if at < 0 || to > len as i64 {
                    return raise("IndexError", format!("put {at} to {to} is out of range for a list of length {len}"), span);
                }
                let mut held = items.borrow_mut();
                for (step, item) in given.into_iter().enumerate() {
                    held[at as usize + step] = item;
                }
                Ok(Value::None)
            }
            "reverse" => {
                arity(name, &args, 0, 0, span)?;
                items.borrow_mut().reverse();
                Ok(Value::None)
            }
            "swap" => {
                arity(name, &args, 2, 2, span)?;
                let len = items.borrow().len();
                let a = ops::position(&args[0], len, "list", span)?;
                let b = ops::position(&args[1], len, "list", span)?;
                items.borrow_mut().swap(a, b);
                Ok(Value::None)
            }
            "clear" => {
                arity(name, &args, 0, 0, span)?;
                items.borrow_mut().clear();
                Ok(Value::None)
            }
            // `people.sort(age_of)`: the function gives a key for each
            // item, and the items go in the order of their keys.
            "sort" if args.len() == 1 => {
                let function = args.remove(0);
                let mut keys = Vec::new();
                // The list is let go of before the function is called, which
                // may change it.
                let walked = items.borrow().clone();
                for item in walked {
                    let key = machine.call(function.clone(), vec![item], Vec::new(), span)?;
                    if !matches!(key, Value::Int(_) | Value::Float(_) | Value::F32(_) | Value::U64(_) | Value::Str(_)) {
                        return fatal(
                            format!(
                                "the function given to `sort` must return a number or text to order by, but it returned {}",
                                key.type_name()
                            ),
                            span,
                        );
                    }
                    keys.push(key);
                }
                let mut sorted = items.borrow().clone();
                if sorted.len() != keys.len() {
                    return raise("ValueError", SORT_CHANGED, span);
                }
                sort_by(&mut sorted, &mut keys, span)?;
                *items.borrow_mut() = sorted;
                Ok(Value::None)
            }
            "sort" => {
                arity(name, &args, 0, 1, span)?;
                // Sorted on the side, so that a `<` which fails leaves
                // the list as it was.
                let mut sorted = items.borrow().clone();
                sort(&mut sorted, span)?;
                *items.borrow_mut() = sorted;
                Ok(Value::None)
            }
            // The position of the first item equal to the one given, or
            // `none`.
            "find" => {
                arity(name, &args, 1, 1, span)?;
                Ok(match items.borrow().iter().position(|item| equal(item, &args[0])) {
                    Some(at) => Value::Int(at as i64),
                    None => Value::None,
                })
            }
            "slice" => {
                arity(name, &args, 1, 2, span)?;
                let (from, to) = ends(&args, items.borrow().len(), "list", span)?;
                Ok(Value::list(items.borrow()[from..to].to_vec()))
            }
            // `xs.cut(2, 5)`: the items `slice(2, 5)` would give, taken
            // out of the list where it is (93.2).
            "cut" => {
                arity(name, &args, 1, 2, span)?;
                let (from, to) = ends_of("cut", &args, items.borrow().len(), "list", span)?;
                let taken: Vec<Value> = items.borrow_mut().drain(from..to).collect();
                Ok(Value::list(taken))
            }
            // `words.join(", ")`: the items, with the separator between.
            "join" => {
                arity(name, &args, 1, 1, span)?;
                let separator = text(name, &args[0], span)?;
                let mut pieces = Vec::new();
                for item in items.borrow().iter() {
                    match item {
                        Value::Str(piece) => pieces.push(piece.to_string()),
                        other => {
                            return fatal(
                                format!(
                                    "`join` puts text together, and this list holds {}. \
                                     Make each item text first, with `str( )`",
                                    other.type_name()
                                ),
                                span,
                            )
                        }
                    }
                }
                Ok(Value::str(pieces.join(separator)))
            }

            // The three below take a function and call it on the items.
            // They work on a copy, so the function may safely change the list.
            "map" => {
                arity(name, &args, 1, 1, span)?;
                let function = args.remove(0);
                let mut mapped = Vec::new();
                // The list is let go of before the function is called, which
                // may change it.
                let walked = items.borrow().clone();
                for item in walked {
                    mapped.push(machine.call(function.clone(), vec![item], Vec::new(), span)?);
                }
                Ok(Value::list(mapped))
            }
            "filter" => {
                arity(name, &args, 1, 1, span)?;
                let function = args.remove(0);
                let mut kept = Vec::new();
                // The list is let go of before the function is called, which
                // may change it.
                let walked = items.borrow().clone();
                for item in walked {
                    match machine.call(function.clone(), vec![item.clone()], Vec::new(), span)? {
                        Value::Bool(true) => kept.push(item),
                        Value::Bool(false) => {}
                        other => {
                            return fatal(
                                format!(
                                    "the function given to `filter` must return true or false, but it returned {}",
                                    other.type_name()
                                ),
                                span,
                            )
                        }
                    }
                }
                Ok(Value::list(kept))
            }
            // `items.reduce(function(total, item) { ... }, start)` folds the
            // list into one value, beginning from `start`.
            "reduce" => {
                arity(name, &args, 2, 2, span)?;
                let function = args.remove(0);
                let mut total = args.remove(0);
                // The list is let go of before the function is called, which
                // may change it.
                let walked = items.borrow().clone();
                for item in walked {
                    total = machine.call(function.clone(), vec![total, item], Vec::new(), span)?;
                }
                Ok(total)
            }
            _ => fatal(format!("a list has no method `{name}`"), span),
        },
        // A pin of the board. Driving it goes through `drive`, so that
        // the line the simulated board prints comes out with the rest of
        // the program's output.
        Value::Pin(pin) => {
            arity(name, &args, 0, 0, span)?;
            match name {
                "on" => drive(machine, *pin, true),
                "off" => drive(machine, *pin, false),
                "toggle" => {
                    let level = !machine.board().read(*pin);
                    drive(machine, *pin, level)
                }
                "is_on" => Ok(Value::Bool(machine.board().read(*pin))),
                _ => fatal(format!("a pin has no method `{name}`"), span),
            }
        }
        // A serial port of the simulated board is the terminal: what is
        // sent is written out as it is, and what is read is typed.
        Value::Serial(_) => match name {
            "write" => {
                arity(name, &args, 1, 1, span)?;
                let sent = text("write", &args[0], span)?.to_string();
                machine.write(&sent);
                Ok(Value::None)
            }
            "write_bytes" => {
                arity(name, &args, 1, 1, span)?;
                let bytes = byte_list("write_bytes", &args[0], span)?;
                machine.write_bytes(&bytes);
                Ok(Value::None)
            }
            "read_byte" => {
                arity(name, &args, 0, 0, span)?;
                let byte = machine.outside().byte();
                watchdog_look(machine, 0, span)?;
                Ok(byte.map_or(Value::None, |byte| Value::Int(i64::from(byte))))
            }
            "has_byte" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::Bool(machine.outside().has_byte()))
            }
            "ended" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::Bool(machine.outside().ended()))
            }
            _ => fatal(format!("a serial port has no method `{name}`"), span),
        },
        // An I2C bus of the simulated board (decision 81): nothing is on
        // it, so no device answers, and each transfer is a line.
        Value::I2C(value) => {
            let value = *value;
            let bus = value & 255;
            let takes = match name {
                "write" | "read" => 2,
                "write_read" => 3,
                _ => 1,
            };
            arity(name, &args, takes, takes, span)?;
            let Value::Int(address) = args[0] else { return wrong_type(name, "an int", &args[0], span) };
            i2c_address(address, span)?;
            let sent = match name {
                "write" | "write_read" => Some(byte_list(name, &args[1], span)?),
                _ => None,
            };
            let reads = matches!(name, "read" | "write_read");
            if reads {
                let Value::Int(count) = args[takes - 1] else { return wrong_type(name, "an int", &args[takes - 1], span) };
                i2c_count(count, span)?;
            }
            let now = machine.board().bus_use(false, value);
            if !crate::board::bench_on() {
                if let Some(line) = now {
                    machine.write_line(&line);
                }
                machine.write_line(&crate::board::i2c_line(bus, address, sent.as_deref(), reads, None));
            }
            Ok(if reads { Value::None } else { Value::Bool(false) })
        }
        // An SPI bus of the simulated board (decision 82): nothing is on
        // it, so every byte back is 255, as a line pulled high reads; each
        // call is a line.
        Value::SPI(value) => {
            let value = *value;
            let bus = value & 255;
            arity(name, &args, 1, 1, span)?;
            let (sent, read) = match name {
                "read" => {
                    let Value::Int(count) = args[0] else { return wrong_type(name, "an int", &args[0], span) };
                    spi_count(count, span)?;
                    (vec![255u8; count as usize], true)
                }
                _ => (byte_list(name, &args[0], span)?, false),
            };
            let back = vec![255u8; sent.len()];
            let now = machine.board().bus_use(true, value);
            if !crate::board::bench_on() {
                if let Some(line) = now {
                    machine.write_line(&line);
                }
                let shown = (name != "write").then_some(back.as_slice());
                machine.write_line(&crate::board::spi_line(bus, &sent, read, shown));
            }
            Ok(match name {
                "write" => Value::None,
                _ => Value::list(back.into_iter().map(|byte| Value::Int(i64::from(byte))).collect()),
            })
        }
        // The board's storage (decision 80): what is read and written must
        // lie wholly inside the bytes that were opened.
        // `dog.feed()`: the time begins again (decision 88.1).
        Value::Watchdog => {
            arity(name, &args, 0, 0, span)?;
            match name {
                "feed" => {
                    // A late feed bites instead (88.2).
                    watchdog_look(machine, 0, span)?;
                    board::watchdog_feed();
                    Ok(Value::None)
                }
                _ => fatal(format!("a watchdog has no method `{name}`"), span),
            }
        }
        Value::Storage(size) => {
            let size = *size;
            let inside = |at: i64, count: i64, span: Span| -> Result<()> {
                if count < 0 {
                    return raise("IndexError", format!("a count of bytes is 0 or more, and this one is {count}"), span);
                }
                if at < 0 || at > size || count > size - at {
                    let what = match count {
                        0 => format!("position {at} is not inside"),
                        1 => format!("1 byte at position {at} is not inside"),
                        _ => format!("{count} bytes at position {at} are not all inside"),
                    };
                    return raise("IndexError", format!("{what} the storage, which has {size} bytes: 0 to {}", size - 1), span);
                }
                Ok(())
            };
            match name {
                "read" => {
                    arity(name, &args, 2, 2, span)?;
                    let (Value::Int(at), Value::Int(count)) = (&args[0], &args[1]) else {
                        return wrong_type("read", "two ints", &args[0], span);
                    };
                    inside(*at, *count, span)?;
                    let bytes = machine.board().storage_read(*at as usize, *count as usize);
                    Ok(Value::list(bytes.into_iter().map(|byte| Value::Int(i64::from(byte))).collect()))
                }
                "write" => {
                    arity(name, &args, 2, 2, span)?;
                    let Value::Int(at) = &args[0] else { return wrong_type("write", "an int", &args[0], span) };
                    let bytes = byte_list("write", &args[1], span)?;
                    inside(*at, bytes.len() as i64, span)?;
                    let (lines, wrong) = machine.board().storage_write(*at as usize, &bytes);
                    for line in &lines {
                        machine.write_line(line);
                    }
                    wrong.map_or(Ok(Value::None), |wrong| file_error(wrong, span))
                }
                "erase" => {
                    arity(name, &args, 0, 0, span)?;
                    let (line, wrong) = machine.board().storage_erase(size as usize);
                    if let Some(line) = &line {
                        machine.write_line(line);
                    }
                    wrong.map_or(Ok(Value::None), |wrong| file_error(wrong, span))
                }
                _ => fatal(format!("a storage has no method `{name}`"), span),
            }
        }
        // `beat.wait()`, `beat.ticks()` and `beat.restart()`, on the
        // clock `now()` reads.
        Value::Ticker(ticker, _) => {
            arity(name, &args, 0, 0, span)?;
            match name {
                "wait" => {
                    // A sleep may end a little early, so the clock is
                    // asked again until the tick has come.
                    loop {
                        let left = machine.board().ticker_left(*ticker, board::now());
                        if !(left > 0.0) {
                            break;
                        }
                        // A page cannot stop and wait (see `sleep`).
                        #[cfg(target_arch = "wasm32")]
                        return fatal(
                            "a program in a page cannot `wait` for a tick: the page would stand still until it came. \
                             Ask with `ticks()`, or say what is to happen later with `web.every(10 ms, ...)`",
                            span,
                        );
                        #[cfg(not(target_arch = "wasm32"))]
                        sleep(machine, vec![Value::Quantity(left, Rc::from("ms"))], span)?;
                    }
                    Ok(Value::Int(machine.board().ticker_ticks(*ticker, board::now())))
                }
                "ticks" => Ok(Value::Int(machine.board().ticker_ticks(*ticker, board::now()))),
                "restart" => {
                    machine.board().ticker_restart(*ticker, board::now());
                    Ok(Value::None)
                }
                _ => fatal(format!("a ticker has no method `{name}`"), span),
            }
        }
        // `lamp.duty(0.25)` and `servo.pulse(1500 us)`: the share of the
        // time the pin is on, said as a share or as a time in each
        // period.
        Value::PwmPin(pin) => {
            arity(name, &args, 1, 1, span)?;
            let hertz = machine.board().pwm_hertz(*pin);
            let share = match (name, &args[0]) {
                ("duty", Value::Float(share)) => {
                    if !(*share >= 0.0 && *share <= 1.0) {
                        return raise(
                            "ValueError",
                            format!(
                                "a duty is from 0.0 to 1.0, and this is {}. For a quarter of the time on, write 0.25",
                                Value::Float(*share)
                            ),
                            span,
                        );
                    }
                    *share
                }
                ("duty", other) => return wrong_type("duty", "a float from 0.0 to 1.0", other, span),
                ("pulse", Value::Quantity(time, unit)) => {
                    let Some(scale) = crate::units::convert(unit, "s") else {
                        return fatal(format!("`pulse` needs a time, such as `1500 us`, not a quantity in {unit}"), span);
                    };
                    let seconds = scale.apply(*time);
                    let mut share = seconds * hertz;
                    // A pulse of one whole period, give or take the last
                    // digit of the sum, is all the time on.
                    if share > 1.0 && share <= 1.0 + 1e-9 {
                        share = 1.0;
                    }
                    if !(share >= 0.0 && share <= 1.0) {
                        return raise(
                            "ValueError",
                            format!(
                                "a pulse lasts from no time to one whole period, which is {} at this frequency, and this is {}",
                                Value::Quantity(1.0 / hertz, Rc::from("s")),
                                Value::Quantity(seconds, Rc::from("s"))
                            ),
                            span,
                        );
                    }
                    share
                }
                ("pulse", other) => return wrong_type("pulse", "a time with a unit, such as `1500 us`", other, span),
                _ => return fatal(format!("a PWM pin has no method `{name}`"), span),
            };
            pwm(machine, *pin, hertz, share);
            Ok(Value::None)
        }
        // `sensor.voltage()` and `sensor.count()`: what the converter
        // reads on the pin now. The voltage is the count's share of the
        // largest count, times the reference, worked out in that order
        // in every engine and build.
        Value::AnalogPin(pin) => {
            arity(name, &args, 0, 0, span)?;
            let count = machine.board().analog_read(*pin);
            match name {
                "count" => Ok(Value::Int(count)),
                "voltage" => {
                    let volts = count as f64 / board::analog_max() as f64 * board::ANALOG_REFERENCE;
                    Ok(Value::Quantity(volts, Rc::from("V")))
                }
                _ => fatal(format!("an analog pin has no method `{name}`"), span),
            }
        }
        // `button.interrupt(falling)`: the board counts those edges of
        // the pin from now on.
        Value::InputPin(pin) if name == "interrupt" => {
            arity(name, &args, 1, 1, span)?;
            let edge = match &args[0] {
                Value::Str(edge) if &**edge == "rising" => board::RISING,
                Value::Str(edge) if &**edge == "falling" => board::FALLING,
                Value::Str(edge) if &**edge == "either" => board::RISING | board::FALLING,
                other => return wrong_type("interrupt", "`rising`, `falling` or `either`", other, span),
            };
            if machine.board().is_encoder_pin(*pin) {
                return raise(
                    "ValueError",
                    format!("pin {pin} is one of an encoder's two pins, so its edges cannot be counted with interrupt( ) too"),
                    span,
                );
            }
            machine.board().interrupt(*pin, edge);
            Ok(Value::Interrupt(*pin))
        }
        // `press.edges()`: how many edges have come since the program
        // last took them. `press.wait()`: the same, after waiting for
        // one. Nothing is wired to the simulated board, and nothing can
        // drive a pin while the program waits, so a wait with no edge
        // counted would never end: it is an error here.
        Value::Interrupt(pin) => {
            arity(name, &args, 0, 0, span)?;
            let edges = machine.board().edges(*pin);
            match name {
                "edges" => Ok(Value::Int(edges)),
                "wait" if edges > 0 => Ok(Value::Int(edges)),
                "wait" => raise("ValueError", no_edge_can_come(*pin), span),
                _ => fatal(format!("an interrupt has no method `{name}`"), span),
            }
        }
        // `knob.steps()`: the steps since the program last took them,
        // above 0 to the right (decision 91).
        Value::Encoder(which, ..) => {
            arity(name, &args, 0, 0, span)?;
            match name {
                "steps" => Ok(Value::Int(machine.board().encoder_steps(*which))),
                _ => fatal(format!("an encoder has no method `{name}`"), span),
            }
        }
        // `button.is_low()`: what the pin reads now.
        Value::InputPin(pin) => {
            arity(name, &args, 0, 0, span)?;
            match name {
                "is_high" => Ok(Value::Bool(machine.board().read(*pin))),
                "is_low" => Ok(Value::Bool(!machine.board().read(*pin))),
                _ => fatal(format!("an input pin has no method `{name}`"), span),
            }
        }
        Value::Element(id, _) => element_method(machine, *id, name, args, span),
        // `ticking.stop()`: the call that waits is called off. Stopping
        // what has stopped, or what has been called already, is nothing.
        Value::Timer(id) => match name {
            "stop" => {
                arity("stop", &args, 0, 0, span)?;
                machine.page().stop(*id);
                Ok(Value::None)
            }
            _ => fatal(format!("a Timer has no method `{name}`"), span),
        },
        // A register of the simulated board holds what was last written
        // to it, and the board prints a line when that changes.
        Value::Register(address, width) => match name {
            "read" => {
                arity(name, &args, 0, 0, span)?;
                Ok(Value::Int(machine.board().register_read(*address)))
            }
            "write" => {
                arity(name, &args, 1, 1, span)?;
                let value = match &args[0] {
                    Value::Int(value) if width.holds(*value) => *value,
                    Value::Int(value) => return raise("OverflowError", width.does_not_fit(value), span),
                    other => return wrong_type("write", "a whole number", other, span),
                };
                let line = machine.board().register_write(*address, value, (width.bits / 4) as usize);
                machine.write_line(&line);
                Ok(Value::None)
            }
            _ => fatal(format!("a register has no method `{name}`"), span),
        },
        other => fatal(format!("{} has no method `{name}`", other.type_name()), span),
    }
}

// -------------------------------------------------------------------- Modules

/// Find a built-in module by name, for `import`.
pub fn module(name: &str) -> Option<Rc<Module>> {
    let (name, members): (&'static str, Vec<(&'static str, Value)>) = match name {
        "math" => (
            "math",
            vec![
                ("pi", Value::Float(std::f64::consts::PI)),
                ("e", Value::Float(std::f64::consts::E)),
                ("sqrt", Value::Builtin(Builtin { name: "sqrt", call: sqrt })),
                ("floor", Value::Builtin(Builtin { name: "floor", call: floor })),
                ("ceil", Value::Builtin(Builtin { name: "ceil", call: ceil })),
                ("round", Value::Builtin(Builtin { name: "round", call: round })),
                ("sin", Value::Builtin(Builtin { name: "sin", call: sin })),
                ("cos", Value::Builtin(Builtin { name: "cos", call: cos })),
                ("tan", Value::Builtin(Builtin { name: "tan", call: tan })),
                ("asin", Value::Builtin(Builtin { name: "asin", call: asin })),
                ("acos", Value::Builtin(Builtin { name: "acos", call: acos })),
                ("atan", Value::Builtin(Builtin { name: "atan", call: atan })),
                ("atan2", Value::Builtin(Builtin { name: "atan2", call: atan2 })),
                ("exp", Value::Builtin(Builtin { name: "exp", call: exp })),
                ("log", Value::Builtin(Builtin { name: "log", call: log })),
                ("log2", Value::Builtin(Builtin { name: "log2", call: log2 })),
                ("log10", Value::Builtin(Builtin { name: "log10", call: log10 })),
                ("finite", Value::Builtin(Builtin { name: "finite", call: finite })),
                ("isqrt", Value::Builtin(Builtin { name: "isqrt", call: isqrt })),
            ],
        ),
        "time" => (
            "time",
            vec![
                ("sleep", Value::Builtin(Builtin { name: "sleep", call: sleep })),
                ("now", Value::Builtin(Builtin { name: "now", call: now })),
                ("micros", Value::Builtin(Builtin { name: "micros", call: micros })),
                ("wall", Value::Builtin(Builtin { name: "wall", call: wall })),
                ("sleep_micros", Value::Builtin(Builtin { name: "sleep_micros", call: sleep_micros })),
                ("bench_advance", Value::Builtin(Builtin { name: "bench_advance", call: bench_advance })),
            ],
        ),
        "files" => (
            "files",
            vec![
                ("read", Value::Builtin(Builtin { name: "read", call: files_read })),
                ("write", Value::Builtin(Builtin { name: "write", call: files_write })),
                ("read_bytes", Value::Builtin(Builtin { name: "read_bytes", call: files_read_bytes })),
                ("write_bytes", Value::Builtin(Builtin { name: "write_bytes", call: files_write_bytes })),
                ("append", Value::Builtin(Builtin { name: "append", call: files_append })),
                ("exists", Value::Builtin(Builtin { name: "exists", call: files_exists })),
                ("remove", Value::Builtin(Builtin { name: "remove", call: files_remove })),
                ("list", Value::Builtin(Builtin { name: "list", call: files_list })),
                ("make_folder", Value::Builtin(Builtin { name: "make_folder", call: files_make_folder })),
                ("handle_open", Value::Builtin(Builtin { name: "handle_open", call: files_handle_open })),
                ("handle_line", Value::Builtin(Builtin { name: "handle_line", call: files_handle_line })),
                ("handle_bytes", Value::Builtin(Builtin { name: "handle_bytes", call: files_handle_bytes })),
                ("handle_write", Value::Builtin(Builtin { name: "handle_write", call: files_handle_write })),
                ("handle_write_bytes", Value::Builtin(Builtin { name: "handle_write_bytes", call: files_handle_write_bytes })),
                ("handle_close", Value::Builtin(Builtin { name: "handle_close", call: files_handle_close })),
            ],
        ),
        "program" => (
            "program",
            vec![
                ("arguments", Value::Builtin(Builtin { name: "arguments", call: program_arguments })),
                ("run", Value::Builtin(Builtin { name: "run", call: program_run })),
                ("exit", Value::Builtin(Builtin { name: "exit", call: program_exit })),
                ("environment", Value::Builtin(Builtin { name: "environment", call: program_environment })),
                ("warn", Value::Builtin(Builtin { name: "warn", call: program_warn })),
                ("pool_taken", Value::Builtin(Builtin { name: "pool_taken", call: memory_reading })),
                ("pool_size", Value::Builtin(Builtin { name: "pool_size", call: memory_reading })),
                ("text_most", Value::Builtin(Builtin { name: "text_most", call: memory_reading })),
                ("text_size", Value::Builtin(Builtin { name: "text_size", call: memory_reading })),
                ("stack_most", Value::Builtin(Builtin { name: "stack_most", call: memory_reading })),
                ("stack_size", Value::Builtin(Builtin { name: "stack_size", call: memory_reading })),
            ],
        ),
        "python" => (
            "python",
            vec![
                ("module", Value::Builtin(Builtin { name: "module", call: python_module })),
                ("copy", Value::Builtin(Builtin { name: "copy", call: python_copy })),
            ],
        ),
        "node" => (
            "node",
            vec![
                ("module", Value::Builtin(Builtin { name: "module", call: node_module })),
                ("global", Value::Builtin(Builtin { name: "global", call: node_global })),
                ("new", Value::Builtin(Builtin { name: "new", call: node_new })),
                ("copy", Value::Builtin(Builtin { name: "copy", call: python_copy })),
            ],
        ),
        "java" => (
            "java",
            vec![
                ("type", Value::Builtin(Builtin { name: "type", call: java_type })),
                ("jar", Value::Builtin(Builtin { name: "jar", call: java_jar })),
                ("copy", Value::Builtin(Builtin { name: "copy", call: python_copy })),
            ],
        ),
        "ruby" => (
            "ruby",
            vec![
                ("require", Value::Builtin(Builtin { name: "require", call: ruby_require })),
                ("constant", Value::Builtin(Builtin { name: "constant", call: ruby_constant })),
                ("symbol", Value::Builtin(Builtin { name: "symbol", call: ruby_symbol })),
                ("copy", Value::Builtin(Builtin { name: "copy", call: python_copy })),
            ],
        ),
        "php" => (
            "php",
            vec![
                ("type", Value::Builtin(Builtin { name: "type", call: php_type })),
                ("callable", Value::Builtin(Builtin { name: "callable", call: php_callable })),
                ("constant", Value::Builtin(Builtin { name: "constant", call: php_constant })),
                ("require", Value::Builtin(Builtin { name: "require", call: php_require })),
                ("variable", Value::Builtin(Builtin { name: "variable", call: php_variable })),
                ("copy", Value::Builtin(Builtin { name: "copy", call: python_copy })),
            ],
        ),
        "lua" => (
            "lua",
            vec![
                ("require", Value::Builtin(Builtin { name: "require", call: lua_require })),
                ("global", Value::Builtin(Builtin { name: "global", call: lua_global })),
                ("copy", Value::Builtin(Builtin { name: "copy", call: python_copy })),
            ],
        ),
        "csharp" => (
            "csharp",
            vec![
                ("type", Value::Builtin(Builtin { name: "type", call: csharp_type })),
                ("assembly", Value::Builtin(Builtin { name: "assembly", call: csharp_assembly })),
                ("copy", Value::Builtin(Builtin { name: "copy", call: python_copy })),
            ],
        ),
        "c" => ("c", vec![("library", Value::Builtin(Builtin { name: "library", call: c_library }))]),
        crate::blood::C => (crate::blood::C, vec![("library", Value::Builtin(Builtin { name: "library", call: c_library }))]),
        "json" => (
            "json",
            vec![
                ("parse", Value::Builtin(Builtin { name: "parse", call: json_parse })),
                ("write", Value::Builtin(Builtin { name: "write", call: json_write })),
            ],
        ),
        "web" => (
            "web",
            vec![
                ("element", Value::Builtin(Builtin { name: "element", call: web_element })),
                ("elements", Value::Builtin(Builtin { name: "elements", call: web_elements })),
                ("create", Value::Builtin(Builtin { name: "create", call: web_create })),
                ("after", Value::Builtin(Builtin { name: "after", call: web_after })),
                ("every", Value::Builtin(Builtin { name: "every", call: web_every })),
                ("on_key", Value::Builtin(Builtin { name: "on_key", call: web_on_key })),
                ("save", Value::Builtin(Builtin { name: "save", call: web_save })),
                ("load", Value::Builtin(Builtin { name: "load", call: web_load })),
                ("forget", Value::Builtin(Builtin { name: "forget", call: web_forget })),
                ("fetch", Value::Builtin(Builtin { name: "fetch", call: web_fetch })),
                ("post", Value::Builtin(Builtin { name: "post", call: web_post })),
            ],
        ),
        "board" => (
            "board",
            vec![
                ("led", Value::Pin(board::LED)),
                ("pin", Value::Builtin(Builtin { name: "pin", call: pin })),
                ("register", Value::Builtin(Builtin { name: "register", call: register })),
                ("input_pin", Value::Builtin(Builtin { name: "input_pin", call: input_pin })),
                ("serial", Value::Builtin(Builtin { name: "serial", call: serial })),
                ("storage", Value::Builtin(Builtin { name: "storage", call: storage })),
                ("i2c", Value::Builtin(Builtin { name: "i2c", call: i2c })),
                ("bench_i2c_check", Value::Builtin(Builtin { name: "bench_i2c_check", call: bench_i2c_check })),
                ("bench_i2c_wrong", Value::Builtin(Builtin { name: "bench_i2c_wrong", call: bench_i2c_wrong })),
                ("spi", Value::Builtin(Builtin { name: "spi", call: spi })),
                ("bench_spi_check", Value::Builtin(Builtin { name: "bench_spi_check", call: bench_spi_check })),
                ("bench_spi_wrong", Value::Builtin(Builtin { name: "bench_spi_wrong", call: bench_spi_wrong })),
                ("bench_rises", Value::Builtin(Builtin { name: "bench_rises", call: bench_rises })),
                ("bench_serial_wrong", Value::Builtin(Builtin { name: "bench_serial_wrong", call: bench_serial_wrong })),
                ("analog_pin", Value::Builtin(Builtin { name: "analog_pin", call: analog_pin })),
                ("pwm_pin", Value::Builtin(Builtin { name: "pwm_pin", call: pwm_pin })),
                ("ticker", Value::Builtin(Builtin { name: "ticker", call: ticker })),
                ("restart", Value::Builtin(Builtin { name: "restart", call: restart })),
                ("watchdog", Value::Builtin(Builtin { name: "watchdog", call: watchdog })),
                ("encoder", Value::Builtin(Builtin { name: "encoder", call: encoder })),
                // What library/bench.zeno does to the board (decision 78).
                ("bench_voltage", Value::Builtin(Builtin { name: "bench_voltage", call: bench_voltage })),
                ("bench_hold", Value::Builtin(Builtin { name: "bench_hold", call: bench_hold })),
                ("bench_duty", Value::Builtin(Builtin { name: "bench_duty", call: bench_duty })),
                ("bench_hertz", Value::Builtin(Builtin { name: "bench_hertz", call: bench_hertz })),
                ("bench_level", Value::Builtin(Builtin { name: "bench_level", call: bench_level })),
                ("bench_reset", Value::Builtin(Builtin { name: "bench_reset", call: bench_reset })),
                ("bench_watchdog_bites", Value::Builtin(Builtin { name: "bench_watchdog_bites", call: bench_watchdog_bites })),
                // How an input is held: the str of its name, as in a
                // compiled program (decision 45.3).
                ("pull_up", Value::Str(Rc::from("pull_up"))),
                ("pull_down", Value::Str(Rc::from("pull_down"))),
                // Which edges an interrupt counts, by the same rule
                // (decision 50.1).
                ("rising", Value::Str(Rc::from("rising"))),
                ("falling", Value::Str(Rc::from("falling"))),
                ("either", Value::Str(Rc::from("either"))),
            ],
        ),
        _ => return None,
    };
    Some(Rc::new(Module { name, members: HashMap::from_iter(members) }))
}

/// `char(65)`: the character Unicode gives that number to, as a str.
/// The opposite of `"A".code()`.
fn char_of(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("char", &args, 1, 1, span)?;
    let code = whole("char", &args[0], span)?;
    // 0 is left out: it could not be told from the end of the text in
    // a compiled program, where text ends at the first zero byte.
    match u32::try_from(code).ok().filter(|code| *code != 0).and_then(char::from_u32) {
        Some(c) => Ok(Value::str(c.to_string())),
        None => raise("ValueError", format!("{code} is not the code of a character"), span),
    }
}

// ---------------------------------------------------------------- Files
//
// The `files` module: a whole file read as text, text written to a file,
// and two questions about a path. Each function here has a twin in
// runtime.c (`zeno_files_read` and the rest), and the two are written
// to give the same answer and the same message in every case, so that
// a compiled program prints what `zeno run` prints.

/// What is at a path.
#[derive(PartialEq)]
enum At {
    /// Nothing.
    Nothing,
    /// A file that can be read.
    File,
    /// Something else: a folder, or a file this program may not read.
    Other,
}

/// What is at the path, asked of the system without reading it: a read
/// of one byte to see would take that byte from a pipe (audit STDLIB-16).
fn at(path: &str) -> At {
    match std::fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => At::Nothing,
        Err(_) => At::Other,
        Ok(found) if found.is_dir() => At::Other,
        Ok(_) => At::File,
    }
}

/// The text arguments of a `files` function.
fn paths<'a>(name: &str, args: &'a [Value], count: usize, span: Span) -> Result<Vec<&'a str>> {
    arity(name, args, count, count, span)?;
    args.iter().map(|arg| text(name, arg, span)).collect()
}

fn file_error<T>(message: String, span: Span) -> Result<T> {
    raise("FileError", message, span)
}

/// `files.read(path)`: everything in the file, as one str.
fn files_read(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let path = paths("read", &args, 1, span)?[0];
    match at(path) {
        At::Nothing => return file_error(format!("there is no file `{path}`"), span),
        At::Other => return file_error(format!("cannot read `{path}`"), span),
        At::File => {}
    }
    let Ok(bytes) = std::fs::read(path) else {
        return file_error(format!("cannot read `{path}`"), span);
    };
    // Text is UTF-8 with no zero byte in it: a compiled program ends
    // text at the first zero.
    match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(Value::str(text)),
        _ => file_error(format!("`{path}` does not hold text"), span),
    }
}

/// `files.read_bytes(path)`: everything in the file, as a `list[u8]`,
/// one item a byte, whatever the file holds (decision 36.1).
fn files_read_bytes(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let path = paths("read_bytes", &args, 1, span)?[0];
    match at(path) {
        At::Nothing => return file_error(format!("there is no file `{path}`"), span),
        At::Other => return file_error(format!("cannot read `{path}`"), span),
        At::File => {}
    }
    match std::fs::read(path) {
        Ok(bytes) => Ok(Value::list(bytes.into_iter().map(|byte| Value::Int(byte as i64)).collect())),
        Err(_) => file_error(format!("cannot read `{path}`"), span),
    }
}

/// `files.write_bytes(path, bytes)` makes the file, or replaces what was
/// in it, with one byte for each item of the list.
fn files_write_bytes(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    use std::io::Write;
    arity("write_bytes", &args, 2, 2, span)?;
    let path = text("write_bytes", &args[0], span)?;
    let Value::List(items) = &args[1] else {
        return wrong_type("write_bytes", "a list[u8]", &args[1], span);
    };
    let mut bytes = Vec::with_capacity(items.borrow().len());
    for item in items.borrow().iter() {
        match item {
            Value::Int(n) if (0..=255).contains(n) => bytes.push(*n as u8),
            Value::Int(n) => {
                return raise("ValueError", format!("{n} is not a byte: a byte is a number from 0 to 255"), span)
            }
            other => return wrong_type("write_bytes", "a list[u8]", other, span),
        }
    }
    let file = std::fs::OpenOptions::new().write(true).truncate(true).create(true).open(path);
    match file.and_then(|mut file| file.write_all(&bytes)) {
        Ok(()) => Ok(Value::None),
        Err(_) => file_error(format!("cannot write `{path}`"), span),
    }
}

/// `files.write(path, text)` makes the file, or replaces what was in
/// it. `files.append(path, text)` adds to the end.
fn put(name: &str, args: Vec<Value>, append: bool, span: Span) -> Result {
    use std::io::Write;
    let texts = paths(name, &args, 2, span)?;
    let (path, text) = (texts[0], texts[1]);
    let mut options = std::fs::OpenOptions::new();
    if append { options.append(true) } else { options.write(true).truncate(true) };
    match options.create(true).open(path).and_then(|mut file| file.write_all(text.as_bytes())) {
        Ok(()) => Ok(Value::None),
        Err(_) => file_error(format!("cannot write `{path}`"), span),
    }
}

fn files_write(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    put("write", args, false, span)
}

fn files_append(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    put("append", args, true, span)
}

// ------------------------------------------------- A file in pieces
//
// What a `Reader` and a `Writer` of library/files.zeno are made of
// (decision 59.6). Only that file can name these: the classes keep the
// number of the open file to themselves, and close it in `release`.

/// `files.handle_open(path, how)`: open the file to read (0), to write
/// from empty (1) or to add to its end (2), as bytes on every system,
/// and give its number.
fn files_handle_open(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("handle_open", &args, 2, 2, span)?;
    let path = text("handle_open", &args[0], span)?;
    let Value::Int(how) = args[1] else { return wrong_type("handle_open", "an int", &args[1], span) };
    let file = match how {
        0 => {
            match at(path) {
                At::Nothing => return file_error(format!("there is no file `{path}`"), span),
                At::Other => return file_error(format!("cannot read `{path}`"), span),
                At::File => {}
            }
            match std::fs::File::open(path) {
                Ok(file) => crate::value::OpenFile::Reading(std::io::BufReader::new(file)),
                Err(_) => return file_error(format!("cannot read `{path}`"), span),
            }
        }
        _ => {
            let mut options = std::fs::OpenOptions::new();
            if how == 2 { options.append(true) } else { options.write(true).truncate(true) };
            match options.create(true).open(path) {
                Ok(file) => crate::value::OpenFile::Writing(file),
                Err(_) => return file_error(format!("cannot write `{path}`"), span),
            }
        }
    };
    let open = &mut machine.outside().files.open;
    let place = match open.iter().position(Option::is_none) {
        Some(place) => {
            open[place] = Some(file);
            place
        }
        None => {
            open.push(Some(file));
            open.len() - 1
        }
    };
    Ok(Value::Int(place as i64 + 1))
}

/// The open file numbered by the first argument. Only library/files.zeno
/// gives these numbers, and only while the file is open.
fn handle<'a>(machine: &'a mut dyn Machine, name: &str, args: &[Value], span: Span) -> Result<&'a mut crate::value::OpenFile> {
    let Value::Int(number) = args[0] else { return wrong_type(name, "an int", &args[0], span) };
    let open = &mut machine.outside().files.open;
    match usize::try_from(number - 1).ok().and_then(|place| open.get_mut(place)).and_then(Option::as_mut) {
        Some(file) => Ok(file),
        None => fatal(format!("there is no open file numbered {number}"), span),
    }
}

/// `files.handle_line(file, path)`: the next line without its line end
/// (a `\r` before the `\n` goes with it, 6.17), or `none` at the end.
fn files_handle_line(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    use std::io::BufRead;
    arity("handle_line", &args, 2, 2, span)?;
    let path = text("handle_line", &args[1], span)?.to_string();
    let crate::value::OpenFile::Reading(reader) = handle(machine, "handle_line", &args, span)? else {
        return file_error(format!("cannot read `{path}`"), span);
    };
    let mut line = Vec::new();
    match reader.read_until(b'\n', &mut line) {
        Ok(0) => return Ok(Value::None),
        Ok(_) => {}
        Err(_) => return file_error(format!("cannot read `{path}`"), span),
    }
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    match String::from_utf8(line) {
        Ok(text) if !text.contains('\0') => Ok(Value::str(text)),
        _ => file_error(format!("`{path}` does not hold text"), span),
    }
}

/// `files.handle_bytes(file, path, count)`: up to `count` bytes, fewer
/// at the end, none after it. `count` is never below 0: `read_bytes`
/// sees to that.
fn files_handle_bytes(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    use std::io::Read;
    arity("handle_bytes", &args, 3, 3, span)?;
    let path = text("handle_bytes", &args[1], span)?.to_string();
    let Value::Int(count) = args[2] else { return wrong_type("handle_bytes", "an int", &args[2], span) };
    let crate::value::OpenFile::Reading(reader) = handle(machine, "handle_bytes", &args, span)? else {
        return file_error(format!("cannot read `{path}`"), span);
    };
    let mut bytes = Vec::new();
    match reader.take(count.max(0) as u64).read_to_end(&mut bytes) {
        Ok(_) => Ok(Value::list(bytes.into_iter().map(|byte| Value::Int(byte as i64)).collect())),
        Err(_) => file_error(format!("cannot read `{path}`"), span),
    }
}

/// Hand `bytes` to the system before giving back, so that a full disk
/// is an error at the `write` that met it (decision 59.6).
fn handle_put(machine: &mut dyn Machine, name: &str, args: &[Value], path: &str, bytes: &[u8], span: Span) -> Result {
    use std::io::Write;
    let crate::value::OpenFile::Writing(file) = handle(machine, name, args, span)? else {
        return file_error(format!("cannot write `{path}`"), span);
    };
    match file.write_all(bytes).and_then(|()| file.flush()) {
        Ok(()) => Ok(Value::None),
        Err(_) => file_error(format!("cannot write `{path}`"), span),
    }
}

/// `files.handle_write(file, path, text)`: the text, and no line end.
fn files_handle_write(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("handle_write", &args, 3, 3, span)?;
    let path = text("handle_write", &args[1], span)?.to_string();
    let written = text("handle_write", &args[2], span)?.to_string();
    handle_put(machine, "handle_write", &args, &path, written.as_bytes(), span)
}

/// `files.handle_write_bytes(file, path, bytes)`.
fn files_handle_write_bytes(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("handle_write_bytes", &args, 3, 3, span)?;
    let path = text("handle_write_bytes", &args[1], span)?.to_string();
    let Value::List(items) = &args[2] else {
        return wrong_type("handle_write_bytes", "a list[u8]", &args[2], span);
    };
    let mut bytes = Vec::with_capacity(items.borrow().len());
    for item in items.borrow().iter() {
        match item {
            Value::Int(n) if (0..=255).contains(n) => bytes.push(*n as u8),
            Value::Int(n) => {
                return raise("ValueError", format!("{n} is not a byte: a byte is a number from 0 to 255"), span)
            }
            other => return wrong_type("handle_write_bytes", "a list[u8]", other, span),
        }
    }
    handle_put(machine, "handle_write_bytes", &args, &path, &bytes, span)
}

/// `files.handle_close(file)`: the file is closed, and its number free.
fn files_handle_close(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("handle_close", &args, 1, 1, span)?;
    handle(machine, "handle_close", &args, span)?;
    let Value::Int(number) = args[0] else { unreachable!("`handle` looked") };
    machine.outside().files.open[number as usize - 1] = None;
    Ok(Value::None)
}

/// `files.exists(path)`: is there a file there that can be read?
fn files_exists(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let path = paths("exists", &args, 1, span)?[0];
    Ok(Value::Bool(at(path) == At::File))
}

/// `files.remove(path)`: the file is gone. A folder is left alone.
fn files_remove(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let path = paths("remove", &args, 1, span)?[0];
    match at(path) {
        At::Nothing => file_error(format!("there is no file `{path}`"), span),
        At::File if std::fs::remove_file(path).is_ok() => Ok(Value::None),
        _ => file_error(format!("cannot remove `{path}`"), span),
    }
}

/// `files.list(folder)`: the names in a folder, files and folders alike,
/// sorted by the numbers of their characters, so that every engine and
/// every system gives the same list (decision 59.20). `.` and `..` are
/// not names in it.
fn files_list(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let folder = paths("list", &args, 1, span)?[0];
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return file_error(format!("there is no folder `{folder}`"), span)
        }
        Err(_) => return file_error(format!("cannot list the folder `{folder}`"), span),
    };
    let mut names = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            return file_error(format!("cannot list the folder `{folder}`"), span);
        };
        match entry.file_name().into_string() {
            Ok(name) => names.push(name),
            Err(_) => return file_error(format!("the folder `{folder}` holds a name that is not text"), span),
        }
    }
    // Text in Rust is UTF-8, and its bytes sort as its characters do.
    names.sort();
    Ok(Value::list(names.into_iter().map(Value::str).collect()))
}

/// `files.make_folder(path)`: the folder is there afterwards, with every
/// folder above it. One that is there already is left as it is. It
/// worked if the path is a folder at the end, whatever was in the way
/// (decision 59.21).
fn files_make_folder(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let path = paths("make_folder", &args, 1, span)?[0];
    let _ = std::fs::create_dir_all(path);
    match std::path::Path::new(path).is_dir() {
        true => Ok(Value::None),
        false => file_error(format!("cannot make the folder `{path}`"), span),
    }
}

/// The one number a math function takes.
fn one_number(name: &str, args: &[Value], span: Span) -> Result<f64> {
    arity(name, args, 1, 1, span)?;
    match args[0].number() {
        Some(x) => Ok(x),
        None => wrong_type(name, "a number", &args[0], span),
    }
}

fn sqrt(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let x = one_number("sqrt", &args, span)?;
    if x < 0.0 {
        return raise("ValueError", format!("cannot take the square root of {}", crate::value::float_text(x)), span);
    }
    Ok(Value::Float(x.sqrt()))
}

/// An int given to `floor`, `ceil` or `round` comes back as it is: going
/// through a float would change one past 2**53 (audit STDLIB-2).
fn whole_already(name: &str, args: &[Value], span: Span) -> Result<Option<Value>> {
    arity(name, args, 1, 1, span)?;
    Ok(match &args[0] {
        Value::Int(n) => Some(Value::Int(*n)),
        _ => None,
    })
}

fn floor(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    if let Some(n) = whole_already("floor", &args, span)? {
        return Ok(n);
    }
    Ok(Value::Int(one_number("floor", &args, span)?.floor() as i64))
}

fn ceil(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    if let Some(n) = whole_already("ceil", &args, span)? {
        return Ok(n);
    }
    Ok(Value::Int(one_number("ceil", &args, span)?.ceil() as i64))
}

/// `round(2.5)` is 3 and `round(-2.5)` is -3: a half goes away from
/// zero, as it is taught at school.
fn round(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    if let Some(n) = whole_already("round", &args, span)? {
        return Ok(n);
    }
    Ok(Value::Int(one_number("round", &args, span)?.round() as i64))
}

/// The angle given to `sin`, `cos` or `tan`, in radians. A plain number
/// is radians already, as in mathematics. An angle with a unit says
/// which it is: `sin(30 deg)`.
fn angle(name: &str, args: &[Value], span: Span) -> Result<f64> {
    arity(name, args, 1, 1, span)?;
    match &args[0] {
        Value::Quantity(x, unit) => match crate::units::convert(unit, "rad") {
            Some(scale) => Ok(scale.apply(*x)),
            None => fatal(
                format!("`{name}` needs a number or an angle, such as `30 deg`, not a quantity in {unit}"),
                span,
            ),
        },
        other => match other.number() {
            Some(x) => Ok(x),
            None => wrong_type(name, "a number or an angle, such as `30 deg`", other, span),
        },
    }
}

/// An angle that a function worked out. It is in radians, and says so.
fn radians(x: f64) -> Result {
    Ok(Value::Quantity(x, Rc::from("rad")))
}

fn sin(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(angle("sin", &args, span)?.sin()))
}

fn cos(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(angle("cos", &args, span)?.cos()))
}

fn tan(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(angle("tan", &args, span)?.tan()))
}

/// The number given to `asin` or `acos`, which is the sine or cosine
/// of some angle, and so lies from -1 to 1.
fn ratio(name: &str, args: &[Value], span: Span) -> Result<f64> {
    let x = one_number(name, args, span)?;
    if x < -1.0 || x > 1.0 {
        return raise("ValueError", format!("`{name}` needs a number from -1 to 1, and this is {}", crate::value::float_text(x)), span);
    }
    Ok(x)
}

fn asin(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    radians(ratio("asin", &args, span)?.asin())
}

fn acos(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    radians(ratio("acos", &args, span)?.acos())
}

fn atan(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    radians(one_number("atan", &args, span)?.atan())
}

/// `atan2(y, x)`: the angle of the point (x, y) seen from (0, 0), all
/// the way round, which `atan(y / x)` cannot tell.
fn atan2(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("atan2", &args, 2, 2, span)?;
    match (args[0].number(), args[1].number()) {
        (Some(y), Some(x)) => radians(y.atan2(x)),
        (None, _) => wrong_type("atan2", "two numbers", &args[0], span),
        (_, None) => wrong_type("atan2", "two numbers", &args[1], span),
    }
}

/// `math.isqrt(n)`: the largest int whose square is not above `n`, bit
/// by bit, with no float in it (decision 104.2).
fn isqrt(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("isqrt", &args, 1, 1, span)?;
    let Value::Int(n) = args[0] else { return wrong_type("isqrt", "an int", &args[0], span) };
    if n < 0 {
        return raise("ValueError", format!("cannot take the whole square root of {n}"), span);
    }
    Ok(Value::Int(whole_root(n as u64) as i64))
}

/// The whole root of `n`, bit by bit: no float, no division.
pub fn whole_root(n: u64) -> u64 {
    let (mut left, mut root) = (n, 0u64);
    let mut bit = 1u64 << 62;
    while bit > n {
        bit >>= 2;
    }
    while bit != 0 {
        if left >= root + bit {
            left -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    root
}

/// `math.finite(x)`: false for inf, -inf and NaN, true for every other
/// number (decision 103.3).
fn finite(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Bool(one_number("finite", &args, span)?.is_finite()))
}

fn exp(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(one_number("exp", &args, span)?.exp()))
}

/// The number given to a logarithm, which has to be above zero.
fn above_zero(name: &str, args: &[Value], span: Span) -> Result<f64> {
    let x = one_number(name, args, span)?;
    if x <= 0.0 {
        return raise("ValueError", format!("cannot take the logarithm of {}", crate::value::float_text(x)), span);
    }
    Ok(x)
}

fn log(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(above_zero("log", &args, span)?.ln()))
}

fn log2(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(above_zero("log2", &args, span)?.log2()))
}

fn log10(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(above_zero("log10", &args, span)?.log10()))
}

/// `sleep(500 ms)`. A time without a unit is refused, because nobody can
/// tell whether `sleep(500)` means seconds or milliseconds.
fn sleep(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("sleep", &args, 1, 1, span)?;
    let seconds = match &args[0] {
        Value::Quantity(x, unit) => match crate::units::convert(unit, "s") {
            Some(scale) => scale.apply(*x),
            None => return fatal(format!("`sleep` needs a time, such as `500 ms`, not a quantity in {unit}"), span),
        },
        other => return wrong_type("sleep", "a time with a unit, such as `500 ms`", other, span),
    };
    // With a bench the clock is moved on, never short, and the sleep
    // returns at once (decision 78.2).
    if seconds > 0.0 && board::bench_advance(board::bench_micros(seconds.min(1e9))) {
        return Ok(Value::None);
    }
    // A watchdog that bites in the sleep ends the program there (88.2).
    if seconds > 0.0 {
        watchdog_look(machine, board::bench_micros(seconds.min(1e9)), span)?;
    }
    // Zero, a negative time and "not a number" wait for nothing. A time
    // too long to count is cut to about thirty years.
    #[cfg(not(target_arch = "wasm32"))]
    if seconds > 0.0 {
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds.min(1e9)));
    }
    // A page cannot stop and wait. While a program is running nothing
    // on the page moves and no button answers, so a program that slept
    // would freeze the page for that long.
    #[cfg(target_arch = "wasm32")]
    if seconds > 0.0 {
        return fatal(
            "a program in a page cannot `sleep`: the page would stand still until it woke. \
             Say what is to happen later with `web.after(500 ms, ...)`",
            span,
        );
    }
    Ok(Value::None)
}

/// `now()`: the reading of a clock that only goes forward, in
/// milliseconds. Take two readings and subtract.
fn now(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("now", &args, 0, 0, span)?;
    Ok(Value::Quantity(board::now(), Rc::from("ms")))
}

/// `time.micros()`: the clock of `now`, in whole microseconds. Only
/// library/tasks.zeno can call it (decision 73).
fn micros(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("micros", &args, 0, 0, span)?;
    Ok(Value::Int(board::now_micros()))
}

/// `time.wall()`: the whole seconds since the start of 1970 by the
/// computer's clock, for library/date.zeno's `now` (decision 138.1).
fn wall(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("wall", &args, 0, 0, span)?;
    // A page has no such clock in Zeno built for a browser (the Rust clock
    // stops it there): `date.now()` is `none`, as on a board (audit
    // TOOLS-21).
    if cfg!(all(target_arch = "wasm32", target_os = "unknown")) {
        return Ok(Value::None);
    }
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    Ok(Value::Int(i64::try_from(since).unwrap_or(i64::MAX)))
}

/// `time.sleep_micros(n)`: `sleep` of `n` whole microseconds, for
/// library/tasks.zeno (decision 73).
fn sleep_micros(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("sleep_micros", &args, 1, 1, span)?;
    let Value::Int(n) = args[0] else { return wrong_type("sleep_micros", "an int", &args[0], span) };
    if n > 0 && board::bench_advance(n) {
        return Ok(Value::None);
    }
    sleep(machine, vec![Value::Quantity(n as f64, Rc::from("us"))], span)
}

// ---------------------------------------------------------------- The bench
//
// What library/bench.zeno is made of, and no program can name (decision
// 78). Each says in a ValueError what is wrong with what it was given,
// as `serial` does, so that no function that uses the bench has to
// say that it raises (78.3).

/// The pin of a bench built-in: one the board has, as `pin()` says.
fn bench_pin(name: &str, value: &Value, span: Span) -> Result<i64> {
    match value {
        Value::Int(pin) if (0..board::PINS).contains(pin) => Ok(*pin),
        Value::Int(pin) => raise("ValueError", format!("this board has no pin {pin}. Its pins are 0 to {}", board::PINS - 1), span),
        other => wrong_type(name, "an int", other, span),
    }
}

/// The pin of one that reads a PWM pin, which it must be.
fn bench_pwm_pin(machine: &mut dyn Machine, name: &str, value: &Value, span: Span) -> Result<i64> {
    let pin = bench_pin(name, value, span)?;
    if machine.board().bench_duty(pin).is_none() {
        return raise("ValueError", format!("pin {pin} is not a PWM pin: make it one with `pwm_pin({pin}, ...)` first"), span);
    }
    Ok(pin)
}

/// `board.bench_voltage(pin, volts)`: the pin's converter counts the
/// nearest step to this from now on.
fn bench_voltage(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_voltage", &args, 2, 2, span)?;
    let pin = bench_pin("bench_voltage", &args[0], span)?;
    let Value::Float(volts) = args[1] else { return wrong_type("bench_voltage", "a float", &args[1], span) };
    let top = board::ANALOG_REFERENCE;
    if !(0.0..=top).contains(&volts) {
        let given = Value::Quantity(volts, Rc::from("V"));
        return raise("ValueError", format!("the converter of the simulated board reads 0 V to {top} V, and was given {given}"), span);
    }
    let steps = board::analog_max() as f64;
    machine.board().bench_count(pin, (volts / top * steps + 0.5) as i64);
    Ok(Value::None)
}

/// An address on an I2C bus: seven bits, as a data sheet gives it
/// (decision 81.1). The same words in every build, and from the bench.
fn i2c_address(address: i64, span: Span) -> Result<()> {
    if !(0..=127).contains(&address) {
        return raise("ValueError", format!("an I2C address is 0 to 127, seven bits as a data sheet gives it, and this one is {address}"), span);
    }
    Ok(())
}

/// How many bytes a transfer on an I2C bus reads.
fn i2c_count(count: i64, span: Span) -> Result<()> {
    if !(0..=65_535).contains(&count) {
        return raise("IndexError", format!("a count of bytes read on an I2C bus is 0 to 65535, and this one is {count}"), span);
    }
    Ok(())
}

/// `i2c(0, 100 kHz)`: an I2C bus of the board, at that speed (decision
/// 81.1).
fn i2c(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("i2c", &args, 2, 2, span)?;
    let number = match &args[0] {
        Value::Int(number) if (0..board::I2C_BUSES).contains(number) => *number,
        Value::Int(number) => {
            return raise("ValueError", format!("this board has no I2C bus {number}. Its buses are 0 to {}", board::I2C_BUSES - 1), span)
        }
        other => return wrong_type("i2c", "an int", other, span),
    };
    let hertz = match &args[1] {
        Value::Quantity(rate, unit) => match crate::units::convert(unit, "Hz") {
            Some(scale) => scale.apply(*rate),
            None => return wrong_type("i2c", "a frequency, such as `100 kHz`", &args[1], span),
        },
        other => return wrong_type("i2c", "a frequency, such as `100 kHz`", other, span),
    };
    if !(hertz > 0.0) {
        return raise("ValueError", "the speed of an I2C bus must be above 0 Hz".to_string(), span);
    }
    let value = board::i2c_value(number, hertz);
    machine.board().bus_open(false, value);
    Ok(Value::I2C(value))
}

/// `board.bench_i2c_check(address, count)`: what a bus checks of a call,
/// for the bench's bus, in the same words.
fn bench_i2c_check(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_i2c_check", &args, 2, 2, span)?;
    let (Value::Int(address), Value::Int(count)) = (&args[0], &args[1]) else {
        return wrong_type("bench_i2c_check", "two ints", &args[0], span);
    };
    i2c_address(*address, span)?;
    i2c_count(*count, span)?;
    Ok(Value::None)
}

/// `board.bench_i2c_wrong(case, bus, address, given, asked)`: a
/// ValueError of the bench's, for a test that asked of it what cannot be
/// (decision 81.3). The words are made here, from numbers, so that no
/// build makes text for an error it may not have.
fn bench_i2c_wrong(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_i2c_wrong", &args, 5, 5, span)?;
    let mut numbers = [0i64; 5];
    for (number, arg) in numbers.iter_mut().zip(&args) {
        let Value::Int(value) = arg else { return wrong_type("bench_i2c_wrong", "an int", arg, span) };
        *number = *value;
    }
    raise("ValueError", crate::board::bench_i2c_words(numbers), span)
}

/// How many bytes `read` of an SPI bus sends and reads (decision 82.1).
fn spi_count(count: i64, span: Span) -> Result<()> {
    if !(0..=65_535).contains(&count) {
        return raise("IndexError", format!("a count of bytes read on an SPI bus is 0 to 65535, and this one is {count}"), span);
    }
    Ok(())
}

/// `spi(0, 400 kHz, mode)`: an SPI bus of the board, at that speed, in
/// that mode. The checker has put the mode third, 0 where the program
/// left it out (decision 82.1).
fn spi(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("spi", &args, 3, 3, span)?;
    let number = match &args[0] {
        Value::Int(number) if (0..board::SPI_BUSES).contains(number) => *number,
        Value::Int(number) => {
            return raise("ValueError", format!("this board has no SPI bus {number}. Its buses are 0 to {}", board::SPI_BUSES - 1), span)
        }
        other => return wrong_type("spi", "an int", other, span),
    };
    let hertz = match &args[1] {
        Value::Quantity(rate, unit) => match crate::units::convert(unit, "Hz") {
            Some(scale) => scale.apply(*rate),
            None => return wrong_type("spi", "a frequency, such as `400 kHz`", &args[1], span),
        },
        other => return wrong_type("spi", "a frequency, such as `400 kHz`", other, span),
    };
    if !(hertz > 0.0) {
        return raise("ValueError", "the speed of an SPI bus must be above 0 Hz".to_string(), span);
    }
    let mode = match &args[2] {
        Value::Int(mode @ 0..=3) => *mode,
        Value::Int(mode) => {
            return raise("ValueError", format!("the mode of an SPI bus is 0, 1, 2 or 3, as data sheets number them, and this one is {mode}"), span)
        }
        other => return wrong_type("spi", "an int", other, span),
    };
    let value = board::spi_value(number, hertz, mode);
    machine.board().bus_open(true, value);
    Ok(Value::SPI(value))
}

/// `board.bench_spi_check(count)`: what `read` checks of its count, for
/// the bench's bus, in the same words.
fn bench_spi_check(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_spi_check", &args, 1, 1, span)?;
    let Value::Int(count) = args[0] else { return wrong_type("bench_spi_check", "an int", &args[0], span) };
    spi_count(count, span)?;
    Ok(Value::None)
}

/// `board.bench_spi_wrong(case, bus, pin, given, asked)`: a ValueError of
/// the bench's SPI devices (decision 82.3), its words made from numbers.
fn bench_spi_wrong(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_spi_wrong", &args, 5, 5, span)?;
    let mut numbers = [0i64; 5];
    for (number, arg) in numbers.iter_mut().zip(&args) {
        let Value::Int(value) = arg else { return wrong_type("bench_spi_wrong", "an int", arg, span) };
        *number = *value;
    }
    raise("ValueError", crate::board::bench_spi_words(numbers), span)
}

/// `board.bench_serial_wrong(case, port)`: a ValueError of the bench's
/// end of a serial port (decision 86.2), its words made from numbers.
fn bench_serial_wrong(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_serial_wrong", &args, 2, 2, span)?;
    let mut numbers = [0i64; 2];
    for (number, arg) in numbers.iter_mut().zip(&args) {
        let Value::Int(value) = arg else { return wrong_type("bench_serial_wrong", "an int", arg, span) };
        *number = *value;
    }
    raise("ValueError", crate::board::bench_serial_words(numbers), span)
}

/// `board.bench_rises(pin)`: how many times the program drove the pin
/// from low to high (decision 82.3).
fn bench_rises(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_rises", &args, 1, 1, span)?;
    let pin = bench_pin("bench_rises", &args[0], span)?;
    Ok(Value::Int(machine.board().rises(pin)))
}

/// `board.bench_hold(pin, level)`: the outside holds the pin there.
fn bench_hold(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_hold", &args, 2, 2, span)?;
    let pin = bench_pin("bench_hold", &args[0], span)?;
    let Value::Bool(level) = args[1] else { return wrong_type("bench_hold", "a bool", &args[1], span) };
    machine.board().bench_hold(pin, level);
    Ok(Value::None)
}

/// `board.bench_duty(pin)`: the share the PWM pin is on.
fn bench_duty(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_duty", &args, 1, 1, span)?;
    let pin = bench_pwm_pin(machine, "bench_duty", &args[0], span)?;
    Ok(Value::Float(machine.board().bench_duty(pin).unwrap_or(0.0)))
}

/// `board.bench_hertz(pin)`: the frequency of the PWM pin, a float.
fn bench_hertz(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_hertz", &args, 1, 1, span)?;
    let pin = bench_pwm_pin(machine, "bench_hertz", &args[0], span)?;
    Ok(Value::Float(machine.board().pwm_hertz(pin)))
}

/// `board.bench_level(pin)`: is the pin high now?
fn bench_level(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_level", &args, 1, 1, span)?;
    let pin = bench_pin("bench_level", &args[0], span)?;
    Ok(Value::Bool(machine.board().read(pin)))
}

/// `board.bench_reset()`: what the bench set is undone.
fn bench_reset(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_reset", &args, 0, 0, span)?;
    machine.board().bench_reset();
    Ok(Value::None)
}

/// `board.bench_watchdog_bites()`: the times the watchdog bit since this
/// was last asked (decision 88.3).
fn bench_watchdog_bites(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_watchdog_bites", &args, 0, 0, span)?;
    Ok(Value::Int(board::bench_watchdog_bites()))
}

/// `time.bench_advance(ms)`: the bench's clock moves on by so many
/// milliseconds, rounded up to a whole microsecond as a sleep is.
fn bench_advance(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("bench_advance", &args, 1, 1, span)?;
    let Value::Float(ms) = args[0] else { return wrong_type("bench_advance", "a float", &args[0], span) };
    if !(ms >= 0.0) {
        let given = Value::Quantity(ms, Rc::from("ms"));
        return raise("ValueError", format!("the clock only goes forward, and was asked to move by {given}"), span);
    }
    board::bench_advance(board::bench_micros(ms / 1000.0));
    Ok(Value::None)
}

/// `pin(7)`: the pin with that number.
fn pin(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("pin", &args, 1, 1, span)?;
    match &args[0] {
        Value::Int(number) if (0..board::PINS).contains(number) => Ok(Value::Pin(*number)),
        Value::Int(number) => raise(
            "ValueError",
            format!("this board has no pin {number}. Its pins are 0 to {}", board::PINS - 1),
            span,
        ),
        other => wrong_type("pin", "an int", other, span),
    }
}

/// Set a pin high or low, and print what the simulated board shows.
/// What `press.wait()` says when the board answers that no edge can
/// ever come. The runtime of a built program says the same.
fn no_edge_can_come(pin: i64) -> String {
    format!(
        "the board says no edge can ever come on pin {pin}, so the program would wait for ever. \
         On a computer nothing is wired to a pin: drive it with `pin({pin})` before the wait"
    )
}

/// `ticker(10 ms)`: a beat with that long from one tick to the next.
/// Its first tick is one period from now.
fn ticker(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("ticker", &args, 1, 1, span)?;
    let period = match &args[0] {
        Value::Quantity(time, unit) => match crate::units::convert(unit, "ms") {
            Some(scale) => scale.apply(*time),
            None => return wrong_type("ticker", "a time with a unit, such as `10 ms`", &args[0], span),
        },
        other => return wrong_type("ticker", "a time with a unit, such as `10 ms`", other, span),
    };
    if !(period > 0.0) {
        return raise("ValueError", "the period of a ticker must be above 0 s".to_string(), span);
    }
    match machine.board().ticker(period, board::now()) {
        Some(ticker) => Ok(Value::Ticker(ticker, period)),
        None => raise(
            "ValueError",
            format!(
                "this board keeps {} tickers, and this would be one more. Make each ticker once, outside any loop",
                board::TICKERS
            ),
            span,
        ),
    }
}

/// `encoder(a, b)`: the board follows the two input pins as a knob from
/// now on, starting from no step (decision 91).
fn encoder(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("encoder", &args, 2, 2, span)?;
    let mut pins = [0; 2];
    for (at, arg) in args.iter().enumerate() {
        match arg {
            Value::InputPin(number) => pins[at] = *number,
            other => return wrong_type("encoder", "an input pin, such as `input_pin(32, pull_up)`", other, span),
        }
    }
    match machine.board().encoder(pins[0], pins[1]) {
        Ok(which) => Ok(Value::Encoder(which, pins[0], pins[1])),
        Err(message) => raise("ValueError", message, span),
    }
}

/// `pwm_pin(9, 1 kHz)`: the pin with that number, switched on and off
/// that many times a second. It starts off all the time.
fn pwm_pin(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("pwm_pin", &args, 2, 2, span)?;
    let Value::Pin(number) = pin(machine, vec![args[0].clone()], span)? else { unreachable!("`pin` gives a pin") };
    let hertz = match &args[1] {
        Value::Quantity(rate, unit) => match crate::units::convert(unit, "Hz") {
            Some(scale) => scale.apply(*rate),
            None => return wrong_type("pwm_pin", "a frequency, such as `1 kHz`", &args[1], span),
        },
        other => return wrong_type("pwm_pin", "a frequency, such as `1 kHz`", other, span),
    };
    if !(hertz > 0.0) {
        return raise("ValueError", "the frequency of a PWM signal must be above 0 Hz".to_string(), span);
    }
    pwm(machine, number, hertz, 0.0);
    Ok(Value::PwmPin(number))
}

/// Set a pin's PWM signal, and print the lines the simulated board
/// shows for it: the pin going low if it was driven high, and the signal
/// when it changes.
fn pwm(machine: &mut dyn Machine, pin: i64, hertz: f64, duty: f64) {
    let (low, changed) = machine.board().pwm(pin, hertz, duty);
    if let Some(line) = low {
        machine.write_line(&line);
    }
    if changed {
        let signal = format!("{} pwm {} at {}", board::name(pin), Value::Float(duty), Value::Quantity(hertz, Rc::from("Hz")));
        machine.write_line(&signal);
    }
}

/// `analog_pin(0)`: the pin with that number, for reading its voltage.
/// Every pin of the simulated board can be read this way.
fn analog_pin(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("analog_pin", &args, 1, 1, span)?;
    let Value::Pin(number) = pin(machine, vec![args[0].clone()], span)? else { unreachable!("`pin` gives a pin") };
    Ok(Value::AnalogPin(number))
}

/// `serial(1, 115200 baud)`: the serial port with that number.
fn serial(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("serial", &args, 2, 2, span)?;
    let number = match &args[0] {
        Value::Int(number) if (0..board::SERIALS).contains(number) => *number,
        Value::Int(number) => {
            return raise(
                "ValueError",
                format!("this board has no serial port {number}. Its ports are 0 to {}", board::SERIALS - 1),
                span,
            )
        }
        other => return wrong_type("serial", "an int", other, span),
    };
    match &args[1] {
        Value::Quantity(speed, unit) if &**unit == "baud" => {
            if !(*speed > 0.0) {
                return raise("ValueError", "the speed of a serial port must be above 0 baud".to_string(), span);
            }
        }
        other => return wrong_type("serial", "a speed in baud", other, span),
    }
    Ok(Value::Serial(number))
}

/// `restart()`: the board starts again as from its reset pin (decision
/// 87.2). The simulated board has one life: it says so, unless the bench
/// is on, and the program ends here with 0; a test fails here.
fn restart(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("restart", &args, 0, 0, span)?;
    if !board::bench_on() {
        machine.write_line(board::RESTART_LINE);
    }
    Err(crate::value::restart_at(span))
}

/// `watchdog(400 ms)`: the board's watchdog, started: from now on the
/// board starts again when that long passes with no feed. A board has
/// one, so a second call sets its time, feeds it, and gives the same
/// (decision 88.1). The time is counted in whole microseconds, rounded
/// up as a sleep is.
fn watchdog(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("watchdog", &args, 1, 1, span)?;
    let seconds = match &args[0] {
        Value::Quantity(time, unit) => match crate::units::convert(unit, "s") {
            Some(scale) => scale.apply(*time),
            None => return wrong_type("watchdog", "a time with a unit, such as `400 ms`", &args[0], span),
        },
        other => return wrong_type("watchdog", "a time with a unit, such as `400 ms`", other, span),
    };
    // The simulated board's counts to the end of the clock, so only a
    // time that is not above 0 is refused, and what was given is said in
    // ms, as every build says it.
    if !(seconds > 0.0) {
        let given = Value::Quantity(seconds * 1000.0, Rc::from("ms"));
        return raise("ValueError", format!("a watchdog's time must be above 0 s, not {given}"), span);
    }
    board::watchdog_start(board::bench_micros(seconds).clamp(1, board::WATCHDOG_LONGEST));
    Ok(Value::Watchdog)
}

/// `storage(64)`: the board's one storage, of which the program uses
/// that many bytes (decision 80).
fn storage(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("storage", &args, 1, 1, span)?;
    let size = match &args[0] {
        Value::Int(size) if (1..=board::STORAGE_BYTES).contains(size) => *size,
        Value::Int(size) => {
            return raise(
                "ValueError",
                format!(
                    "this board keeps {} bytes, so `storage` opens 1 to that many, and was asked for {size}",
                    board::STORAGE_BYTES
                ),
                span,
            )
        }
        other => return wrong_type("storage", "an int", other, span),
    };
    match machine.board().storage_open() {
        Ok(()) => Ok(Value::Storage(size)),
        Err(wrong) => file_error(wrong, span),
    }
}

/// The bytes of a `list[u8]`.
fn byte_list(name: &str, list: &Value, span: Span) -> Result<Vec<u8>> {
    let Value::List(items) = list else {
        return wrong_type(name, "a list[u8]", list, span);
    };
    let mut bytes = Vec::with_capacity(items.borrow().len());
    for item in items.borrow().iter() {
        match item {
            Value::Int(n) if (0..=255).contains(n) => bytes.push(*n as u8),
            Value::Int(n) => {
                return raise("ValueError", format!("{n} is not a byte: a byte is a number from 0 to 255"), span)
            }
            other => return wrong_type(name, "a list[u8]", other, span),
        }
    }
    Ok(bytes)
}

/// `input_pin(2, pull_up)`: the pin with that number, made an input.
fn input_pin(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("input_pin", &args, 1, 2, span)?;
    let Value::Pin(number) = pin(machine, vec![args[0].clone()], span)? else { unreachable!("`pin` gives a pin") };
    let pull = match args.get(1) {
        None => board::Pull::Nothing,
        Some(Value::Str(name)) if &**name == "pull_up" => board::Pull::Up,
        Some(Value::Str(name)) if &**name == "pull_down" => board::Pull::Down,
        Some(other) => return wrong_type("input_pin", "`pull_up` or `pull_down`", other, span),
    };
    machine.board().input(number, pull);
    Ok(Value::InputPin(number))
}

fn drive(machine: &mut dyn Machine, pin: i64, level: bool) -> Result {
    if let Some(line) = machine.board().write(pin, level) {
        machine.write_line(&line);
    }
    Ok(Value::None)
}

// ------------------------------------------------------------------- The page
//
// The `web` module. Every function here asks the page, or changes it,
// through `machine.page()`. Under `zeno run` that is a simulated page,
// which answers with the line to print for a change that could be seen
// (`page.rs`). In a browser it is the real page, and nothing is printed.

// ------------------------------------------------------------------- JSON

/// `json.parse(text)`: the value that JSON text describes (decision 18.1).
///
/// ```text
/// {"name": "Ada", "age": 36}   a dict
/// [1, 2, 3]                    a list
/// "text"                       a str
/// 12     12.5                  an int, a float
/// true   false                 a bool
/// null                         none
/// ```
///
/// A member of an object that is `null` is left out of the dict, since
/// a dict holds no `none` and gives `none` for a key that is not there
/// (10.11).
fn json_parse(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("parse", &args, 1, 1, span)?;
    let written = text("parse", &args[0], span)?;
    match crate::json::Json::parse(written) {
        Some(json) => Ok(from_json(&json)),
        None => {
            // Enough of the text to know it by, and no more.
            // The blanks before it are the four that JSON has.
            let seen = written.trim_start_matches([' ', '\t', '\n', '\r']);
            let start: String = seen.chars().take(30).collect();
            let more = if seen.chars().count() > 30 { "..." } else { "" };
            raise("ValueError", format!("this text is not JSON: `{start}{more}`"), span)
        }
    }
}

// `json.parse(text, Class)` (decision 97). `checked` makes the call
// `json..fit(text, reader, shape, classes...)`, and the reader is Zeno
// over the built-ins below, which it calls with places in the text,
// counted in bytes. Only the readers call them, with what they need.

fn json_fit(machine: &mut dyn Machine, mut args: Vec<Value>, span: Span) -> Result {
    let text = args.remove(0);
    let reader = args.remove(0);
    // An error the reader does not catch is told at the call's place:
    // the reader's own lines are hidden.
    match machine.call(reader, vec![text], Vec::new(), span) {
        Err(Control::Raise(error, at)) if at.line_in_file() >= crate::ast::READERS_LINE => {
            Err(Control::Raise(error, span))
        }
        other => other,
    }
}

/// The text and a place in it, of a reader's call.
fn json_at(args: &[Value]) -> (Rc<str>, usize) {
    let Value::Str(text) = &args[0] else { unreachable!("a reader gives text") };
    let at = match args.get(1) {
        Some(Value::Int(at)) => *at as usize,
        _ => 0,
    };
    (text.clone(), at)
}

fn json_said(args: &[Value], at: usize) -> String {
    match args.get(at) {
        Some(Value::Str(said)) => said.to_string(),
        _ => String::new(),
    }
}

fn json_number(args: &[Value], at: usize) -> i64 {
    match args.get(at) {
        Some(Value::Int(n)) => *n,
        _ => 0,
    }
}

/// What the JSON has at `at`, as a message says it.
fn json_kind(text: &str, at: usize) -> String {
    crate::json_fit::reading::kind(text.as_bytes(), at, &|n| n.to_string(), &|x| Value::Float(x).to_string())
}

fn json_wrong(what: &str, word: &str, text: &str, at: usize, span: Span) -> Result {
    raise("ValueError", format!("{what} should be {word}, and the JSON has {}", json_kind(text, at)), span)
}

fn json_scan(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let (text, _) = json_at(&args);
    match crate::json_fit::reading::scan(&text) {
        Ok(at) => Ok(Value::Int(at as i64)),
        Err(wrong) => raise("ValueError", wrong, span),
    }
}

fn json_object(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let (text, at) = json_at(&args);
    if text.as_bytes()[at] == b'{' {
        return Ok(Value::Int(at as i64));
    }
    let what = json_said(&args, 2);
    if what.is_empty() {
        let class = json_said(&args, 3);
        let article = if class.starts_with(['A', 'E', 'I', 'O', 'U', 'a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
        return raise("ValueError", format!("{article} {class} is read from an object, and the JSON is {}", json_kind(&text, at)), span);
    }
    json_wrong(&what, "an object", &text, at, span)
}

fn json_member(_: &mut dyn Machine, args: Vec<Value>, _: Span) -> Result {
    let (text, at) = json_at(&args);
    Ok(Value::Int(crate::json_fit::reading::member(text.as_bytes(), at, &json_said(&args, 2))))
}

fn json_need(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let at = json_number(&args, 0);
    if at >= 0 {
        return Ok(Value::Int(at));
    }
    raise("ValueError", format!("the JSON has no `{}`, which {} needs", json_said(&args, 1), json_said(&args, 2)), span)
}

fn json_int(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let (text, at) = json_at(&args);
    let (what, word) = (json_said(&args, 2), json_said(&args, 3));
    let (least, most) = (json_number(&args, 4), json_number(&args, 5));
    let bytes = text.as_bytes();
    if matches!(bytes[at], b'"' | b'[' | b'{' | b't' | b'f' | b'n') {
        return json_wrong(&what, &word, &text, at, span);
    }
    match crate::json_fit::reading::whole(bytes, at) {
        Ok(n) if least > most || (least..=most).contains(&n) => Ok(Value::Int(n)),
        _ => json_wrong(&what, &word, &text, at, span),
    }
}

/// A number for a float field, or past the largest f32 for an f32 one.
fn json_real(args: &[Value], word: &str, span: Span) -> Result<f64> {
    let (text, at) = json_at(args);
    let what = json_said(args, 2);
    let bytes = text.as_bytes();
    if matches!(bytes[at], b'"' | b'[' | b'{' | b't' | b'f' | b'n') {
        json_wrong(&what, word, &text, at, span)?;
    }
    let written = &bytes[at..crate::json_fit::reading::number_end(bytes, at)];
    let x = crate::json_fit::reading::number(written).unwrap_or(0.0);
    // An infinity is no number of JSON's, and past the largest f32 is
    // not an f32. -0.0 is 0.0, as `json.parse(text)` reads it.
    // An f32 is held to what `f32(x)` rounds to, so its largest, as
    // `json.write` writes it, is read again (audit STDLIB-6).
    if x.is_infinite() || (word == "an f32" && (x as f32).is_infinite()) {
        json_wrong(&what, word, &text, at, span)?;
    }
    Ok(if x == 0.0 { 0.0 } else { x })
}

fn json_float(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::Float(json_real(&args, "a float", span)?))
}

fn json_f32(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    Ok(Value::F32(json_real(&args, "an f32", span)? as f32))
}

fn json_bool(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let (text, at) = json_at(&args);
    match text.as_bytes()[at] {
        b't' => Ok(Value::Bool(true)),
        b'f' => Ok(Value::Bool(false)),
        _ => json_wrong(&json_said(&args, 2), "a bool", &text, at, span),
    }
}

fn json_str(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let (text, at) = json_at(&args);
    let what = json_said(&args, 2);
    if text.as_bytes()[at] != b'"' {
        return json_wrong(&what, "text", &text, at, span);
    }
    let (said, _) = crate::json_fit::reading::decode(text.as_bytes(), at).unwrap_or_default();
    // A str of C ends at a zero, so no runtime takes one in.
    if said.contains('\0') {
        return raise("ValueError", format!("{what} should be text, and the JSON has text with a zero in it"), span);
    }
    Ok(Value::str(&said))
}

fn json_list(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    let (text, at) = json_at(&args);
    let (what, n) = (json_said(&args, 2), json_number(&args, 3));
    let word = if n < 0 { "a list".to_string() } else { format!("a list of {n}") };
    if text.as_bytes()[at] != b'[' {
        return json_wrong(&what, &word, &text, at, span);
    }
    let count = crate::json_fit::reading::count(text.as_bytes(), at);
    if n >= 0 && count != n as u64 {
        return raise("ValueError", format!("{what} should be {word}, and the JSON has a list of {count}"), span);
    }
    Ok(Value::Int(at as i64))
}

fn json_first(_: &mut dyn Machine, args: Vec<Value>, _: Span) -> Result {
    let (text, at) = json_at(&args);
    Ok(Value::Int(crate::json_fit::reading::first(text.as_bytes(), at)))
}

fn json_next(_: &mut dyn Machine, args: Vec<Value>, _: Span) -> Result {
    let (text, at) = json_at(&args);
    Ok(Value::Int(crate::json_fit::reading::next(text.as_bytes(), at)))
}

fn json_value(_: &mut dyn Machine, args: Vec<Value>, _: Span) -> Result {
    let (text, at) = json_at(&args);
    Ok(Value::Int(crate::json_fit::reading::value(text.as_bytes(), at)))
}

fn json_null(_: &mut dyn Machine, args: Vec<Value>, _: Span) -> Result {
    let (text, at) = json_at(&args);
    Ok(Value::Bool(text.as_bytes()[at] == b'n'))
}

fn from_json(json: &crate::json::Json) -> Value {
    use crate::json::Json;
    match json {
        Json::Null => Value::None,
        Json::Bool(value) => Value::Bool(*value),
        // JSON has one kind of number. One with nothing after the point,
        // and small enough to be exact, is an int.
        Json::Number(number) if number.fract() == 0.0 && number.abs() < 9.0e15 => Value::Int(*number as i64),
        Json::Number(number) => Value::Float(*number),
        Json::Text(text) => Value::str(text),
        Json::List(items) => Value::list(items.iter().map(from_json).collect()),
        Json::Object(members) => {
            let mut dict = crate::value::Dict::default();
            for (name, value) in members.iter().filter(|(_, value)| *value != Json::Null) {
                dict.set(crate::value::Key::Str(Rc::from(name.as_str())), from_json(value));
            }
            Value::dict(dict)
        }
    }
}

/// `json.write(value)`: the value as JSON text, on one line. It takes
/// what `json.parse` gives (dicts, lists, text, numbers, bools and
/// `none`) and objects, which are written field by field. Anything
/// else has no JSON to be, and is a `ValueError`.
fn json_write(_: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("write", &args, 1, 1, span)?;
    let mut out = String::new();
    to_json(&args[0], &mut out, span, &mut Vec::new())?;
    Ok(Value::str(out))
}

/// `way`: the objects being written, from the first one in. One met again
/// holds itself, and JSON has no way to write it (audit STDLIB-14).
fn to_json(value: &Value, out: &mut String, span: Span, way: &mut Vec<usize>) -> Result<()> {
    match value {
        Value::None => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Float(x) if x.is_finite() => out.push_str(&Value::Float(*x).to_string()),
        Value::Float(x) => return raise("ValueError", format!("JSON has no way to write {x}"), span),
        // An f32 as `print` writes it (decision 97).
        Value::F32(x) if x.is_finite() => out.push_str(&Value::F32(*x).to_string()),
        Value::F32(x) => return raise("ValueError", format!("JSON has no way to write {x}"), span),
        Value::Str(text) => crate::json::write_text(text, out),
        Value::List(items) => {
            out.push('[');
            for (nth, item) in items.borrow().iter().enumerate() {
                if nth > 0 {
                    out.push(',');
                }
                to_json(item, out, span, way)?;
            }
            out.push(']');
        }
        Value::Dict(dict) => {
            out.push('{');
            for (nth, (key, value)) in dict.borrow().entries().iter().enumerate() {
                if nth > 0 {
                    out.push(',');
                }
                // A key of JSON is text. A whole number is written as one.
                match key {
                    Value::Str(text) => crate::json::write_text(text, out),
                    other => crate::json::write_text(&other.to_string(), out),
                }
                out.push(':');
                to_json(value, out, span, way)?;
            }
            out.push('}');
        }
        // An object is written as JSON calls an object: each field by
        // its name, in the order the class declares them. It is how
        // values of several types go under one roof, which a dict does
        // not allow (18.2).
        Value::Instance(instance) => {
            let key = Rc::as_ptr(instance) as *const () as usize;
            if way.contains(&key) {
                return raise("ValueError", "JSON has no way to write an object that holds itself".to_string(), span);
            }
            way.push(key);
            out.push('{');
            let fields = instance.fields.borrow();
            let mut written = 0;
            for (field, value) in instance.class.fields.iter().zip(fields.iter()) {
                if written > 0 {
                    out.push(',');
                }
                written += 1;
                crate::json::write_text(&field.name, out);
                out.push(':');
                to_json(value, out, span, way)?;
            }
            out.push('}');
            way.pop();
        }
        Value::Quantity(_, unit) => {
            return raise(
                "ValueError",
                format!("JSON has no units, and this is a quantity in {unit}. Write its number, and put the unit in the name: `[\"{unit}\": ...]`"),
                span,
            )
        }
        other => {
            return raise(
                "ValueError",
                format!("JSON has objects, lists, text, numbers, bools and none, and this is {}", other.type_name()),
                span,
            )
        }
    }
    Ok(())
}

/// Print what the simulated page shows for a change, if anything.
fn shown(machine: &mut dyn Machine, line: Option<String>) -> Result {
    if let Some(line) = line {
        machine.write_line(&line);
    }
    Ok(Value::None)
}

/// Is this something the page can call: a function, with or without a
/// name, or a method of an object?
fn can_be_called(value: &Value) -> bool {
    matches!(value, Value::Function(_) | Value::BoundMethod(..) | Value::Builtin(_) | Value::Method(..))
}

/// `web.element("#count")`: the first element of the page that answers
/// to the selector. A page that has none is a mistake in the program or
/// in the page, and the program stops there and says so.
fn web_element(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("element", &args, 1, 1, span)?;
    let selector = text("element", &args[0], span)?;
    match machine.page().element(selector) {
        Some(id) => Ok(Value::Element(id, Rc::from(selector))),
        None => raise(
            "ValueError",
            format!("the page has no element that answers to `{selector}`. `web.elements` gives a list, which may be empty"),
            span,
        ),
    }
}

/// `web.elements("li")`: every element that answers to the selector.
fn web_elements(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("elements", &args, 1, 1, span)?;
    let selector = text("elements", &args[0], span)?;
    let name: Rc<str> = Rc::from(selector);
    match machine.page().elements(selector) {
        Ok(found) => Ok(Value::list(found.into_iter().map(|id| Value::Element(id, name.clone())).collect())),
        Err(why) => raise("ValueError", why, span),
    }
}

/// `web.create("li", "Buy milk")`: a new element with that text in it.
/// It is not on the page until it is appended to one that is.
fn web_create(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("create", &args, 1, 2, span)?;
    let tag = text("create", &args[0], span)?;
    let inside = match args.get(1) {
        Some(inside) => text("create", inside, span)?,
        None => "",
    };
    // A tag is a word: letters, then letters, digits and `-`.
    let word = tag.starts_with(|c: char| c.is_ascii_alphabetic()) && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !word {
        return raise("ValueError", format!("`{tag}` is not the name of a kind of element. Write one such as `li` or `button`"), span);
    }
    let id = machine.page().create(tag, inside);
    Ok(Value::Element(id, Rc::from(format!("<{tag}>"))))
}

/// `web.after(500 ms, tick)`: call the function once, that much later.
fn web_after(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    timer(machine, "after", args, span)
}

/// `web.every(1 s, tick)`: call the function that often, for as long as
/// the page is open.
fn web_every(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    timer(machine, "every", args, span)
}

/// `after` and `every`: a time with a unit, and a function to call.
fn timer(machine: &mut dyn Machine, name: &str, mut args: Vec<Value>, span: Span) -> Result {
    arity(name, &args, 2, 2, span)?;
    let milliseconds = match &args[0] {
        Value::Quantity(x, unit) => match crate::units::convert(unit, "ms") {
            Some(scale) => scale.apply(*x),
            None => return fatal(format!("`{name}` needs a time, such as `500 ms`, not a quantity in {unit}"), span),
        },
        other => return wrong_type(name, "a time with a unit, such as `500 ms`", other, span),
    };
    // A page that calls a function every 0 ms does nothing else.
    if name == "every" && milliseconds < 1.0 {
        return raise("ValueError", "`every` needs a time of at least 1 ms", span);
    }
    let handler = args.remove(1);
    if !can_be_called(&handler) {
        return wrong_type(name, "a function to call", &handler, span);
    }
    Ok(Value::Timer(machine.page().after(milliseconds, handler, name == "every")))
}

/// `web.save("name", "Partha")`: keep text under a name. It is there
/// the next time the page is opened in the same browser.
fn web_save(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("save", &args, 2, 2, span)?;
    let (name, value) = (text("save", &args[0], span)?, text("save", &args[1], span)?);
    machine.page().save(name, value);
    Ok(Value::None)
}

/// `web.load("name")`: the text saved under the name, or `none`.
fn web_load(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("load", &args, 1, 1, span)?;
    let name = text("load", &args[0], span)?;
    Ok(machine.page().load(name).map_or(Value::None, Value::str))
}

/// `web.forget("name")`: nothing is saved under the name any more.
fn web_forget(machine: &mut dyn Machine, args: Vec<Value>, span: Span) -> Result {
    arity("forget", &args, 1, 1, span)?;
    let name = text("forget", &args[0], span)?;
    machine.page().forget(name);
    Ok(Value::None)
}

/// `web.fetch("/prices.txt", done)`: ask the network for what is at
/// that address, and call `done(status, body)` when the answer comes.
fn web_fetch(machine: &mut dyn Machine, mut args: Vec<Value>, span: Span) -> Result {
    arity("fetch", &args, 2, 2, span)?;
    let handler = args.remove(1);
    let address = text("fetch", &args[0], span)?;
    if !can_be_called(&handler) {
        return wrong_type("fetch", "a function to call", &handler, span);
    }
    machine.page().fetch(address, None, handler);
    Ok(Value::None)
}

/// `web.post("/orders", body, done)`: send `body` to that address, and
/// call `done(status, body)` with what comes back.
fn web_post(machine: &mut dyn Machine, mut args: Vec<Value>, span: Span) -> Result {
    arity("post", &args, 3, 3, span)?;
    let handler = args.remove(2);
    let (address, body) = (text("post", &args[0], span)?, text("post", &args[1], span)?);
    if !can_be_called(&handler) {
        return wrong_type("post", "a function to call", &handler, span);
    }
    machine.page().fetch(address, Some(body), handler);
    Ok(Value::None)
}

/// Does this function ask for the `Event`? One that takes a parameter
/// does: `function(event: Event) { ... }`. The checker has seen to it
/// that it takes nothing else.
fn takes_event(handler: &Value) -> bool {
    match handler {
        Value::Function(closure) => !closure.decl.params.is_empty(),
        // The first parameter of a method is `self`.
        Value::BoundMethod(_, closure) => closure.decl.params.len() > 1,
        _ => false,
    }
}

/// A number given to one of the `draw_` methods: an int or a float.
fn place(method: &str, arg: &Value, span: Span) -> Result<f64> {
    match arg {
        Value::Int(n) => Ok(*n as f64),
        Value::Float(x) => Ok(*x),
        other => wrong_type(method, "a number", other, span),
    }
}

/// `web.on_key(pressed)`: call the function with the name of each key
/// that is pressed, as a str: `"a"`, `"Enter"`, `"ArrowLeft"`.
fn web_on_key(machine: &mut dyn Machine, mut args: Vec<Value>, span: Span) -> Result {
    arity("on_key", &args, 1, 1, span)?;
    let handler = args.remove(0);
    if !can_be_called(&handler) {
        return wrong_type("on_key", "a function to call", &handler, span);
    }
    machine.page().on_key(handler);
    Ok(Value::None)
}

/// `title.text`, `name.value`: what an element shows, and what has been
/// typed into one. `None` for anything that is not asked of the page.
pub fn on_page(machine: &mut dyn Machine, object: &Value, name: &str) -> Option<Value> {
    match object {
        Value::Element(id, _) if ELEMENT_FIELDS.contains(&name) => Some(Value::str(machine.page().read(*id, name))),
        _ => None,
    }
}

/// `title.text = "Hello"`, `name.value = ""`. `None` for anything that
/// is not a change to the page.
pub fn set_on_page(machine: &mut dyn Machine, object: &Value, name: &str, value: &Value, span: Span) -> Option<Result<()>> {
    let Value::Element(id, _) = object else { return None };
    if !ELEMENT_FIELDS.contains(&name) {
        return Some(fatal(format!("an element has no `{name}` to give a new value. It has `text` and `value`"), span));
    }
    Some(match value {
        Value::Str(to) => {
            let line = machine.page().write(*id, name, to);
            shown(machine, line).map(|_| ())
        }
        other => fatal(format!("the `{name}` of an element is a str, but this is {}", other.type_name()), span),
    })
}

/// A method of an element: `button.on("click", pressed)`.
fn element_method(machine: &mut dyn Machine, id: u32, name: &str, mut args: Vec<Value>, span: Span) -> Result {
    match name {
        "on" => {
            arity(name, &args, 2, 2, span)?;
            let handler = args.remove(1);
            let event = text(name, &args[0], span)?;
            if !can_be_called(&handler) {
                return wrong_type(name, "a function to call", &handler, span);
            }
            let takes_event = takes_event(&handler);
            machine.page().on(id, event, handler, takes_event);
            Ok(Value::None)
        }
        // `button.fire("click")`: call what `on` was given for that
        // event, now, in the order given. It is how a test presses a
        // button (decision 16.3).
        "fire" => {
            arity(name, &args, 1, 1, span)?;
            let kind = text(name, &args[0], span)?;
            let target = Value::Element(id, Rc::from(machine.page().name(id)));
            let event = Value::Event(Rc::new(crate::value::Event {
                kind: Rc::from(kind),
                target,
                x: 0.0,
                y: 0.0,
                key: Rc::from(""),
            }));
            for handler in machine.page().listeners(id, kind) {
                let arguments = if handler.takes_event { vec![event.clone()] } else { Vec::new() };
                machine.call(handler.function, arguments, Vec::new(), span)?;
            }
            Ok(Value::None)
        }
        "get_style" => {
            arity(name, &args, 1, 1, span)?;
            let style = text(name, &args[0], span)?;
            Ok(machine.page().style(id, style).map_or(Value::None, Value::str))
        }
        "set_style" => {
            arity(name, &args, 2, 2, span)?;
            let (style, value) = (text(name, &args[0], span)?, text(name, &args[1], span)?);
            match machine.page().set_style(id, style, value) {
                Ok(line) => shown(machine, line),
                Err(()) => raise(
                    "ValueError",
                    format!("there is no style called `{style}`. A style is named as CSS names it: `color`, `background-color`, `font-size`"),
                    span,
                ),
            }
        }
        "draw_rect" | "draw_circle" | "draw_line" | "draw_text" | "erase" => {
            // How many numbers each takes, and whether text follows them.
            let (what, numbers, has_text) = match name {
                "draw_rect" => ("rect", 4, false),
                "draw_circle" => ("circle", 3, false),
                "draw_line" => ("line", 4, false),
                "draw_text" => ("text", 2, true),
                _ => ("erase", 0, false),
            };
            // The colour comes last, for all but `erase`.
            let words = if what == "erase" { 0 } else { 1 + has_text as usize };
            arity(name, &args, numbers + words, numbers + words, span)?;
            let places = args[..numbers].iter().map(|arg| place(name, arg, span)).collect::<Result<Vec<f64>>>()?;
            let words = args[numbers..].iter().map(|arg| text(name, arg, span)).collect::<Result<Vec<&str>>>()?;
            match machine.page().draw(id, what, &places, &words) {
                Ok(line) => shown(machine, line),
                Err(()) => raise("ValueError", format!("`{name}` draws on a `<canvas>`, and this element is not one"), span),
            }
        }
        "append" => {
            arity(name, &args, 1, 1, span)?;
            let Value::Element(child, _) = &args[0] else {
                return wrong_type(name, "an element", &args[0], span);
            };
            if machine.page().is_inside(id, *child) {
                return raise("ValueError", "an element cannot be put inside itself, or inside something it holds", span);
            }
            let line = machine.page().append(id, *child);
            shown(machine, line)
        }
        "remove" => {
            arity(name, &args, 0, 0, span)?;
            let line = machine.page().remove(id);
            shown(machine, line)
        }
        "clear" => {
            arity(name, &args, 0, 0, span)?;
            let line = machine.page().clear(id);
            shown(machine, line)
        }
        "get" => {
            arity(name, &args, 1, 1, span)?;
            let attribute = text(name, &args[0], span)?;
            Ok(machine.page().attribute(id, attribute).map_or(Value::None, Value::str))
        }
        "set" => {
            arity(name, &args, 2, 2, span)?;
            let (attribute, value) = (text(name, &args[0], span)?, text(name, &args[1], span)?);
            let line = machine.page().set_attribute(id, attribute, value);
            shown(machine, line)
        }
        "add_class" | "remove_class" => {
            arity(name, &args, 1, 1, span)?;
            let class = text(name, &args[0], span)?;
            let line = machine.page().class(id, class, name == "add_class");
            shown(machine, line)
        }
        "has_class" => {
            arity(name, &args, 1, 1, span)?;
            let class = text(name, &args[0], span)?;
            Ok(Value::Bool(machine.page().has_class(id, class)))
        }
        "show" | "hide" => {
            arity(name, &args, 0, 0, span)?;
            let line = machine.page().hide(id, name == "hide");
            shown(machine, line)
        }
        _ => fatal(format!("an element has no method `{name}`"), span),
    }
}

// ----------------------------------------------------------------- Formatting

/// Turn a value into text for an f-string. `spec` is what follows the `:` in
/// `{value:spec}`, and follows Python's layout:
///
/// ```text
/// [align][+][0][width][.precision][type]
///
/// align      <  left    >  right    ^  centre
/// +          a `+` in front of a number that is not negative
/// 0          pad numbers with zeros instead of spaces
/// width      the least number of characters to fill
/// precision  digits after the decimal point
/// type       f  fixed decimals    e E  with a power of ten
///            d  int    x X  hex    b  binary
/// ```
///
/// So `{x:.2f}` is two decimals, `{n:5}` is width 5, `{reg:08b}` is a byte
/// in binary, and `{x:+.5E}` is `+1.25000E+01`.
pub fn format(value: &Value, spec: Option<&str>, span: Span) -> Result<String> {
    let Some(spec) = spec else {
        return Ok(value.to_string());
    };
    // The checker judged the format already, by the same rule, where it
    // knew the value's type. This is for a value it did not: `any`.
    let said = |refused| layout::words(spec, refused, &value.type_name());
    let Some(format) = layout::read(spec) else {
        return fatal(said(layout::Refused::NotAFormat), span);
    };
    let fits = match value {
        Value::Int(_) | Value::U64(_) => layout::Kind::Whole,
        Value::Float(_) | Value::F32(_) | Value::Quantity(..) => layout::Kind::Fraction,
        _ => layout::Kind::Other,
    };
    if let Err(refused) = layout::takes(&format, fits) {
        return fatal(said(refused), span);
    }
    let layout::Format { align, plus, zero, width, precision, kind } = format;

    // A float type or a precision asks for fixed decimals.
    let mut body = match (kind, precision, value) {
        // `{angle:.1f}` is `30.5 deg`: the decimals are the number's,
        // and the unit follows it as it always does.
        (Some('f'), _, Value::Quantity(x, unit)) | (None, Some(_), Value::Quantity(x, unit)) => {
            format!("{x:.*} {unit}", precision.unwrap_or(6))
        }
        (Some(letter @ ('e' | 'E')), _, Value::Quantity(x, unit)) => {
            format!("{} {unit}", exponent(*x, precision.unwrap_or(6), letter))
        }
        // An f32 with `.2` alone too: the decimals of the float it is
        // exactly, as with `.2f` (decision 118.5).
        (Some('f'), _, _) | (None, Some(_), _) => format!("{:.*}", precision.unwrap_or(6), value.number().unwrap_or(f64::NAN)),
        (Some(letter @ ('e' | 'E')), _, _) => exponent(value.number().unwrap_or(f64::NAN), precision.unwrap_or(6), letter),
        (Some(kind @ ('x' | 'X' | 'b')), None, Value::U64(n)) => match kind {
            'x' => format!("{n:x}"),
            'X' => format!("{n:X}"),
            _ => format!("{n:b}"),
        },
        (Some(kind @ ('x' | 'X' | 'b')), None, Value::Int(n)) => {
            let sign = if *n < 0 { "-" } else { "" };
            let digits = match kind {
                'x' => format!("{:x}", n.unsigned_abs()),
                'X' => format!("{:X}", n.unsigned_abs()),
                _ => format!("{:b}", n.unsigned_abs()),
            };
            format!("{sign}{digits}")
        }
        _ => value.to_string(),
    };

    // A quantity is a number with its unit, and lines up as numbers do.
    let is_number = fits.is_number();
    if plus {
        // A number that is not negative, and not NaN, which has no sign.
        if !body.starts_with('-') && !body.starts_with("NaN") {
            body.insert(0, '+');
        }
    }
    let padding = width.saturating_sub(body.chars().count());
    Ok(if zero && is_number {
        // Zeros go between the sign and the digits: -0042, +0042.
        let (sign, digits) = match body.chars().next() {
            Some(sign @ ('-' | '+')) => (sign.to_string(), &body[1..]),
            _ => (String::new(), body.as_str()),
        };
        format!("{sign}{}{digits}", "0".repeat(padding))
    } else {
        // Numbers line up on the right by default, everything else on the left.
        match align.unwrap_or(if is_number { '>' } else { '<' }) {
            '<' => format!("{body}{}", " ".repeat(padding)),
            '>' => format!("{}{body}", " ".repeat(padding)),
            _ => {
                let left = padding / 2;
                format!("{}{body}{}", " ".repeat(left), " ".repeat(padding - left))
            }
        }
    })
}

/// `{x:.5e}`: one digit, the point, `precision` digits, then `e` (or
/// `E`), the power's sign and at least two digits of it: `1.25000e+01`.
/// The digits are rounded from the float's exact value, a half going to
/// the even digit, as Rust's own `{:e}` does; only the power is written
/// here. inf, -inf and NaN are as `{x:.2f}` writes them.
pub fn exponent(x: f64, precision: usize, letter: char) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let text = format!("{x:.precision$e}");
    let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let sign = if power < 0 { '-' } else { '+' };
    format!("{digits}{letter}{sign}{:02}", power.unsigned_abs())
}

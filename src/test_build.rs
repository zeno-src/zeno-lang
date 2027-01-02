//! `zeno test --build`: the tests of a file, run in the compiled program
//! (decision 60.2).
//!
//! `zeno test` runs a file and then its tests in the interpreter. Under
//! `--build` the file is compiled as `zeno build` compiles it, with its
//! tests in it, and the program that comes out runs the file and then
//! each test, and prints what `zeno test` prints, line for line. So a
//! test is held to the rules of the build: a test that shares a list is
//! refused with no collector, as the program would be.
//!
//! Three things make that happen, and this file holds what they share:
//!
//! - **Before the checker**, each test of the file becomes a function
//!   with no parameters that may raise any error, written at the end of
//!   the program, so that it sees every variable of the file as a test
//!   does (`with_tests`). The checker then checks it with the rules of
//!   the build, and each compiler compiles it as any other function.
//! - **In the compilers**, an `assert` in such a function works out its
//!   condition and, if it is false, hands the report to the runtime and
//!   leaves the function as `return` would: through every `try`, and
//!   freeing what the function owns, so that nothing catches it and
//!   nothing is left. After the program's own statements, `main` calls
//!   each test in turn (`TestBuild`).
//! - **In the runtime** of a test build only, a few functions that keep
//!   the reports in a room of a fixed size until the last test is over,
//!   and print them as `zeno test` does (`RUNTIME`). A program that is
//!   not built for its tests has none of this, and its C is what it was.

use crate::ast::{self, Expr, ExprKind, Function, Node, Program, Stmt, StmtKind};
use crate::error::Error;
use crate::token::Span;
use std::sync::Arc;

/// The tests a program was built with, in the order they run, and the
/// text of every file of the program, for the line a report shows.
#[derive(Debug, Clone, Default)]
pub struct TestBuild {
    /// For each test: the name of the function it became, and its own
    /// name, as `test "..."` wrote it.
    pub tests: Vec<(String, String)>,
    /// The source of each file of the program, the first file first.
    pub sources: Vec<String>,
    /// Built for a board: the program has no file of marks to write
    /// (see `RUNTIME`), and it runs by itself.
    pub board: bool,
    /// `zeno test --build --cover` (165.1): the number of lines of the
    /// first file, when each statement of it notes its line as it runs.
    pub cover: Option<usize>,
}

/// The name of the function the test at this place in the file becomes.
/// A name has no space in it, so no program can write it or call it.
pub fn function_name(number: usize) -> String {
    format!("test {number}")
}

/// The program, with the tests of its first file made into functions at
/// its end and every other test taken out. With `only`, the tests that
/// do not have that text in their name are taken out too (17.5).
///
/// An `assert` inside a function written in a test is refused: a failed
/// `assert` leaves its test as `return` would, and from inside another
/// function that `return` would leave the wrong one.
pub fn with_tests(mut program: Program, only: Option<&str>) -> Result<(Program, Vec<(String, String)>), Error> {
    let mut tests = Vec::new();
    let mut functions = Vec::new();
    let mut kept = Vec::new();
    for statement in std::mem::take(&mut program.statements) {
        let span = statement.span;
        let StmtKind::Test { name, body, after } = statement.kind else {
            kept.push(statement);
            continue;
        };
        if span.file() != 0 || only.is_some_and(|text| !name.contains(text)) {
            continue;
        }
        // A failed `assert` leaves a built test at once, so the lines of
        // `after each test` would not run after it, as `zeno test` runs
        // them (163.2).
        if after > 0 {
            return Err(Error::new(
                "under `zeno test --build` a file has no `after each test` yet: a test that fails would skip it. \
                 Leave out `--build`",
                body[body.len() - after].span,
            ));
        }
        if let Some(at) = assert_in_a_function(&body) {
            return Err(Error::new(
                "under `zeno test --build` an `assert` stands in the test itself, and not in a function written \
                 inside it. Let the function give back what it found, and `assert` that in the test",
                at,
            ));
        }
        let function_name = function_name(tests.len() + 1);
        tests.push((function_name.clone(), name));
        let function = Function {
            span,
            name: function_name,
            type_params: Vec::new(),
            params: Vec::new(),
            return_type: None,
            // Whatever the test raises leaves it, and fails it.
            raises: vec!["Error".to_string()],
            body,
            task: false,
            at: ast::At::default(),
        };
        functions.push(Stmt { kind: StmtKind::Function(Arc::new(function)), span });
    }
    kept.extend(functions);
    program.statements = kept;
    Ok((program, tests))
}

/// Whether `zeno test --cover` counts the line of this statement (161.1,
/// 165.1): one that does something as it runs. A declaration runs
/// whenever its file does, and a test is what runs the lines.
pub fn counted(statement: &Stmt) -> bool {
    !matches!(
        statement.kind,
        StmtKind::Function(_) | StmtKind::Class(_) | StmtKind::Enum(_) | StmtKind::Test { .. } | StmtKind::Scoped { .. } | StmtKind::Import { .. }
    )
}

/// Where the first `assert` is that stands in a function written in
/// these statements, if one does.
fn assert_in_a_function(body: &ast::Block) -> Option<Span> {
    let mut found = None;
    let mut body = body.clone();
    ast::visit(&mut body, &mut |node| {
        let inner = match node {
            Node::Stmt(Stmt { kind: StmtKind::Function(function), .. }) => function.clone(),
            Node::Expr(Expr { kind: ExprKind::Function(function), .. }) => function.clone(),
            _ => return,
        };
        if found.is_none() {
            found = first_assert(&inner.body);
        }
    });
    found
}

/// Where the first `assert` in these statements is, at any depth.
fn first_assert(body: &ast::Block) -> Option<Span> {
    let mut found = None;
    let mut body = body.clone();
    ast::visit(&mut body, &mut |node| {
        if let Node::Stmt(statement) = node {
            if found.is_none() && matches!(statement.kind, StmtKind::Assert(..) | StmtKind::AssertRaises { .. }) {
                found = Some(statement.span);
            }
        }
    });
    found
}

/// C for a string literal holding this text.
fn c_text(text: &str) -> String {
    let mut out = String::from("\"");
    for byte in text.bytes() {
        match byte {
            b'"' => out += "\\\"",
            b'\\' => out += "\\\\",
            b'\n' => out += "\\n\"\n    \"",
            b'\r' => out += "\\r",
            b'\t' => out += "\\t",
            // `??` followed by some marks is a trigraph in old C.
            b'?' => out += "\\?",
            0x20..=0x7e => out.push(byte as char),
            other => out += &format!("\\{other:03o}"),
        }
    }
    out + "\""
}

impl TestBuild {
    /// What goes after the runtime in a test build, in C and in the C
    /// runtime of an LLVM build alike: the functions below, and the text
    /// of each file of the program.
    /// With no collector the test frees an error that left it, which
    /// with one the collector does.
    pub fn runtime(&self, collector: bool) -> String {
        let mut c = String::from("\n/* The text of each file of the program, for the line a report of a test shows. */\n");
        c += "static const char *const zeno_test_sources[] = {\n";
        for source in &self.sources {
            c += &format!("    {},\n", c_text(source));
        }
        c += "};\n";
        c += &format!("static const int zeno_test_files = {};\n", self.sources.len());
        if let Some(lines) = self.cover {
            c += &format!("#define ZENO_TEST_COVER {lines}\n");
        }
        let drop = if collector { "" } else { "    zeno_error_drop(zeno_raised);\n" };
        let runtime = RUNTIME.replace("    ZENO_TEST_DROP_RAISED\n", drop);
        match self.board {
            true => c + &runtime.replace("#define ZENO_TEST_MARKS 1\n", ""),
            false => c + &runtime,
        }
    }
}

/// The part of the runtime that only a test build has.
///
/// A test that fails writes its report into a room of a fixed size, and
/// the reports are printed after the last test, where `zeno test` prints
/// them. A report that does not fit is left out whole, and counted. The
/// room is a static array, so this works with no collector and on a
/// board, where there is no `malloc`.
///
/// Run by `zeno test --build`, the program is given the name of a file in
/// `ZENO_TEST_MARKS`, and writes a mark there as its tests begin, as each
/// one ends, and when they are all over, so that the command can count
/// them, and can tell which test a program was stopped in. Run by itself
/// it prints the line of totals for its file instead.
const RUNTIME: &str = r#"
/* ------------------------------------------------------------------- Tests
 *
 * Only in a program built by `zeno test --build` (decision 60.2). */

#define ZENO_TEST_MARKS 1
#define ZENO_TEST_ROOM 8192

static char zeno_test_room[ZENO_TEST_ROOM];
static size_t zeno_test_used = 0;
static int zeno_tests_run = 0;
static int zeno_tests_failed = 0;
static int zeno_tests_left_out = 0;
static bool zeno_test_failing = false;
static bool zeno_tests_over = true;
static const char *zeno_test_running = NULL;
#ifdef ZENO_TEST_MARKS
static FILE *zeno_test_marks = NULL;

static void zeno_test_mark(char mark) {
    if (zeno_test_marks == NULL) return;
    fputc(mark, zeno_test_marks);
    fflush(zeno_test_marks);
}

/* `zeno test --build --time` (164.1): `ZENO_TEST_TIME` is set, and each
 * test's line ends with how long it took, as `zeno test --time` writes
 * it: three figures, in \xc2\xb5s, ms or s. */
static bool zeno_test_timing = false;
static double zeno_test_started = 0.0;

#endif /* ZENO_TEST_MARKS */

#ifdef ZENO_TEST_COVER
/* `zeno test --build --cover` (165.1): a byte for each line of the first
 * file, set as a statement on it runs, and written to the file named in
 * `ZENO_TEST_COVER`, a line number to a line, when the program ends. */
static unsigned char zeno_test_covered[ZENO_TEST_COVER + 1];

void zeno_test_cover(int32_t line) {
    if (line >= 0 && line <= ZENO_TEST_COVER) zeno_test_covered[line] = 1;
}

static void zeno_test_write_cover(void) {
    const char *path = getenv("ZENO_TEST_COVER");
    if (path == NULL || *path == '\0') return;
    FILE *out = fopen(path, "wb");
    if (out == NULL) return;
    for (int line = 0; line <= ZENO_TEST_COVER; line++) {
        if (zeno_test_covered[line]) fprintf(out, "%d\n", line);
    }
    fclose(out);
}
#endif /* ZENO_TEST_COVER */

/* Where the report being written began, and whether it still fits. */
static size_t zeno_test_began = 0;
static bool zeno_test_fits = true;

static void zeno_test_put(const char *text, size_t length) {
    if (!zeno_test_fits || length > ZENO_TEST_ROOM - zeno_test_used) {
        zeno_test_fits = false;
        return;
    }
    memcpy(zeno_test_room + zeno_test_used, text, length);
    zeno_test_used += length;
}

static void zeno_test_puts(const char *text) {
    zeno_test_put(text, strlen(text));
}

/* A whole number at least 0, written into `digits`, which it ends. */
static const char *zeno_test_digits(long number, char *end) {
    char *p = end;
    *--p = '\0';
    do {
        *--p = (char)('0' + number % 10);
        number /= 10;
    } while (number > 0);
    return p;
}

static void zeno_test_number(long number) {
    char digits[24];
    zeno_test_puts(zeno_test_digits(number, digits + sizeof digits));
}

/* What the program prints: where `print` writes. */
static void zeno_test_out(const char *text) {
    zeno_out(text, strlen(text));
}

static void zeno_test_out_number(long number) {
    char digits[24];
    zeno_test_out(zeno_test_digits(number, digits + sizeof digits));
}

/* The line of the source a report shows, as `zeno test` shows it. */
static void zeno_test_line(int line, const char **text, size_t *length) {
    int file = line / 1000000, number = line % 1000000;
    *text = "";
    *length = 0;
    if (file >= zeno_test_files) return;
    const char *at = zeno_test_sources[file];
    for (int n = 1; n < number && *at != '\0'; at++) {
        if (*at == '\n') n++;
    }
    if (number < 1) return;
    const char *end = at;
    while (*end != '\0' && *end != '\n') end++;
    if (end > at && end[-1] == '\r') end--;
    *text = at;
    *length = (size_t)(end - at);
}

/* A report begins: the name of the test that failed, and its message. */
static void zeno_test_begin_report(void) {
    zeno_test_failing = true;
    zeno_test_began = zeno_test_used;
    zeno_test_fits = true;
    zeno_test_puts("\nFAILED: ");
    zeno_test_puts(zeno_test_running);
    zeno_test_puts("\nerror: ");
}

/* A report ends: where it happened, the line, a caret under the place,
 * and a note if there is one. One that did not fit is taken out whole. */
static void zeno_test_end_report(int line, int col, const char *note) {
    const char *text;
    size_t length;
    zeno_test_line(line, &text, &length);
    int shown = line % 1000000, gutter = 1;
    for (int n = shown; n >= 10; n /= 10) gutter++;
    zeno_test_puts("\n");
    for (int i = 0; i < gutter; i++) zeno_test_puts(" ");
    zeno_test_puts("--> ");
    zeno_test_puts(zeno_file_of(line));
    zeno_test_puts(":");
    zeno_test_number(shown);
    zeno_test_puts(":");
    zeno_test_number(col);
    zeno_test_puts("\n");
    for (int i = 0; i < gutter; i++) zeno_test_puts(" ");
    zeno_test_puts(" |\n");
    zeno_test_number(shown);
    zeno_test_puts(" | ");
    zeno_test_put(text, length);
    zeno_test_puts("\n");
    for (int i = 0; i < gutter; i++) zeno_test_puts(" ");
    zeno_test_puts(" | ");
    /* Under the place: a tab where the line has one, so that the caret
     * lines up, and a space for every other character. */
    size_t at = 0;
    for (int c = 1; c < col && at < length; c++) {
        zeno_test_puts(text[at] == '\t' ? "\t" : " ");
        at++;
        while (at < length && ((unsigned char)text[at] & 0xC0) == 0x80) at++;
    }
    zeno_test_puts("^\n");
    if (note != NULL) {
        for (int i = 0; i < gutter; i++) zeno_test_puts(" ");
        zeno_test_puts(" = note: ");
        zeno_test_puts(note);
        zeno_test_puts("\n");
    }
    zeno_test_puts("\n");
    if (!zeno_test_fits) {
        zeno_test_used = zeno_test_began;
        zeno_tests_left_out++;
    }
}

/* `assert` found its condition false. `message` is the text after its
 * comma, or NULL; `op` the comparison, or NULL when it was not one, and
 * then `left` and `right` are not looked at. */
static void zeno_test_false(const char *message, const char *op, const char *left, const char *right, int line, int col) {
    zeno_test_begin_report();
    if (message != NULL) {
        zeno_test_puts(message);
        zeno_test_puts("\n");
    }
    zeno_test_puts("this is false");
    if (op != NULL) {
        zeno_test_puts(". The left of `");
        zeno_test_puts(op);
        zeno_test_puts("` is ");
        zeno_test_puts(left);
        zeno_test_puts(", and the right is ");
        zeno_test_puts(right);
    }
    zeno_test_end_report(line, col, NULL);
}

/* `assert raises Kind { ... }`, and the block raised nothing. */
static void zeno_test_raised_nothing(const char *kind, int line, int col) {
    zeno_test_begin_report();
    zeno_test_puts("this block was expected to raise ");
    zeno_test_puts(kind);
    zeno_test_puts(", and it raised nothing");
    zeno_test_end_report(line, col, NULL);
}

/* `assert raises Kind { ... }`, and the block raised another kind. */
static void zeno_test_raised_other(const char *kind, zeno_error *error, int line, int col) {
    char note[64] = "that error was raised on line ", digits[24];
    strcat(note, zeno_test_digits(zeno_line_of(zeno_raised_line), digits + sizeof digits));
    zeno_test_begin_report();
    zeno_test_puts("this block was expected to raise ");
    zeno_test_puts(kind);
    zeno_test_puts(", and it raised ");
    zeno_test_puts(zeno_kind_shown(error->kind));
    zeno_test_puts(": ");
    zeno_test_puts(error->message);
    zeno_test_end_report(line, col, note);
}

/* An error left the test, which fails it. It is shown where it was
 * raised, and it is over. */
static void zeno_test_uncaught(void) {
    zeno_test_begin_report();
    zeno_test_puts("uncaught ");
    zeno_test_puts(zeno_kind_shown(zeno_raised->kind));
    zeno_test_puts(": ");
    zeno_test_puts(zeno_raised->message);
    zeno_test_end_report(zeno_raised_line, zeno_raised_col, NULL);
    ZENO_TEST_DROP_RAISED
    zeno_raised = NULL;
}

/* What the room holds, and how much did not fit. */
static void zeno_tests_print_reports(void) {
    zeno_out(zeno_test_room, zeno_test_used);
    zeno_test_used = 0;
    if (zeno_tests_left_out > 0) {
        zeno_test_out("\n");
        zeno_test_out_number(zeno_tests_left_out);
        zeno_test_out(zeno_tests_left_out == 1 ? " more failure" : " more failures");
        zeno_test_out(" did not fit in the room a test build keeps for them. `zeno test` shows them all.\n");
        zeno_tests_left_out = 0;
    }
    zeno_out_now();
}

/* A program that stops before its last test is over (a fault, or
 * `program.exit`) still prints the reports of the tests before. */
static void zeno_tests_stopped(void) {
    if (zeno_tests_over) return;
    zeno_tests_over = true;
    zeno_tests_print_reports();
}

/* The program's own statements are over, and its tests begin. */
static void zeno_tests_begin(void) {
    zeno_tests_over = false;
    atexit(zeno_tests_stopped);
#ifdef ZENO_TEST_COVER
    atexit(zeno_test_write_cover);
#endif /* ZENO_TEST_COVER */
#ifdef ZENO_TEST_MARKS
    const char *marks = getenv("ZENO_TEST_MARKS");
    if (marks != NULL && *marks != '\0') zeno_test_marks = fopen(marks, "wb");
    const char *timing = getenv("ZENO_TEST_TIME");
    zeno_test_timing = timing != NULL && *timing != '\0';
    zeno_test_mark('s');
#endif /* ZENO_TEST_MARKS */
}

#ifdef ZENO_TEST_MARKS
static void zeno_test_out_took(double milliseconds) {
    double value = milliseconds * 1000.0;
    const char *unit = "\xc2\xb5s";
    if (value >= 1e6) {
        value /= 1e6;
        unit = "s";
    } else if (value >= 1000.0) {
        value /= 1000.0;
        unit = "ms";
    }
    int places = value < 10.0 ? 2 : value < 100.0 ? 1 : 0;
    char text[48];
    snprintf(text, sizeof text, "  (%.*f %s)", places, value, unit);
    zeno_test_out(text);
}
#endif /* ZENO_TEST_MARKS */

static void zeno_test_begin(const char *name) {
    zeno_test_running = name;
    zeno_test_failing = false;
#ifdef ZENO_TEST_MARKS
    if (zeno_test_timing) zeno_test_started = zeno_now();
#endif /* ZENO_TEST_MARKS */
}

/* The test is over: say how it went, as `zeno test` does. */
static void zeno_test_end(void) {
    zeno_tests_run++;
    if (zeno_test_failing) zeno_tests_failed++;
    zeno_test_out(zeno_test_failing ? "  FAILED  " : "  ok      ");
    zeno_test_out(zeno_test_running);
#ifdef ZENO_TEST_MARKS
    if (zeno_test_timing) zeno_test_out_took(zeno_now() - zeno_test_started);
#endif /* ZENO_TEST_MARKS */
    zeno_test_out("\n");
#ifdef ZENO_TEST_MARKS
    zeno_test_mark(zeno_test_failing ? 'f' : 'p');
#endif /* ZENO_TEST_MARKS */
}

/* Every test is over: the reports, and the totals when nobody counts
 * them. The program ends with 1 if any test failed. */
static int zeno_tests_end(void) {
    zeno_tests_over = true;
    zeno_tests_print_reports();
#ifdef ZENO_TEST_MARKS
    if (zeno_test_marks != NULL) {
        zeno_test_mark('e');
        fclose(zeno_test_marks);
        zeno_test_marks = NULL;
        return zeno_tests_failed > 0;
    }
#endif /* ZENO_TEST_MARKS */
    if (zeno_tests_run == 0) {
        zeno_test_out("\nNo tests were run.\n");
    } else {
        zeno_test_out("\n");
        zeno_test_out_number(zeno_tests_run);
        zeno_test_out(zeno_tests_run == 1 ? " test: " : " tests: ");
        zeno_test_out_number(zeno_tests_run - zeno_tests_failed);
        zeno_test_out(" passed, ");
        zeno_test_out_number(zeno_tests_failed);
        zeno_test_out(" failed.\n");
    }
    zeno_out_now();
    return zeno_tests_failed > 0;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit_c::{self, Build};
    use crate::{checker, emit_llvm, interpreter, lexer, modules, parser, value};
    use std::process::Command;

    /// What `zeno test test.zeno` prints for this file, as `main.rs`
    /// prints it, with the line of totals that a program built for its
    /// tests prints when it runs by itself.
    fn interpreted(source: &str) -> String {
        // Joined as `zeno test` joins it, so that a test can use the part
        // of the library written in Zeno, such as `files.read_from`.
        let program = crate::modules::testing::load(source).program.unwrap_or_else(|errors| panic!("{}", errors[0].message));
        let (program, errors, _) = checker::checked(program, checker::Rules::default());
        assert!(errors.is_empty(), "the checker refused the program: {:?}", errors[0].message);
        let (output, tested) = interpreter::run_tests(&program, true, value::testing::outside(), None);
        let tested = tested.expect("the program ran to its tests");
        let files = [modules::File { path: "test.zeno".to_string(), source: source.to_string() }];
        let mut out = format!("test.zeno\n{output}");
        for test in &tested {
            if let Some(failure) = &test.failure {
                out += &format!("\nFAILED: {}\n{}", test.name, crate::shown(&files, failure));
            }
        }
        let failed = tested.iter().filter(|test| test.failure.is_some()).count();
        out += &match tested.len() {
            0 => "\nNo tests were run.\n".to_string(),
            n => format!("\n{}: {} passed, {failed} failed.\n", crate::error::counted(n, "test"), n - failed),
        };
        out
    }

    /// The file built for its tests, the way asked, and run by itself:
    /// what it printed, what it wrote as errors, and the number it ended
    /// with. `None` if this machine has no compiler for it.
    fn compiled(name: &str, source: &str, build: Build, llvm: bool) -> Option<(String, String, i32)> {
        // Joined as `zeno test` joins it, so that a test can use the part
        // of the library written in Zeno, such as `files.read_from`.
        let program = crate::modules::testing::load(source).program.unwrap_or_else(|errors| panic!("{}", errors[0].message));
        let (program, tests) = with_tests(program, None).expect("the tests are made functions");
        let (program, errors, types) = checker::checked(program, build.rules());
        assert!(errors.is_empty(), "the build's checker refused the program: {:?}", errors[0].message);
        let built = TestBuild { tests, sources: vec![source.to_string()], board: false, cover: None };
        let dir = std::env::temp_dir().join(format!("zeno-test-build-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temporary folder");
        let binary = dir.join(emit_c::program_file("tests"));
        // The traps (decision 106) when `cargo test` is given the word,
        // and always for the test of their piece.
        let options = emit_c::Options { never_traps: emit_c::never_traps() || name.starts_with("piece-ZENO_NEVER"), ..Default::default() };
        let mut command = match llvm {
            false => {
                let c = emit_c::emit_tests(&program, &types, "test.zeno", build, options, &built)
                    .unwrap_or_else(|error| panic!("the C build refused it: {}", error.message));
                std::fs::write(dir.join("tests.c"), c).expect("the C is written");
                let mut command = Command::new("cc");
                command.arg(dir.join("tests.c"));
                command
            }
            true => {
                let ir = emit_llvm::emit_tests(&program, &types, "test.zeno", build, true, options, &built)
                    .unwrap_or_else(|error| panic!("the LLVM build refused it: {}", error.message));
                let runtime = emit_c::with_pieces(&emit_llvm::runtime_for(build, false), &emit_c::pieces_in_ir(&ir));
                let runtime = emit_c::with_board_parts(&runtime, &emit_c::board_parts_in_ir(&ir));
                let runtime = runtime + &emit_llvm::tests_runtime(&built, build);
                std::fs::write(dir.join("tests.ll"), ir).expect("the IR is written");
                std::fs::write(dir.join("tests_runtime.c"), runtime).expect("the runtime is written");
                let mut command = Command::new("clang");
                command.args(["-Wno-override-module"]).arg(dir.join("tests.ll")).arg(dir.join("tests_runtime.c"));
                command
            }
        };
        let made = command.arg("-DZENO_MEMORY_REPORT").arg("-o").arg(&binary).args(emit_c::LIBRARIES).output();
        let Ok(made) = made else {
            eprintln!("no compiler for this build here; skipping it");
            return None;
        };
        assert!(made.status.success(), "it does not compile:\n{}", String::from_utf8_lossy(&made.stderr));
        let ran = Command::new(&binary).env_remove("ZENO_TEST_MARKS").output().expect("the program runs");
        let _ = std::fs::remove_dir_all(&dir);
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Some((text(&ran.stdout), text(&ran.stderr), ran.status.code().unwrap_or(-1)))
    }

    /// Every build of the file, C and LLVM, prints what `zeno test`
    /// prints, ends with 1 when a test failed, and with no collector
    /// gives back every block it took.
    fn same_every_way(name: &str, source: &str, builds: &[Build]) {
        let expected = interpreted(source);
        let failed = !expected.contains(" 0 failed.") && !expected.contains("No tests were run.");
        for &build in builds {
            for llvm in [false, true] {
                let way = format!("{name}-{build:?}-{}", if llvm { "llvm" } else { "c" });
                let Some((printed, errors, status)) = compiled(&way, source, build, llvm) else {
                    continue;
                };
                assert_eq!(printed, expected, "{way} prints something else\n{errors}");
                assert_eq!(status, i32::from(failed), "{way} ends with {status}\n{errors}");
                if build == Build::NoCollector {
                    assert!(errors.contains(", 0 blocks left at the end"), "{way} leaves memory:\n{errors}");
                }
            }
        }
    }

    const EVERY_BUILD: &[Build] = &[Build::Ordinary, Build::Firmware, Build::NoCollector];

    #[test]
    fn a_test_build_prints_what_zeno_test_prints() {
        same_every_way(
            "plain",
            "function half(n: int) -> int raises ValueError {\n    if n % 2 == 1 {\n        raise ValueError(\"odd\")\n    }\n    \
             return n // 2\n}\nvar calls = 0\nprint(\"the program\")\n\
             test \"even\" {\n    calls += 1\n    assert half(4) == 2\n    print(\"in the test\")\n}\n\
             test \"wrong\" {\n    assert half(4) == 3\n    print(\"never\")\n}\n\
             test \"odd\" {\n    assert raises ValueError {\n        half(3)\n    }\n}\n\
             test \"nothing raised\" {\n    assert raises ValueError {\n        half(2)\n    }\n}\n\
             test \"another kind\" {\n    assert raises KeyError {\n        half(3)\n    }\n}\n\
             test \"any kind\" {\n    assert raises Error {\n        half(3)\n    }\n}\n\
             test \"an error\" {\n    half(5)\n}\n\
             test \"plain\" {\n    assert calls > 0 and not false\n    assert \"a\" in [\"b\"]\n}\n\
             test \"with a message\" {\n    let xs = [1, 2]\n    assert len(xs) == 3, f\"xs is {xs}\"\n}\n\
             test \"a message alone\" {\n    assert calls == 5 or false, \"calls is not five\"\n}\n\
             test \"none\" {\n    let x: int or none = 3\n    assert x is none\n}\n\
             test \"not none\" {\n\tlet y: str or none = none\n\tassert y is not none\n}\n\
             test \"compared\" {\n    assert [1, 2] != [1, 2]\n}\n",
            EVERY_BUILD,
        );
    }

    /// `assert x is not none` holds for the lines after it (92.5): with
    /// `and`, with a message, and `is none` too. A failed one ends its
    /// test before the line that needs it.
    #[test]
    fn an_assert_holds_for_the_lines_after_it() {
        same_every_way(
            "narrowed",
            "class Reply {\n    size: int\n    name: str\n}\nfunction answer(n: int) -> Reply or none {\n    if n < 0 {\n        return none\n    }\n    return Reply(size=n, name=\"r\")\n}\nfunction two(n: int) -> int or none {\n    if n == 0 {\n        return none\n    }\n    return n * 2\n}\ntest \"the answer is a reply\" {\n    let r = answer(4)\n    assert r is not none\n    assert r.size == 4\n    let a = two(3)\n    let b = two(5)\n    assert a is not none and b is not none, \"both came\"\n    assert a + b == 16\n    let c = two(0)\n    assert c is none\n}\ntest \"a failed assert ends its test\" {\n    let r = answer(-1)\n    assert r is not none, \"no reply\"\n    print(r.name)\n}\n",
            EVERY_BUILD,
        );
    }

    /// A list of a fixed length given to a function that hands it to a
    /// port, a bus or storage is taken with the bench in use as it is in
    /// the program (decision 92.2): the bench gives each of its functions
    /// a copy of what was sent. A list of lists written out where a
    /// `list[list[u8]]` is wanted is made of lists of u8.
    #[test]
    fn a_fixed_list_goes_through_the_bench() {
        assert!(interpreted(BENCH_FIXED).contains("2 tests: 2 passed, 0 failed."));
        same_every_way("bench-fixed", BENCH_FIXED, EVERY_BUILD);
    }

    /// Tickers of short periods on the bench, whose clock moves only
    /// when told: every tick is counted, 7 us and 1.1 ms ones too, in
    /// `zeno test` and in every build of the tests (decision 95.2: the
    /// bench keeps its ticker as before, and a board's whole clock does
    /// not reach it).
    #[test]
    fn a_ticker_of_short_periods_counts_on_the_bench() {
        let printed = interpreted(BENCH_TICKS);
        assert!(printed.contains("1000 333 90 14285\n7 2 1 100\n11 4 1 157\nrounds of one period that did not give 1: 0\n"), "{printed}");
        same_every_way("bench-ticks", BENCH_TICKS, EVERY_BUILD);
    }

    const BENCH_TICKS: &str = r#"import bench
from board import ticker

test "ticks of short periods are counted right" {
    let a = ticker(100 us)
    let b = ticker(300 us)
    let c = ticker(1.1 ms)
    let d = ticker(7 us)
    var got_a = 0
    var got_b = 0
    var got_c = 0
    var got_d = 0
    for round in range(1000) {
        bench.advance(100 us)
        got_a += a.ticks()
        got_b += b.ticks()
        got_c += c.ticks()
        got_d += d.ticks()
    }
    print(got_a, got_b, got_c, got_d)
    bench.advance(700 us)
    print(a.ticks(), b.ticks(), c.ticks(), d.ticks())
    bench.advance(1100 us)
    print(a.ticks(), b.ticks(), c.ticks(), d.ticks())
    let e = ticker(100 us)
    var worst = 0
    for round in range(50) {
        bench.advance(100 us)
        let came = e.ticks()
        if came != 1 {
            worst += 1
        }
    }
    print("rounds of one period that did not give 1:", worst)
}
"#;

    const BENCH_FIXED: &str = r#"from board import storage, serial, i2c, spi, pin
import bench

let kept = storage(16)
let port = serial(1, 9600 baud)
let bus = i2c(0, 100 kHz)
let wire = spi(0, 1 MHz)
let heard: list[u8] = []

function echo(sent: list[u8]) -> list[u8] {
    heard.extend(sent)
    return [u8(len(sent))]
}

function device(sent: list[u8], count: int) -> list[u8] or none {
    heard.extend(sent)
    var back: list[u8] = []
    for step in range(count) {
        back.append(7)
    }
    return back
}

function chip(sent: list[u8], first: bool) -> list[u8] {
    heard.extend(sent)
    var back = sent.copy()
    back[0] = 99
    return back
}

function into(of: list[u8]) -> int {
    port.write_bytes(of)
    let ok = bus.write(0x48, of)
    let read = bus.write_read(0x48, of, 2)
    let back = wire.transfer(of)
    wire.write(of)
    kept.write(0, of)
    var count = len(back) + int(back[0])
    if ok {
        count += 100
    }
    if read is not none {
        count += len(read) * 1000
    }
    return count
}

function found(of: list[u8], rows: list[list[u8]]) -> int or none {
    return rows.find(of)
}

test "a fixed list goes through the bench" {
    bench.serial_function(1, echo)
    bench.i2c_function(0, 0x48, device)
    bench.spi_function(0, 5, chip)
    let select = pin(5)
    select.off()
    let three: list[u8, 3] = [65, 66, 67]
    assert into(three) == 3 + 99 + 100 + 2000
    assert three == [65, 66, 67]
    assert heard == [65, 66, 67, 65, 66, 67, 65, 66, 67, 65, 66, 67, 65, 66, 67]
    assert kept.read(0, 3) == [65, 66, 67]
    assert port.read_byte() == 3
}

test "a list of lists written out" {
    let three: list[u8, 3] = [65, 66, 67]
    assert found(three, [[1], [65, 66, 67]]) == 1
}
"#;

    /// `[]` beside a list in an `assert` (decision 89.3): taken in either
    /// order, with `==` and `!=`, for lists of int, str and an enum, and a
    /// failed one shows `[]` as `zeno test` does. The other side is made
    /// by a function, so with no collector both are given back.
    #[test]
    fn an_empty_list_is_compared_in_an_assert() {
        same_every_way(
            "empty",
            "enum Key {\n    up\n    down\n    select\n}\n\
             function keys(any: bool) -> list[Key] {\n    if any {\n        return [Key.up, Key.select]\n    }\n    return []\n}\n\
             function ints(any: bool) -> list[int] {\n    if any {\n        return [1, 2]\n    }\n    return []\n}\n\
             function names(any: bool) -> list[str] {\n    if any {\n        return [\"a\"]\n    }\n    return []\n}\n\
             test \"held\" {\n    assert keys(false) == []\n    assert [] == ints(false)\n    assert names(true) != []\n    \
             assert [] != keys(true)\n    assert ints(false) == [] and [] == names(false)\n}\n\
             test \"keys\" {\n    assert [] == keys(true)\n}\n\
             test \"ints\" {\n    assert ints(true) == []\n}\n\
             test \"names\" {\n    assert [] == names(true)\n}\n\
             test \"not\" {\n    assert keys(false) != []\n}\n\
             test \"not either\" {\n    assert [] != ints(false)\n}\n",
            EVERY_BUILD,
        );
        let printed = interpreted("enum Key {\n    up\n    select\n}\ntest \"keys\" {\n    assert [] == [Key.up, Key.select]\n}\n");
        assert!(printed.contains("The left of `==` is [], and the right is [up, select]"), "{printed}");
    }

    /// Tables (decision 83): read where they are kept, a field, a
    /// parameter, a result, a `let`, given to a built-in, to a packed
    /// class and to a bus of the bench, in every build. With no collector
    /// nothing is freed that the program did not take, and every block is
    /// given back.
    #[test]
    fn a_table_is_read_in_every_build() {
        same_every_way(
            "tables",
            "from board import spi, pin\nimport bench\n\
             const glyphs: table[u8] = [0x3E, 0x51, 0x49, 0x45, 0x3E, 0x00, 0x42, 0x7F]\n\
             const wide: table[int] = [-5, 1 << 40, 7]\nconst gains: table[float] = [0.5, 1.5]\n\
             const small: table[f32] = [0.1]\nconst flags: table[bool] = [true, false]\nconst big: table[u64] = [18446744073709551615]\n\
             const nothing: table[u8] = []\n\
             class Font {\n    columns: table[u8]\n    wide: int\n}\n\
             packed class Head high first {\n    a: u8\n    b: u16\n}\n\
             function column(font: Font, at: int) -> int {\n    return font.columns[at * font.wide]\n}\n\
             function pick() -> table[u8] {\n    return glyphs\n}\n\
             var seen = 0\n\
             function device(sent: list[u8], first: bool) -> list[u8] {\n    seen += len(sent)\n    var back = sent.slice(0)\n    back[0] = 99\n    return back\n}\n\
             test \"read\" {\n    let font = Font(columns=glyphs, wide=2)\n    assert column(font, 1) == 0x49\n    \
             let t: table[u8] = pick()\n    assert len(t) == 8 and t[7] == 0x7F and sum(t) == 588\n    \
             assert wide[1] == 1099511627776 and gains[1] == 1.5 and flags[0] and big[0] == 18446744073709551615\n    \
             assert small[0] == f32(0.1) and len(nothing) == 0\n    \
             var mine = glyphs.slice(0)\n    mine[0] = 1\n    assert mine[0] == 1 and glyphs[0] == 0x3E\n    \
             assert glyphs + [1] == [0x3E, 0x51, 0x49, 0x45, 0x3E, 0x00, 0x42, 0x7F, 1]\n    \
             assert 0x42 in glyphs and glyphs.find(0x42) == 6 and max(glyphs) == 0x7F\n}\n\
             test \"given\" {\n    let h = Head.from_bytes(glyphs.slice(0, 3))\n    assert h is not none\n    \
             let g = Head.from_bytes(nothing)\n    assert g is none\n    \
             let bus = spi(0, 1 MHz)\n    let select = pin(5)\n    bench.spi_function(0, 5, device)\n    select.off()\n    \
             assert bus.transfer(glyphs) == [99, 0x51, 0x49, 0x45, 0x3E, 0x00, 0x42, 0x7F]\n    \
             bus.write(glyphs)\n    assert seen == 16 and glyphs[0] == 0x3E\n}\n",
            EVERY_BUILD,
        );
    }

    /// A packed class's `from_bytes` and `set_bytes` take a table where
    /// they take a list (83.6), and nothing is said by the check of the
    /// program they are written into.
    #[test]
    fn a_packed_class_reads_a_table() {
        same_every_way(
            "packed-table",
            "const frame: table[u8] = [0x12, 0x34, 0x56]\n\
             packed class Head high first {\n    a: u8\n    b: u16\n}\n\
             test \"from a table\" {\n    let h = Head.from_bytes(frame)\n    assert h is not none\n    \
             if h is not none {\n        assert h.a == 0x12 and h.b == 0x3456\n        var mine = Head(a=0, b=0)\n        \
             assert mine.set_bytes(frame) and mine.b == 0x3456\n    }\n}\n",
            EVERY_BUILD,
        );
    }

    const HELD: &str = "owned class Held is Resource {\n    name: str\n\n    function release(self) {\n        \
                        print(\"released\", self.name)\n    }\n}\n";

    #[test]
    fn a_test_that_uses_a_piece_of_the_runtime_is_built() {
        // A piece of the runtime (`PIECES`, decision 56.19) is written
        // only for a program that uses it; a test build takes it as a
        // build of the program does, through C and through LLVM. One
        // file for each piece.
        let folder = std::env::temp_dir().join(format!("zeno-test-build-pieces-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("empty")).expect("a temporary folder");
        let at = folder.to_string_lossy().replace('\\', "/");
        for (piece, _) in emit_c::PIECES {
            let test = match *piece {
                "ZENO_RANGE_LIST" => "test \"in a range\" {\n    assert 3 in range(5)\n}\n".to_string(),
                "ZENO_FILES_LIST" => format!("import files\ntest \"listed\" {{\n    assert len(files.list(\"{at}/empty\")) == 0\n}}\n"),
                "ZENO_FILES_MAKE_FOLDER" => format!("import files\ntest \"made\" {{\n    files.make_folder(\"{at}/made/deeper\")\n}}\n"),
                "ZENO_FILES_PIECES" => format!(
                    "import files\ntest \"in pieces\" {{\n    if true {{\n        let out = files.write_to(\"{at}/pieces.txt\")\n        \
                     out.write(\"one\\n\")\n    }}\n    let source = files.read_from(\"{at}/pieces.txt\")\n    \
                     assert source.read_line() == \"one\"\n}}\n"
                ),
                "ZENO_WALL" => "import date\ntest \"today\" {\n    let now = date.now()\n    assert now is none or now.real()\n}\n".to_string(),
                "ZENO_WHOLE_CLOCK" => "import tasks\nfunction done() {\n}\ntest \"a task\" {\n    tasks.after(0 ms, done)\n    tasks.run()\n}\n".to_string(),
                "ZENO_BENCH" => "import bench\nimport time\ntest \"on a bench\" {\n    bench.advance(2 ms)\n    time.sleep(1 ms)\n    \
                                 assert time.now() == 3 ms\n}\n".to_string(),
                "ZENO_STORAGE_PIECE" => "from board import storage\ntest \"kept\" {\n    let memory = storage(4)\n    \
                                         memory.write(1, [7])\n    assert memory.read(0, 2) == [255, 7]\n}\n".to_string(),
                "ZENO_I2C_PIECE" => "from board import i2c\nimport bench\ntest \"a device\" {\n    let bus = i2c(0, 100 kHz)\n    \
                                     bench.i2c_device(0, 0x48, [1, 2, 3])\n    let got = bus.write_read(0x48, [1], 2)\n    \
                                     assert got is not none\n    if got is not none {\n        assert got == [2, 3]\n    }\n    \
                                     assert bus.read(0x49, 1) is none\n}\n".to_string(),
                "ZENO_SERIAL_ENDED" => "from board import serial\ntest \"no line\" {\n    let port = serial(0, 9600 baud)\n    \
                                        let over = port.ended()\n    assert over or not over\n}\n".to_string(),
                "ZENO_SPI_PIECE" => "from board import spi\ntest \"no device\" {\n    let bus = spi(0, 1 MHz, mode = 1)\n    \
                                     assert bus.transfer([1, 2]) == [255, 255]\n    assert len(bus.read(3)) == 3\n}\n".to_string(),
                "ZENO_BENCH_RISES" => "from board import spi, pin\nimport bench\nvar firsts = 0\n\
                                       function device(sent: list[u8], first: bool) -> list[u8] {\n    if first {\n        firsts += 1\n    }\n    \
                                       return [u8(firsts)]\n}\ntest \"a device\" {\n    let bus = spi(0, 1 MHz)\n    let select = pin(5)\n    \
                                       bench.spi_function(0, 5, device)\n    select.off()\n    assert bus.read(1) == [1]\n    \
                                       assert bus.read(1) == [1]\n    select.on()\n    select.off()\n    assert bus.read(1) == [2]\n}\n".to_string(),
                "ZENO_MAYBE_BYTES_EQ" => "function maybe(give: bool) -> list[u8] or none {\n    if give {\n        return [1, 2]\n    }\n    \
                                          return none\n}\ntest \"compared\" {\n    assert maybe(true) == [1, 2]\n    \
                                          assert maybe(false) != [1, 2]\n}\n".to_string(),
                "ZENO_BYTES_FROM" => "test \"written out\" {\n    let xs: list[u8] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39]\n    \
                                      assert len(xs) == 40 and xs[39] == 39 and sum(xs) == 780\n}\n".to_string(),
                "ZENO_LIST_FROM" => "test \"written out\" {\n    let xs = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39]\n    \
                                     assert len(xs) == 40 and xs[39] == 39 and sum(xs) == 780\n}\n".to_string(),
                "ZENO_STR_BYTES" => "test \"as bytes\" {\n    assert \"°C\".bytes() == [0xC2, 0xB0, 0x43]\n}\n".to_string(),
                "ZENO_STR_FROM_BYTES" => "test \"from bytes\" {\n    assert str.from_bytes([0xC2, 0xB0, 0x43]) == \"°C\"\n    \
                                          assert str.from_bytes([0xFF]) is none\n}\n".to_string(),
                "ZENO_BENCH_SERIAL" => "from board import serial\nimport bench\nfunction back(sent: list[u8]) -> list[u8] {\n    \
                                        return sent.slice(0)\n}\ntest \"an answer\" {\n    let port = serial(1, 9600 baud)\n    \
                                        bench.serial_function(1, back)\n    port.write(\"ok\")\n    assert port.has_byte()\n    \
                                        assert port.read_byte() == u8(111)\n}\n".to_string(),
                "ZENO_WATCHDOG_PIECE" => "from board import watchdog\ntest \"fed\" {\n    let dog = watchdog(10 s)\n    dog.feed()\n    \
                                         assert str(dog) == \"Watchdog(10000 ms)\"\n}\n".to_string(),
                "ZENO_ENCODER_PIECE" => "from board import encoder, input_pin, pin, pull_up\nimport bench\ntest \"a click\" {\n    \
                                        let knob = encoder(input_pin(32, pull_up), input_pin(33, pull_up))\n    \
                                        bench.low(32)\n    bench.low(33)\n    bench.high(32)\n    bench.high(33)\n    \
                                        assert knob.steps() == 4\n    assert knob.steps() == 0\n    \
                                        assert str(knob) == \"Encoder(32, 33)\"\n}\n".to_string(),
                "ZENO_RESTART_PIECE" => "from board import restart\ntest \"not reached\" {\n    if 1 > 2 {\n        restart()\n    }\n}\n"
                    .to_string(),
                "ZENO_LIST_PUT" => "test \"put\" {\n    var xs = [1, 2, 3, 4]\n    xs.put(1, [8, 9])\n    assert xs == [1, 8, 9, 4]\n    \
                                    xs.put(0, xs.slice(2, 4))\n    assert xs == [9, 4, 9, 4]\n}\n".to_string(),
                "ZENO_BYTES_PUT" => "test \"put\" {\n    var xs: list[u8] = [1, 2, 3, 4]\n    xs.put(2, [255])\n    \
                                     assert xs == [1, 2, 255, 4]\n    xs.put(4, [])\n    assert xs == [1, 2, 255, 4]\n}\n".to_string(),
                "ZENO_LIST_SWAP" => "test \"swap\" {\n    var xs = [\"a\", \"b\", \"c\"]\n    xs.swap(0, 2)\n    assert xs == [\"c\", \"b\", \"a\"]\n}\n".to_string(),
                "ZENO_BYTES_SWAP" => "test \"swap\" {\n    var xs: list[u8] = [1, 2, 3]\n    xs.swap(1, 2)\n    assert xs == [1, 3, 2]\n}\n".to_string(),
                "ZENO_INT_BASE" => "test \"a base\" {\n    assert int(\"ff\", base = 16) == 255\n    assert int(\"-0b101\", base = 2) == -5\n    \
                                    assert raises ValueError {\n        let n = int(\"fg\", base = 16)\n    }\n}\n".to_string(),
                "ZENO_LIST_CUT" => "test \"cut\" {\n    var xs = [1, 2, 3, 4]\n    assert xs.cut(1, 3) == [2, 3]\n    assert xs == [1, 4]\n    \
                                    assert xs.cut(2) == []\n    assert xs.cut(0) == [1, 4] and xs == []\n}\n".to_string(),
                "ZENO_BYTES_CUT" => "test \"cut\" {\n    var xs: list[u8] = [1, 2, 3, 4]\n    assert xs.cut(0, 2) == [1, 2]\n    \
                                     assert xs == [3, 4]\n}\n".to_string(),
                "ZENO_JSON_READ" => "import json\nclass W {\n    on: bool or none\n    n: int = 2\n}\ntest \"read\" {\n    \
                                     let w = json.parse(\"{\\\"on\\\": true}\", W)\n    assert w.n == 2 and w.on is not none\n    \
                                     assert raises ValueError {\n        let v = json.parse(\"{\\\"n\\\": \\\"x\\\"}\", W)\n    }\n}\n".to_string(),
                "ZENO_JSON_WRITE" => "import json\nclass P {\n    x: int\n    name: str = \"a\"\n}\ntest \"write\" {\n    \
                                      assert json.write(P(1)) == \"{\\\"x\\\":1,\\\"name\\\":\\\"a\\\"}\"\n    \
                                      assert json.write([1.5, 2.0]) == \"[1.5,2.0]\"\n}\n".to_string(),
                "ZENO_MEMORY_READINGS" => "import memory\ntest \"the pool\" {\n    let size = memory.pool_size()\n    \
                                           assert size is none or size > 0\n    let taken = memory.pool_taken()\n    \
                                           assert taken is none or taken >= 0\n}\n".to_string(),
                "ZENO_STACK_PIECE" => "import memory\ntest \"no stack on a computer\" {\n    assert memory.stack_most() is none\n    \
                                       assert memory.stack_size() is none\n}\n".to_string(),
                "ZENO_BYTES_REPEATED" => "test \"repeat bytes\" {\n    let xs: list[u8] = [7] * 3\n    let ys: list[u8] = [1, 2] * 3\n    \
                                          assert xs == [7, 7, 7] and ys == [1, 2, 1, 2, 1, 2]\n}\n".to_string(),
                "ZENO_LIST_REPEATED" => "test \"repeat\" {\n    let xs = [1.5, 2.5] * 2\n    assert xs == [1.5, 2.5, 1.5, 2.5]\n    \
                                         assert [3] * 0 == []\n}\n".to_string(),
                "ZENO_BYTES_EXTEND" => "test \"extend bytes\" {\n    var xs: list[u8] = [1]\n    let ys: list[u8] = [2, 3]\n    \
                                        xs.extend(ys)\n    xs.extend(xs)\n    assert xs == [1, 2, 3, 1, 2, 3]\n}\n".to_string(),
                "ZENO_LIST_EXTEND" => "test \"extend\" {\n    var xs = [1]\n    let ys = [2, 3]\n    xs.extend(ys)\n    \
                                       assert xs == [1, 2, 3]\n}\n".to_string(),
                "ZENO_BYTES_LEND" => "test \"a part lent\" {\n    var xs: list[u8] = [1, 2, 3, 4]\n    xs.put(0, xs.slice(2))\n    \
                                      xs.extend(xs.slice(1, 3))\n    assert xs == [3, 4, 3, 4, 4, 3]\n}\n".to_string(),
                "ZENO_LIST_LEND" => "test \"a part lent\" {\n    var xs = [1, 2, 3, 4]\n    xs.put(1, xs.slice(0, 2))\n    \
                                     assert xs == [1, 1, 2, 4]\n}\n".to_string(),
                "ZENO_EXPONENT" => "test \"a power of ten\" {\n    let x = 12.5\n    assert f\"{x:.5e}\" == \"1.25000e+01\"\n    \
                                    assert f\"{2.5:.0E}\" == \"2E+00\" and f\"{-1.5 V:.1e}\" == \"-1.5e+00 V\"\n    \
                                    assert f\"{5e-324:.2e}\" == \"4.94e-324\" and f\"{9.9996:.3e}\" == \"1.000e+01\"\n}\n".to_string(),
                "ZENO_ISQRT" => "import math\ntest \"a whole root\" {\n    assert math.isqrt(0) == 0 and math.isqrt(99) == 9 and math.isqrt(100) == 10\n    \
                                 assert math.isqrt(9223372036854775807) == 3037000499\n}\n".to_string(),
                "ZENO_SQRTF" => "import math\ntest \"a root in 32 bits\" {\n    let x: f32 = 2.0\n    let r: f32 = 1.4142135\n    \
                                 assert f32(math.sqrt(x)) == r and f32(math.sqrt(x * x)) == x\n}\n".to_string(),
                "ZENO_PLUS" => "test \"a sign\" {\n    let n = 42\n    assert f\"{n:+05}\" == \"+0042\" and f\"{-n:+x}\" == \"-2a\"\n    \
                                assert f\"{12.5:+.1f}\" == \"+12.5\" and f\"{0.5:+8.2f}\" == \"   +0.50\"\n}\n".to_string(),
                // Built with the traps (`compiled`): every check below is
                // one the build leaves out, kept as a trap that does not fire.
                "ZENO_NEVER" => "test \"checks left out\" {\n    let a: u8 = 200\n    let b: u16 = 60000\n    \
                                 let xs: list[u32, 4] = [1, 2, 3, 4]\n    let bs: list[u8, 2] = [5, 6]\n    var total = 0\n    \
                                 for i in range(0, 4) {\n        total += xs[i] * a + b - bs[1]\n    }\n    assert total == 241976\n    \
                                 assert u32.wrap(a << 4) == 3200 and -a == -200 and u8(a >> 1) == 100 and b >> 3 == 7500\n}\n"
                    .to_string(),
                "ZENO_SMALL" | "ZENO_SMALL_I16" => "test \"at two bytes\" {\n    var xs: list[i16] = [-32768, 2]\n    xs.append(32767)\n    \
                                                    assert xs == [-32768, 2, 32767] and sum(xs) == 1\n    \
                                                    assert xs + [3] == [-32768, 2, 32767, 3]\n}\n".to_string(),
                "ZENO_SMALL_I8" => "test \"at one byte\" {\n    var xs: list[i8] = [-128, 127]\n    xs.insert(1, -1)\n    \
                                    assert xs == [-128, -1, 127] and min(xs) == -128\n}\n".to_string(),
                "ZENO_SMALL_U16" => "test \"at two bytes\" {\n    var xs: list[u16] = [65535, 0]\n    xs.sort()\n    \
                                     assert xs == [0, 65535] and xs.find(65535) == 1\n}\n".to_string(),
                "ZENO_SMALL_U32" => "test \"at four bytes\" {\n    let xs: list[u32] = [4294967295, 1]\n    \
                                     assert sum(xs) == 4294967296 and xs[0] == 4294967295\n}\n".to_string(),
                "ZENO_SMALL_I32" => "test \"at four bytes\" {\n    var xs: list[i32] = [-2147483648, 2147483647]\n    \
                                     assert xs.pop() == 2147483647 and xs == [-2147483648]\n}\n".to_string(),
                "ZENO_SMALL_F32" => "test \"at four bytes\" {\n    var xs: list[f32] = [1.5, -0.25]\n    xs.append(f32(2.0))\n    \
                                     assert xs == [1.5, -0.25, 2.0] and str(xs) == \"[1.5, -0.25, 2.0]\"\n}\n".to_string(),
                "ZENO_SMALL_BOOL" => "test \"at one byte\" {\n    var xs: list[bool] = [true, false]\n    xs.append(true)\n    \
                                      assert xs == [true, false, true] and str(xs) == \"[true, false, true]\" and not xs[1]\n}\n".to_string(),
                "ZENO_INT_READ" => "test \"read\" {\n    assert int.read(\" 42 \") == 42 and int.read(\"4x\") is none\n    \
                                    assert int.read(\"ff\", base = 16) == 255 and int.read(\"2\", base = 2) is none\n}\n".to_string(),
                "ZENO_FLOAT_BITS" => "test \"bits\" {\n    assert f32.bits(f32(1.0)) == 0x3f800000 and f32.from_bits(0x40200000) == 2.5\n    \
                                      assert float.bits(-0.0) == 0x8000000000000000 and float.from_bits(0x3fe0000000000000) == 0.5\n}\n".to_string(),
                "ZENO_FLOAT_READ" => "test \"read\" {\n    assert float.read(\"2.5\") == 2.5 and float.read(\"\") is none\n}\n".to_string(),
                // An object that may hold another is shown and compared
                // with the way it has come noted (STDLIB-14). A ring cannot
                // be made with one owner, so this is a chain.
                "ZENO_PATH" => "class Node {\n    name: str\n    next: Node or none = none\n}\ntest \"a chain\" {\n    \
                                let m = Node(\"b\", Node(\"c\"))\n    \
                                assert str(m) == \"Node(name=\\\"b\\\", next=Node(name=\\\"c\\\", next=none))\"\n    \
                                assert m == Node(\"b\", Node(\"c\")) and m != Node(\"b\")\n}\n".to_string(),
                _ => panic!("no test here uses the piece `{piece}`: add one"),
            };
            same_every_way(&format!("piece-{piece}"), &test, EVERY_BUILD);
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_failed_assert_releases_what_the_test_owns() {
        // A failed `assert` leaves the test as `return` would: through
        // every `try`, releasing what the test owns, innermost first
        // (decision 59.1). So does an error the test raises.
        let source = format!(
            "{HELD}{}",
            "print(\"the top of the file\")\n\
             test \"failed\" {\n    let mine = Held(\"the test's\")\n    if true {\n        let deeper = Held(\"deeper\")\n        \
             assert 1 + 1 == 3, \"arithmetic\"\n    }\n    print(\"never\")\n}\n\
             test \"passing\" {\n    let mine = Held(\"passing\")\n    assert len(mine.name) > 0\n}\n\
             test \"in a try\" {\n    let outer = Held(\"outer\")\n    try {\n        let inner = Held(\"inner\")\n        \
             if len(inner.name) == 0 {\n            raise ValueError(\"never raised\")\n        }\n        \
             assert false, \"in the try\"\n    } except Error as e {\n        print(\"not caught\")\n    }\n}\n\
             test \"raised\" {\n    let mine = Held(\"raised through\")\n    raise ValueError(\"from the test\")\n}\n"
        );
        same_every_way("resources", &source, EVERY_BUILD);
    }

    #[test]
    fn the_top_of_the_file_ends_after_its_last_test() {
        // A resource at the top of the file is released after the last
        // test, last made first (rulings of decision 59.1): the tests see
        // it, and nothing is left.
        let source = format!(
            "{HELD}{}",
            "let first = Held(\"first\")\nprint(\"the top of the file\")\nlet last = Held(\"last\")\n\
             test \"sees it\" {\n    assert len(last.name) == 4\n    print(\"in the test\")\n}\n\
             test \"fails\" {\n    let mine = Held(\"the test's\")\n    assert len(first.name) == 0\n}\n"
        );
        same_every_way("top-resource", &source, EVERY_BUILD);
    }

    #[test]
    fn a_failed_assert_is_caught_by_no_except() {
        // An ordinary build: a firmware build refuses a `try` that
        // nothing in it can raise into, as it refuses it in a program.
        same_every_way(
            "not-caught",
            "test \"not caught\" {\n    try {\n        assert 1 == 2\n    } except Error {\n        print(\"caught\")\n    }\n}\n\
             test \"after\" {\n    assert true\n}\n",
            &[Build::Ordinary],
        );
    }

    #[test]
    fn a_failed_assert_frees_what_the_test_owns() {
        // Lists made in the test, given to a loop and held in a block,
        // when an `assert` leaves the test half way.
        same_every_way(
            "owned",
            "let kept = [[1], [2, 3]]\n\
             function make(n: int) -> list[int] {\n    var out: list[int] = []\n    for i in range(n) {\n        out.append(i)\n    }\n    \
             return out\n}\n\
             test \"in a loop\" {\n    let made = make(3)\n    for item in kept {\n        let copy = make(len(item))\n        \
             assert len(copy) == 1, f\"made {copy} beside {made}\"\n    }\n}\n\
             test \"in a raises\" {\n    let first = make(2)\n    assert raises IndexError {\n        let inner = make(1)\n        \
             print(inner[0])\n    }\n    assert first == [0], \"first\"\n}\n\
             test \"passes\" {\n    let made = make(2)\n    assert made == [0, 1]\n    assert kept[1] == [2, 3]\n}\n",
            &[Build::Ordinary, Build::NoCollector],
        );
    }

    #[test]
    fn several_values_in_a_test() {
        // Where item 10 meets 13: several values received, swapped and
        // raised past in a test, with a list among them (decision 57).
        same_every_way(
            "several",
            r#"function divide(a: int, b: int) -> (int, int) raises ValueError {
    if b == 0 {
        raise ValueError("no number divides by 0")
    }
    return a // b, a % b
}

function names() -> (str, list[int]) {
    return "seven", [7, 2]
}

test "seven by two" {
    let q, r = divide(7, 2)
    assert q == 3, f"seven by two gave {q} and {r}"
    assert r == 1
}

test "a name and a list" {
    let name, xs = names()
    assert name == "seven" and len(xs) == 2, f"{name} {xs}"
}

test "by zero" {
    assert raises ValueError {
        let q, r = divide(7, 0)
        print(q, r)
    }
}

test "fails with a message" {
    var low, high = divide(9, 4)
    low, high = high, low
    assert low == 2, f"after the swap low is {low} and high is {high}"
}

test "raises the wrong kind" {
    assert raises KeyError {
        let q, r = divide(1, 0)
    }
}
"#,
            EVERY_BUILD,
        );
    }

    #[test]
    fn a_report_that_does_not_fit_is_left_out_and_counted() {
        let mut source = format!("let long = \"{}\"\n", "x".repeat(300));
        for n in 0..40 {
            source += &format!("test \"number {n}\" {{\n    assert long == \"y\", \"failure {n}\"\n}}\n");
        }
        let Some((printed, _, status)) = compiled("room", &source, Build::Ordinary, false) else {
            return;
        };
        assert_eq!(status, 1);
        let shown = printed.matches("\nFAILED: ").count();
        assert!(shown > 5 && shown < 40, "{shown} reports were shown");
        assert!(
            printed.contains(&format!(
                "\n{} more failures did not fit in the room a test build keeps for them. `zeno test` shows them all.\n",
                40 - shown
            )),
            "{printed}"
        );
        assert!(printed.ends_with("\n40 tests: 0 passed, 40 failed.\n"));
    }

    #[test]
    fn the_tests_of_the_first_file_become_functions_at_its_end() {
        let program = parser::parse(
            lexer::lex("test \"a\" {\n    assert true\n}\nlet x = 1\ntest \"b c\" {\n    assert x == 1\n}\n").unwrap(),
        )
        .unwrap();
        let (made, tests) = with_tests(program.clone(), None).unwrap();
        assert_eq!(tests, [("test 1".to_string(), "a".to_string()), ("test 2".to_string(), "b c".to_string())]);
        let kinds: Vec<String> = made
            .statements
            .iter()
            .map(|statement| match &statement.kind {
                StmtKind::Function(function) => format!("{} raises {:?}", function.name, function.raises),
                StmtKind::Let { name, .. } => format!("let {name}"),
                _ => "other".to_string(),
            })
            .collect();
        // After everything else, so that a test sees every variable.
        assert_eq!(kinds, ["let x", "test 1 raises [\"Error\"]", "test 2 raises [\"Error\"]"]);
        // `--only` keeps the tests that have the text in their name.
        let (_, tests) = with_tests(program, Some("b")).unwrap();
        assert_eq!(tests, [("test 1".to_string(), "b c".to_string())]);
    }

    #[test]
    fn an_assert_in_a_function_of_a_test_is_refused() {
        let refused = |source: &str| {
            let program = parser::parse(lexer::lex(source).unwrap()).unwrap();
            with_tests(program, None).map(|_| ()).map_err(|error| (error.message, error.span.line))
        };
        let message = "under `zeno test --build` an `assert` stands in the test itself, and not in a function written \
                       inside it. Let the function give back what it found, and `assert` that in the test"
            .to_string();
        assert_eq!(
            refused("test \"f\" {\n    let check = function(n: int) -> bool {\n        assert n > 0\n        return true\n    }\n}\n"),
            Err((message.clone(), 3))
        );
        assert_eq!(
            refused("test \"g\" {\n    function inner() {\n        assert raises ValueError {\n        }\n    }\n    inner()\n}\n"),
            Err((message, 3))
        );
        // In the test itself, at any depth of blocks, it is the test's.
        assert_eq!(refused("test \"h\" {\n    if true {\n        for i in range(2) {\n            assert i < 2\n        }\n    }\n}\n"), Ok(()));
    }

    #[test]
    fn text_is_written_into_c_as_it_is() {
        assert_eq!(c_text("a \"b\" \\ c\td??=\n"), "\"a \\\"b\\\" \\\\ c\\td\\?\\?=\\n\"\n    \"\"");
        assert_eq!(c_text("é"), "\"\\303\\251\"");
    }
}

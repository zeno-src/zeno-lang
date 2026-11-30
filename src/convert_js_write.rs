//! Writing a file of JavaScript as Zeno (docs/plan-convert-js.md).
//!
//! This is the first part of the converter for JavaScript. The file is
//! read and cut into its pieces (`convert_js.rs`), and in this version
//! every piece is kept: the whole file goes into one `inline node` block,
//! which the Zeno runs where the file began. That keeps the one promise
//! of `zeno convert` (decision 62.1) from the first day: what is written
//! runs, and prints what `node` printed. The parts that follow write the
//! pieces as Zeno one kind at a time, in the order of the plan.
//!
//! Three things a kept file does are done otherwise in a block, and each
//! is mended or said here:
//!
//! - **`require.main === module`** is false in a block, which is not the
//!   file Node was started with. It is written `true`.
//! - **`process.argv`** in a block is Node's own. A file that reads it is
//!   put inside a function that the Zeno calls with the program's words.
//! - **What is left waiting** (a timer, a promise) does not run once the
//!   Zeno program has ended, and `process.exit` stops Node and not the
//!   program. The report says so, as a warning.
//!
//! A module of the newer kind, with `import` and `export`, cannot be held
//! by a block, which reads `require` and `exports` only. The Zeno then
//! runs the file itself with `node.module`, and the file stays beside it.

use crate::convert::{Converted, Note, Report};
use crate::convert_js::{label, lex, pieces, read, Lexed, Tok, T};

/// What a kept file does that a block does otherwise, from its tokens.
fn warnings_of(lexed: &Lexed) -> Vec<String> {
    let names: Vec<&str> = all_tokens(&lexed.toks).into_iter().filter_map(|tok| if let T::Name(word) = &tok.kind { Some(word.as_str()) } else { None }).collect();
    let has = |word: &str| names.contains(&word);
    let mut out = Vec::new();
    let waits: Vec<&str> = ["setTimeout", "setInterval", "setImmediate", "then", "await", "async", "Promise"].into_iter().filter(|word| has(word)).collect();
    if !waits.is_empty() {
        out.push(format!(
            "the JavaScript has `{}`. Node stops when the Zeno program ends, so a timer or a promise that is still waiting then does not run.",
            waits.join("`, `")
        ));
    }
    if has("exit") || has("exitCode") {
        out.push("the JavaScript uses `process.exit` or `process.exitCode`. In a block they stop Node and not the program: Zeno says that Node stopped, and ends with 1.".to_string());
    }
    out
}

/// Every token of the file, the ones inside `${ }` too.
fn all_tokens(toks: &[Tok]) -> Vec<&Tok> {
    let mut out = Vec::new();
    for tok in toks {
        out.push(tok);
        if let T::Template(parts) = &tok.kind {
            for part in parts {
                if let crate::convert_js::Part::Code(inner) = part {
                    out.extend(all_tokens(inner));
                }
            }
        }
    }
    out
}

/// The places of `require.main === module` (or `==`, either way round):
/// in a block, which is not the file Node started with, it is false.
fn main_guards(toks: &[&Tok]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let is_require_main = |at: usize| toks.get(at).is_some_and(|tok| tok.is_word("require")) && toks.get(at + 1).is_some_and(|tok| tok.is_op(".")) && toks.get(at + 2).is_some_and(|tok| tok.is_word("main"));
    let is_equal = |at: usize| toks.get(at).is_some_and(|tok| tok.is_op("===") || tok.is_op("=="));
    // The test is written `true` only when it stands alone: nothing
    // next to it binds closer than `===` does. In `other.require.main
    // === module`, `x + require.main === module` or `require.main ===
    // module + ""` the comparison is of something else.
    let looser = |tok: &Tok| ["(", "[", "{", "}", ";", ",", "&&", "||", "??", "?", ":", "=", ")", "]"].iter().any(|op| tok.is_op(op));
    // A line ends the statement before a name, a number or a text.
    let a_new_statement = |tok: &Tok| tok.newline_before && match &tok.kind {
        T::Name(word) => word != "in" && word != "instanceof",
        T::Number(_) | T::Str(_) => true,
        _ => false,
    };
    // A word such as `typeof` goes on past the line end.
    let goes_on = ["typeof", "void", "delete", "await", "yield", "new", "in", "instanceof", "of", "throw", "case", "extends"];
    let after_a_statement = |tok: &Tok| match &tok.kind {
        T::Name(word) => !goes_on.contains(&word.as_str()),
        T::Number(_) | T::Str(_) => true,
        _ => tok.is_op(")") || tok.is_op("]"),
    };
    let alone = |at: usize| {
        at == 0 || {
            let before = toks[at - 1];
            (looser(before) && !before.is_op(")") && !before.is_op("]")) || before.is_word("return") || (toks[at].newline_before && after_a_statement(before))
        }
    };
    let ends = |at: usize| toks.get(at).is_none_or(|tok| (looser(tok) && !tok.is_op("(") && !tok.is_op("[") && !tok.is_op("{") && !tok.is_op("=")) || a_new_statement(tok));
    let mut i = 0;
    while i < toks.len() {
        if !alone(i) {
            i += 1;
        } else if is_require_main(i) && is_equal(i + 3) && toks.get(i + 4).is_some_and(|tok| tok.is_word("module")) && ends(i + 5) {
            out.push((toks[i].from, toks[i + 4].to));
            i += 5;
        } else if toks[i].is_word("module") && is_equal(i + 1) && is_require_main(i + 2) && ends(i + 5) {
            out.push((toks[i].from, toks[i + 4].to));
            i += 5;
        } else {
            i += 1;
        }
    }
    out
}

/// The source with each `require.main === module` written `true`.
fn without_main_guards(source: &str, lexed: &Lexed) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (from, to) in main_guards(&all_tokens(&lexed.toks)) {
        out.push_str(&source[at..from]);
        out.push_str("true /* convert: this was `require.main === module` */");
        at = to;
    }
    out.push_str(&source[at..]);
    out
}

/// A name for the block that the file does not use.
fn block_name(lexed: &Lexed) -> String {
    let toks = all_tokens(&lexed.toks);
    let used = |name: &str| toks.iter().any(|tok| tok.is_word(name));
    ["js", "kept", "node_part", "kept_node_part"].into_iter().find(|name| !used(name)).unwrap_or("kept_as_javascript").to_string()
}

/// The file's name as the Zeno writes it between quotes.
fn quoted_name(file: &str) -> String {
    file.chars().filter(|c| !matches!(c, '"' | '\\' | '{' | '}')).collect()
}

/// Whether the file begins with texts alone on their lines, one of them
/// `"use strict"`: JavaScript reads such a file as strict.
fn is_strict(source: &str, lexed: &Lexed) -> bool {
    let toks = all_tokens(&lexed.toks);
    let mut at = 0;
    while let Some(tok) = toks.get(at) {
        if !matches!(tok.kind, T::Str(..)) {
            return false;
        }
        let next = toks.get(at + 1);
        let ends = match next {
            None => true,
            // A new line ends the text only where what follows cannot
            // go on with it: `"use strict"` then `+ x` is one sum.
            Some(next) => {
                next.is_op(";")
                    || (next.newline_before
                        && match &next.kind {
                            T::Name(..) => !next.is_word("in") && !next.is_word("instanceof"),
                            T::Number(..) | T::Str(..) => true,
                            _ => ["++", "--", "{", "!", "~"].iter().any(|op| next.is_op(op)),
                        })
            }
        };
        if !ends {
            return false;
        }
        if matches!(&source[tok.from..tok.to], "\"use strict\"" | "'use strict'") {
            return true;
        }
        at += if next.is_some_and(|next| next.is_op(";")) { 2 } else { 1 };
    }
    false
}

/// Whether the file reads the words it is given.
fn reads_arguments(toks: &[&Tok]) -> bool {
    toks.windows(3).any(|three| three[0].is_word("process") && three[1].is_op(".") && three[2].is_word("argv"))
}

/// Whether the file is a module of the newer kind: an `import` or an
/// `export` begins one of its pieces, or it reads `import.meta`.
fn is_module(lexed: &Lexed) -> bool {
    let toks = all_tokens(&lexed.toks);
    // `thing.import.meta` is a field, and not `import.meta`.
    let meta = (0..toks.len()).any(|at| {
        toks[at].is_word("import")
            && toks.get(at + 1).is_some_and(|tok| tok.is_op("."))
            && toks.get(at + 2).is_some_and(|tok| tok.is_word("meta"))
            && !(at > 0 && (toks[at - 1].is_op(".") || toks[at - 1].is_op("?.")))
    });
    meta || pieces(lexed).iter().any(|piece| {
        let first = &lexed.toks[piece.from];
        let next = lexed.toks.get(piece.from + 1);
        first.is_word("export") || (first.is_word("import") && !next.is_some_and(|next| next.is_op("(") || next.is_op(".")))
    })
}

/// The whole file kept, in one block that the Zeno runs where it is.
fn whole(source: &str, file: &str, lexed: Option<&Lexed>, why: String, pieces: usize) -> Converted {
    let warnings = lexed.map(warnings_of).unwrap_or_default();
    let block = lexed.map(block_name).unwrap_or_else(|| "js".to_string());
    let text = match lexed {
        Some(lexed) => without_main_guards(source, lexed),
        None => source.to_string(),
    };
    let arguments = lexed.is_some_and(|lexed| reads_arguments(&all_tokens(&lexed.toks)));
    // The name the function is given the words by: one the file does
    // not use, so that it is not declared twice.
    let words = lexed.map_or("convert_words".to_string(), |lexed| {
        let toks = all_tokens(&lexed.toks);
        (0..).map(|n| if n == 0 { "convert_words".to_string() } else { format!("convert_words_{n}") }).find(|name| !toks.iter().any(|tok| tok.is_word(name))).unwrap()
    });
    let mut lines = vec!["import node".to_string()];
    if arguments {
        lines.push("import program".to_string());
    }
    lines.push(String::new());
    lines.push(format!("let {block} = inline node {{"));
    if arguments {
        // The file is the body of a function, so that it runs when it
        // is given the program's words, and not when the block starts.
        // Its lines are not put further in: a text between back quotes
        // keeps every space it has.
        lines.push(format!("    exports.convert_main = function ({words}) {{"));
        // A file that begins with `"use strict"` is strict all through.
        // Below the line that sets the words it would be only a text,
        // so the function is made strict above that line.
        if lexed.is_some_and(|lexed| is_strict(source, lexed)) {
            lines.push("    \"use strict\";".to_string());
        }
        // The `;` keeps a first line that begins with `(` or `[` its own.
        lines.push(format!("    process.argv = [process.argv[0], \"{}\", ...{words}];", quoted_name(file)));
    }
    // `#!/usr/bin/env node` says how to run the file of JavaScript.
    // It ends at the first line end of any kind, as the lexer reads it.
    let text: &str = match text.strip_prefix("#!") {
        Some(rest) => rest.find(['\n', '\r', '\u{2028}', '\u{2029}']).map_or("", |end| &rest[end..]),
        None => &text,
    };
    let text = text.strip_prefix("\r\n").or_else(|| text.strip_prefix(['\n', '\r', '\u{2028}', '\u{2029}'])).unwrap_or(text);
    for line in text.lines() {
        lines.push(if line.trim().is_empty() { String::new() } else { format!("    {line}") });
    }
    if arguments {
        lines.push("    }".to_string());
    }
    lines.push("}".to_string());
    let mut noted = Vec::new();
    if arguments {
        lines.push(String::new());
        lines.extend(Note::ScriptPath.lines(&quoted_name(file)).iter().map(|line| format!("# {line}")));
        lines.push(format!("{block}.convert_main(program.arguments())"));
        noted.push((Note::ScriptPath, 1));
    }
    let report = Report { pieces, noted, kept: Vec::new(), whole: Some(why), warnings, language: "JavaScript", runs_file: false };
    Converted { zeno: format!("{}\n", lines.join("\n")), report }
}

/// A module with `import` and `export`, kept whole and run where it is.
fn module_file(file: &str, lexed: Option<&Lexed>, pieces: usize) -> Converted {
    let block = lexed.map_or_else(|| "js".to_string(), block_name);
    let name = quoted_name(file);
    let lines = [
        "import node".to_string(),
        String::new(),
        format!("# convert: `{name}` is run as it is, and must stay beside this file."),
        format!("let {block} = node.module(\"./{name}\")"),
    ];
    let why = "it is a module with `import` and `export`, which an `inline node` block does not read".to_string();
    let mut warnings = lexed.map(warnings_of).unwrap_or_default();
    warnings.push(format!("`{name}` must stay in the folder of the `.zeno` file, which runs it."));
    if lexed.is_some_and(|lexed| reads_arguments(&all_tokens(&lexed.toks))) {
        warnings.push("the module reads `process.argv`, which is Node's own when the Zeno runs it: it is not given the program's words.".to_string());
    }
    let report = Report { pieces, noted: Vec::new(), kept: Vec::new(), whole: Some(why), warnings, language: "JavaScript", runs_file: true };
    Converted { zeno: format!("{}\n", lines.join("\n")), report }
}

/// Write a file of JavaScript as Zeno.
pub fn convert(source: &str, file: &str) -> Converted {
    let lexed = match lex(source) {
        Ok(lexed) => lexed,
        // A `.mjs` file is a module whether it can be read or not.
        Err(_) if file.ends_with(".mjs") => return module_file(file, None, 0),
        Err(keep) => return whole(source, file, None, format!("line {}: {}", keep.line, keep.why), 0),
    };
    let cut = pieces(&lexed);
    if file.ends_with(".mjs") || is_module(&lexed) {
        return module_file(file, Some(&lexed), cut.len());
    }
    if cut.is_empty() {
        return whole(source, file, Some(&lexed), "the file has no statements".to_string(), 0);
    }
    // The parser reads each piece by the rules `pieces` cut it by, from
    // the other side. Where the two do not agree, neither can be trusted
    // with the file.
    for piece in &cut {
        if let Err(keep) = read(&lexed.toks[piece.from..piece.to]) {
            return whole(source, file, Some(&lexed), format!("line {}: {}", keep.line, keep.why), cut.len());
        }
    }
    let what: Vec<String> = cut.iter().take(3).map(|piece| label(&lexed.toks[piece.from..piece.to])).collect();
    let count = if cut.len() == 1 { "its 1 piece".to_string() } else { format!("its {} pieces", cut.len()) };
    let why = format!(
        "this version of `zeno convert` reads JavaScript and cuts it into {count} ({}{}), and writes none of them as Zeno yet",
        what.join(", "),
        if cut.len() > 3 { ", ..." } else { "" }
    );
    whole(source, file, Some(&lexed), why, cut.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_kept_whole_in_a_block_of_node() {
        let converted = convert("const a = 1\nconsole.log(`a is ${a}`)\n", "a.js");
        assert_eq!(converted.zeno, "import node\n\nlet js = inline node {\n    const a = 1\n    console.log(`a is ${a}`)\n}\n");
        let report = converted.report.text("a.js", "a.zeno");
        assert!(report.contains("The whole file is kept as JavaScript, in one `inline node` block"), "{report}");
        assert!(report.contains("its 2 pieces (const `a`, `console.log`)"), "{report}");
    }

    #[test]
    fn the_test_for_the_file_node_started_with_is_written_true() {
        let converted = convert("function main() {}\nif (require.main === module) {\n  main()\n}\n", "a.js");
        assert!(converted.zeno.contains("    if (true /* convert: this was `require.main === module` */) {"), "{}", converted.zeno);
    }

    #[test]
    fn a_file_that_reads_its_words_is_given_them() {
        let converted = convert("#!/usr/bin/env node\nconsole.log(process.argv.slice(2))\n", "args.js");
        assert!(converted.zeno.contains("import program"));
        assert!(converted.zeno.contains("    exports.convert_main = function (convert_words) {\n    process.argv = [process.argv[0], \"args.js\", ...convert_words];\n    console.log(process.argv.slice(2))\n    }\n}"), "{}", converted.zeno);
        assert!(converted.zeno.ends_with("js.convert_main(program.arguments())\n"));
        assert!(!converted.zeno.contains("#!"));
        assert_eq!(converted.report.noted, vec![(Note::ScriptPath, 1)]);
    }

    #[test]
    fn the_first_hash_line_ends_at_every_line_end() {
        for end in ["\r", "\u{2028}", "\u{2029}", "\r\n"] {
            let converted = convert(&format!("#!/usr/bin/env node{end}console.log(\"ok\")\n"), "a.js");
            assert!(converted.zeno.contains("    console.log(\"ok\")"), "{end:?}: {}", converted.zeno);
            assert!(!converted.zeno.contains("#!"), "{end:?}: {}", converted.zeno);
        }
    }

    #[test]
    fn a_test_with_a_closer_operator_beside_it_is_kept() {
        for source in [
            "console.log(require.main === module + \"\")\n",
            "console.log(\"\" + require.main === module)\n",
            "console.log(!require.main === module)\n",
            "console.log(require.main === module * 1)\n",
            "console.log(typeof\nrequire.main === module)\n",
            "async function f() {\n  return await\nrequire.main === module\n}\n",
        ] {
            let converted = convert(source, "a.js");
            assert!(!converted.zeno.contains("true /*"), "{source}: {}", converted.zeno);
        }
        for source in [
            "if (require.main === module) main()\n",
            "const main = require.main === module\nmain && run()\n",
            "run(require.main === module, 1)\n",
            "if (module === require.main && ok) run()\n",
            "function f() {\n  return require.main === module\n}\n",
        ] {
            let converted = convert(source, "a.js");
            assert!(converted.zeno.contains("true /*"), "{source}: {}", converted.zeno);
        }
    }

    #[test]
    fn only_the_bare_test_for_the_file_node_started_with_is_written_true() {
        let converted = convert("const other = { require: { main: module } }\nconsole.log(other.require.main === module)\n", "a.js");
        assert!(converted.zeno.contains("other.require.main === module"), "{}", converted.zeno);
    }

    #[test]
    fn what_the_second_review_found_is_mended() {
        // A field named `import` is not `import.meta`.
        assert!(!convert("const obj = {import: {meta: 1}}\nconsole.log(obj.import.meta)\n", "a.js").report.runs_file);
        // `module.exports` on the right is a field, and is left as it is.
        let converted = convert("console.log(require.main === module.exports)\n", "a.js");
        assert!(converted.zeno.contains("require.main === module.exports"), "{}", converted.zeno);
        let converted = convert("console.log(module === require.main.x)\n", "a.js");
        assert!(converted.zeno.contains("module === require.main.x"), "{}", converted.zeno);
        // The name for the words is never one the file has.
        let converted = convert("const convert_words = 1\nconst convert_words_1 = process.argv\nconsole.log(convert_words_1)\n", "a.js");
        assert!(converted.zeno.contains("function (convert_words_2)"), "{}", converted.zeno);
    }

    #[test]
    fn a_strict_file_that_reads_its_words_stays_strict() {
        let converted = convert("\"use strict\";\nconsole.log(process.argv.slice(2))\n", "a.js");
        assert!(converted.zeno.contains("function (convert_words) {\n    \"use strict\";\n    process.argv"), "{}", converted.zeno);
        let converted = convert("\"use strict\"\n+ \"\";\nconsole.log(process.argv.slice(2))\n", "a.js");
        assert!(!converted.zeno.contains("    \"use strict\";\n    process"), "{}", converted.zeno);
        let converted = convert("\"use strict\"\nconsole.log(process.argv.slice(2))\n", "a.js");
        assert!(converted.zeno.contains("    \"use strict\";\n    process"), "{}", converted.zeno);
        let converted = convert("\"not strict\"\nconsole.log(process.argv.slice(2))\n", "a.js");
        assert!(!converted.zeno.contains("    \"use strict\";"), "{}", converted.zeno);
    }

    #[test]
    fn the_name_of_the_words_is_one_the_file_does_not_use() {
        let converted = convert("const convert_words = process.argv.slice(2)\nconsole.log(convert_words)\n", "a.js");
        assert!(converted.zeno.contains("function (convert_words_1) {"), "{}", converted.zeno);
    }

    #[test]
    fn a_module_that_reads_import_meta_or_cannot_be_read_is_run_where_it_is() {
        assert!(convert("console.log(import.meta.url)\n", "a.js").report.runs_file);
        assert!(convert("export const \\u0061 = 1\n", "a.mjs").report.runs_file);
    }

    #[test]
    fn a_module_with_import_is_run_where_it_is() {
        let converted = convert("import fs from \"node:fs\"\nconsole.log(1)\n", "tool.js");
        assert!(converted.zeno.ends_with("let js = node.module(\"./tool.js\")\n"), "{}", converted.zeno);
        let report = converted.report.text("tool.js", "tool.zeno");
        assert!(report.contains("the Zeno runs it with `node.module`"), "{report}");
        // `import(...)` is a call, and does not make a module.
        assert!(convert("import(\"./a.js\").then(m => m.go())\n", "a.js").zeno.contains("inline node"));
    }

    #[test]
    fn what_is_left_waiting_is_warned_of() {
        let report = convert("setTimeout(() => console.log(1), 10)\n", "a.js").report;
        assert!(report.warnings[0].contains("`setTimeout`"), "{:?}", report.warnings);
        assert!(convert("console.log(1)\n", "a.js").report.warnings.is_empty());
    }

    #[test]
    fn a_name_of_the_file_is_not_taken_for_the_block() {
        assert!(convert("const js = 1\nconsole.log(js)\n", "a.js").zeno.contains("let kept = inline node {"));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_still_kept_whole() {
        let converted = convert("let a = 'open\n", "a.js");
        assert!(converted.zeno.contains("    let a = 'open"));
        assert!(converted.report.whole.as_deref().is_some_and(|why| why.starts_with("line 1: a text has no end")));
    }
}

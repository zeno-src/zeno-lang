//! The lexer: turns source text into tokens.
//!
//! It reads the source one character at a time, left to right, and never
//! looks more than two characters ahead. The whole thing is one loop
//! (`Lexer::run`) that looks at the next character and decides which kind of
//! token starts there.

use crate::error::Error;
use crate::token::{keyword, Span, Token, TokenKind};

/// Turn a whole source file into tokens.
///
/// On success the list always ends with `Eof`. On failure you get every error
/// found, not just the first, so the programmer can fix them in one go.
pub fn lex(source: &str) -> Result<Vec<Token>, Vec<Error>> {
    lex_in(source, 0)
}

/// The same for one file of a program that has several. `file` is the
/// file's number, counted from 0, and it goes into every line number:
/// see `Span`.
pub fn lex_in(source: &str, file: usize) -> Result<Vec<Token>, Vec<Error>> {
    let mut lexer = Lexer::new(source);
    lexer.line += file * crate::token::LINES_A_FILE;
    lexer.run();
    if lexer.errors.is_empty() {
        Ok(lexer.tokens)
    } else {
        Err(lexer.errors)
    }
}

/// The same for a file that is not a program (`zeno.board`,
/// `zeno.package`, the lock file, the registry's index): a text there is
/// a word on its line, so one between `"""` is refused (119.1).
pub fn lex_words(source: &str, file: usize) -> Result<Vec<Token>, Vec<Error>> {
    let tokens = lex_in(source, file)?;
    let long: Vec<Error> = tokens
        .iter()
        .filter(|token| matches!(token.kind, TokenKind::Str { lines: true, .. }))
        .map(|token| {
            Error::new(
                "a text in this file is a word on its line, written between `\"`: a text over several lines, between `\"\"\"`, is for a program",
                token.span,
            )
        })
        .collect();
    if long.is_empty() {
        Ok(tokens)
    } else {
        Err(long)
    }
}

/// The lines of the first file of a program from line `first` + 1 on,
/// with `source` holding only those lines: each token has the line it
/// has in the whole file. The language server reads the lines after the
/// cursor so, apart from the line being typed (13.5).
pub fn lex_after(source: &str, first: usize) -> Result<Vec<Token>, Vec<Error>> {
    let mut lexer = Lexer::new(source);
    lexer.line += first;
    lexer.run();
    if lexer.errors.is_empty() {
        Ok(lexer.tokens)
    } else {
        Err(lexer.errors)
    }
}

/// A program as it was written: the tokens, and beside them what the
/// tokens alone do not say. `zeno format` works from this.
pub struct Written {
    pub tokens: Vec<Token>,
    /// The text of each token, as it stands in the source: `0x4000_4400`
    /// for the number, the quotes and all for a string. One for each of
    /// `tokens`, and empty for a line break and the end of the file.
    pub texts: Vec<String>,
    /// Every comment, from its `#` to the end of its line, and where it is.
    pub comments: Vec<(Span, String)>,
}

/// Turn a source file into tokens, and keep how each was written.
pub fn lex_written(source: &str) -> Result<Written, Vec<Error>> {
    let mut lexer = Lexer::new(source);
    lexer.run();
    if !lexer.errors.is_empty() {
        return Err(lexer.errors);
    }
    let texts = lexer.extents.iter().map(|&(from, to)| lexer.chars[from..to].iter().collect()).collect();
    Ok(Written { tokens: lexer.tokens, texts, comments: lexer.comments })
}

struct Lexer {
    chars: Vec<char>,
    /// Index into `chars` of the next unread character.
    pos: usize,
    /// Line and column of the next unread character (both start at 1).
    line: usize,
    col: usize,
    /// How many `(` or `[` are currently open. Line breaks inside them are
    /// ignored, so a long call or list can be split over several lines.
    depth: usize,
    /// The value of `depth` outside each `{` that is currently open. Inside
    /// braces line breaks matter again, even if the braces are themselves
    /// inside brackets, as with a function written as an argument.
    outer_depths: Vec<usize>,
    tokens: Vec<Token>,
    /// Where in `chars` the token being read began.
    started: usize,
    /// Where in `chars` each token began and ended: one for each of `tokens`.
    extents: Vec<(usize, usize)>,
    comments: Vec<(Span, String)>,
    errors: Vec<Error>,
}

/// A whole number past the largest a u64 holds (decision 42.5).
/// A `str` of a build ends at its first zero, so no text holds one
/// (decision 98.1).
/// Where a character of an f-string is, as its text is read: outside
/// the braces, inside them (with how many brackets are open within), or
/// in a text written inside them (with its quote).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Outside,
    Inside(usize),
    Text(char, usize),
}

impl Place {
    fn depth(self) -> usize {
        match self {
            Place::Outside => 0,
            Place::Inside(depth) | Place::Text(_, depth) => depth,
        }
    }

    /// Where the next character is, after this one: the f-string's parts
    /// are cut by the same marks (`format_parts` in the parser).
    fn after(self, c: char) -> Place {
        match (self, c) {
            (Place::Outside, '{') => Place::Inside(0),
            (Place::Outside, _) => Place::Outside,
            (Place::Inside(depth), '"' | '\'') => Place::Text(c, depth),
            (Place::Inside(depth), '(' | '[' | '{') => Place::Inside(depth + 1),
            (Place::Inside(0), '}') => Place::Outside,
            (Place::Inside(depth), ')' | ']' | '}') => Place::Inside(depth.saturating_sub(1)),
            (Place::Inside(depth), _) => Place::Inside(depth),
            (Place::Text(quote, depth), _) if c == quote => Place::Inside(depth),
            (Place::Text(..), _) => self,
        }
    }
}

const ZERO_IN_TEXT: &str =
    "a text cannot hold a zero byte: a `str` of a build ends at one. Bytes with a zero in them are a `list[u8]` or a `table[u8]`";

const TOO_BIG: &str = "this number is too big. The largest whole number Zeno holds is 18446744073709551615, the largest u64";

impl Lexer {
    fn new(source: &str) -> Self {
        Lexer {
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
            depth: 0,
            outer_depths: Vec::new(),
            tokens: Vec::new(),
            started: 0,
            extents: Vec::new(),
            comments: Vec::new(),
            errors: Vec::new(),
        }
    }

    // ----- Reading characters -----

    /// The next character, without consuming it.
    fn peek(&self) -> Option<char> {
        self.peek_at(0)
    }

    /// The character `offset` places ahead, without consuming anything.
    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    /// Consume one character and keep the line/column counters in step.
    fn advance(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    /// Consume the next character only if it is `expected`.
    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    // ----- Producing output -----

    fn push(&mut self, kind: TokenKind, span: Span) {
        // A token is pushed when its last character has been read.
        let written = match kind {
            TokenKind::Newline | TokenKind::Eof => (self.pos, self.pos),
            _ => (self.started, self.pos),
        };
        self.extents.push(written);
        self.tokens.push(Token { kind, span });
    }

    fn error(&mut self, message: impl Into<String>, span: Span) {
        self.errors.push(Error::new(message, span));
    }

    // ----- The main loop -----

    fn run(&mut self) {
        while let Some(c) = self.peek() {
            // Remember where this token starts before consuming anything.
            let span = Span { line: self.line, col: self.col };
            self.started = self.pos;

            match c {
                // A byte order mark at the start, as Notepad writes, is
                // read as a space (audit PARSER-7).
                '\u{feff}' if self.pos == 0 => {
                    self.pos += 1;
                }
                ' ' | '\t' | '\r' => {
                    self.advance();
                }
                '\n' => {
                    self.advance();
                    self.end_statement(span);
                }
                '#' => self.comment(span),
                '"' if self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"') => self.long_string(false, span),
                'f' if self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"') && self.peek_at(3) == Some('"') => {
                    self.advance(); // the f
                    self.long_string(true, span);
                }
                '"' | '\'' => self.string(false, span),
                'f' if matches!(self.peek_at(1), Some('"' | '\'')) => {
                    self.advance(); // the f
                    self.string(true, span);
                }
                c if c.is_ascii_digit() => self.number(span),
                c if c.is_alphabetic() || c == '_' => self.word(span),
                _ => self.symbol(span),
            }
        }

        // A file that doesn't end in a line break still ends its last statement.
        let end = Span { line: self.line, col: self.col };
        self.end_statement(end);
        self.push(TokenKind::Eof, end);
    }

    /// Called at every line break. Emits a `Newline` token only when the line
    /// break really ends a statement.
    fn end_statement(&mut self, span: Span) {
        if self.depth > 0 {
            return; // inside ( ) or [ ]
        }
        match self.tokens.last() {
            None => {}                                         // nothing before it
            Some(t) if t.kind == TokenKind::Newline => {}      // blank line
            Some(t) if t.kind.continues_line() => {}           // `a +` <newline> `b`
            Some(_) => self.push(TokenKind::Newline, span),
        }
    }

    /// `# ...` runs to the end of the line. The line break itself is left for
    /// the main loop, because it may still end a statement.
    fn comment(&mut self, span: Span) {
        while let Some(c) = self.peek() {
            if c == '\n' {
                break;
            }
            self.advance();
        }
        // The program does not need the comment. `zeno format` does.
        let text: String = self.chars[self.started..self.pos].iter().collect();
        self.comments.push((span, text.trim_end().to_string()));
    }

    /// A keyword or an identifier: letters, digits and underscores.
    fn word(&mut self, span: Span) {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' || (!text.is_empty() && joins_a_name(c)) {
                text.push(c);
                self.advance();
            } else {
                break;
            }
        }
        if text == "inline" && self.inline_block(span) {
            return;
        }
        let kind = keyword(&text).unwrap_or(TokenKind::Ident(text));
        self.push(kind, span);
    }

    /// `inline c {` at the end of a line begins a block of another
    /// language (decision 61). `inline` is not a word of Zeno: it is a
    /// name like any other, unless a name and a `{` that ends the line
    /// come after it, which nothing else in Zeno can be. This is the one
    /// place where the lexer looks further ahead than two characters,
    /// and it never looks past the end of the line.
    ///
    /// What follows is not Zeno, and is not read as Zeno: every line is
    /// taken as it is, up to a line that holds only `}`, as far in as
    /// the line that opened the block. The lines between are further in
    /// than that, so no `}` of the other language can be taken for the
    /// end, whatever its strings and comments look like.
    fn inline_block(&mut self, span: Span) -> bool {
        // Is it `inline name {` and then the end of the line?
        let blank = |c: char| c == ' ' || c == '\t';
        let mut at = self.pos;
        while self.chars.get(at).copied().is_some_and(blank) {
            at += 1;
        }
        let name_from = at;
        while self.chars.get(at).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
            at += 1;
        }
        if at == name_from || self.chars[name_from].is_ascii_digit() {
            return false;
        }
        let language: String = self.chars[name_from..at].iter().collect();
        while self.chars.get(at).copied().is_some_and(blank) {
            at += 1;
        }
        if self.chars.get(at) != Some(&'{') {
            return false;
        }
        at += 1;
        while self.chars.get(at).is_some_and(|c| blank(*c) || *c == '\r') {
            at += 1;
        }
        if !matches!(self.chars.get(at), None | Some('\n')) {
            return false;
        }

        // How far in the line that opens the block is.
        let mut line_from = self.started;
        while line_from > 0 && self.chars[line_from - 1] != '\n' {
            line_from -= 1;
        }
        let indent: String = self.chars[line_from..].iter().take_while(|c| blank(**c)).collect();

        // The rest of the opening line.
        while self.pos < at {
            self.advance();
        }
        self.advance(); // its line break, if the file goes on

        let mut lines: Vec<String> = Vec::new();
        let mut closed = false;
        let mut said = false;
        while self.pos < self.chars.len() {
            let here = Span { line: self.line, col: self.col };
            let mut end = self.pos;
            while end < self.chars.len() && self.chars[end] != '\n' {
                end += 1;
            }
            let line: String = self.chars[self.pos..end].iter().collect();
            let line = line.trim_end();
            if line.strip_prefix(indent.as_str()) == Some("}") {
                // The `}` itself is read, and what is left of its line
                // is Zeno again.
                for _ in 0..indent.chars().count() + 1 {
                    self.advance();
                }
                closed = true;
                break;
            }
            let further = line.strip_prefix(indent.as_str()).is_some_and(|rest| rest.starts_with(blank));
            if !line.is_empty() && !further && !said {
                said = true;
                self.error(
                    format!(
                        "this line of the `inline {language}` block is not further in than the line that opens the block. \
                         Everything in the block is indented, and the block ends at a line that holds only `}}`, \
                         as far in as the line that opened it"
                    ),
                    Span { line: here.line, col: line.chars().take_while(|c| blank(*c)).count() + 1 },
                );
            }
            lines.push(line.to_string());
            while self.pos < end {
                self.advance();
            }
            self.advance(); // the line break
        }
        if !closed && !said {
            self.error(
                format!(
                    "this `inline {language}` block has no end. It ends at a line that holds only `}}`, \
                     as far in as the line that opened it"
                ),
                span,
            );
        }

        // The indentation every line of the block shares is not part of
        // what the block says.
        let shared = lines
            .iter()
            .filter(|line| !line.is_empty())
            .map(|line| line.chars().take_while(|c| blank(*c)).collect::<String>())
            .reduce(|shared, own| shared.chars().zip(own.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect())
            .unwrap_or_default();
        let mut text = String::new();
        for line in &lines {
            text.push_str(line.strip_prefix(shared.as_str()).unwrap_or(line));
            text.push('\n');
        }
        self.push(TokenKind::Inline { language, text }, span);
        true
    }

    /// A number: `42`, `1_000`, `3.14`, `1e-3`, `0xFF`, `0b1010`, `0o17`.
    fn number(&mut self, span: Span) {
        // Hex, binary and octal start with 0x, 0b, 0o.
        let radix = match (self.peek(), self.peek_at(1)) {
            (Some('0'), Some('x' | 'X')) => Some((16, "hexadecimal")),
            (Some('0'), Some('b' | 'B')) => Some((2, "binary")),
            (Some('0'), Some('o' | 'O')) => Some((8, "octal")),
            _ => None,
        };
        if let Some((radix, name)) = radix {
            self.advance(); // 0
            self.advance(); // x, b or o
            let digits = self.digits(|c| c.is_ascii_alphanumeric());
            match u64::from_str_radix(&digits, radix) {
                Ok(n) => self.push(TokenKind::Int(n), span),
                Err(e) if *e.kind() == std::num::IntErrorKind::PosOverflow => self.error(TOO_BIG, span),
                Err(_) => self.error(format!("invalid {name} number"), span),
            }
            return;
        }

        let mut text = self.digits(|c| c.is_ascii_digit());
        let mut is_float = false;

        // A fraction needs a digit after the dot, so `x.0` is a float
        // but `list.len` after a number is not swallowed.
        if self.peek() == Some('.') && self.peek_at(1).is_some_and(|c| c.is_ascii_digit()) {
            is_float = true;
            self.advance();
            text.push('.');
            text += &self.digits(|c| c.is_ascii_digit());
        }

        // An exponent: e or E, an optional sign, then at least one digit.
        if matches!(self.peek(), Some('e' | 'E')) {
            let sign = matches!(self.peek_at(1), Some('+' | '-'));
            let first_digit = self.peek_at(if sign { 2 } else { 1 });
            if first_digit.is_some_and(|c| c.is_ascii_digit()) {
                is_float = true;
                text.push('e');
                self.advance();
                if sign {
                    text.push(self.advance().unwrap());
                }
                text += &self.digits(|c| c.is_ascii_digit());
            }
        }

        if is_float {
            match text.parse::<f64>() {
                Ok(x) => self.push(TokenKind::Float(x), span),
                Err(_) => self.error("invalid number", span),
            }
        } else {
            match text.parse::<u64>() {
                Ok(n) => self.push(TokenKind::Int(n), span),
                Err(_) => self.error(TOO_BIG, span),
            }
        }
    }

    /// Consume characters while `accept` says yes, dropping `_` separators
    /// so that `1_000_000` reads as 1000000.
    fn digits(&mut self, accept: impl Fn(char) -> bool) -> String {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c == '_' {
                self.advance();
            } else if accept(c) {
                text.push(c);
                self.advance();
            } else {
                break;
            }
        }
        text
    }

    /// A string in single or double quotes. It must close on the same line.
    ///
    /// An f-string is read with an eye on where in it each character is
    /// (decision 118.8). Outside its braces, an escape that gives `{` or
    /// `}` is a character of the text, so it is written doubled, as `{{`
    /// is. Inside the braces, an escape in a text of the expression is
    /// left as it was written, for the expression's own reading; an
    /// escape outside such a text is read here, as it always was
    /// (`f"{d[\"a\"]}"`).
    fn string(&mut self, formatted: bool, span: Span) {
        let quote = self.advance().unwrap();
        let mut value = String::new();
        let mut place = Place::Outside;

        loop {
            let here = Span { line: self.line, col: self.col };
            let c = match self.peek() {
                None | Some('\n') => {
                    self.error("string is missing its closing quote", span);
                    return;
                }
                Some(c) if c == quote => {
                    self.advance();
                    // `f"{d["a"]}"`: the quote meant to open a text inside
                    // the braces ends the f-string, and what follows it is
                    // glued on. Said here, once, and not as a `{` never
                    // closed (118.8). A text never ends where a letter, a
                    // quote, a backslash or a brace follows it.
                    if formatted && matches!(place, Place::Inside(_)) && self.peek().is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '"' | '\'' | '\\' | '{')) {
                        let other = if quote == '"' { '\'' } else { '"' };
                        let words: String = self.chars[self.pos..].iter().take_while(|&&c| c != quote && c != '\n').collect();
                        let example = match words.chars().count() {
                            1..=20 if !words.contains(other) && !words.contains('\\') => words,
                            _ => "a".to_string(),
                        };
                        self.error(
                            format!("a `{quote}` inside the braces of an f-string ends the f-string. Write `{other}{example}{other}` there"),
                            here,
                        );
                        // What is glued on is the same mistake: the rest of
                        // the line is not read, so it is said once.
                        while self.peek().is_some_and(|c| c != '\n') {
                            self.advance();
                        }
                    }
                    break;
                }
                // In a text inside the braces, the escape is the text's own.
                // Only the closing quote, which could not be written bare,
                // is read here.
                Some('\\') if formatted && matches!(place, Place::Text(..)) => {
                    self.advance();
                    // Until 0.56 a text here was read twice, so `\\n` gave
                    // a line end; it is read once now. A form that read
                    // otherwise then is refused, with both readings.
                    if let Some((written, gave, one, other)) = self.read_twice() {
                        // 0.56 refused `\x`, so a backslash by its number is read once.
                        let by_number = format!("\\x5C{}", &written[2..]).replace("\\x5C\\\\", "\\x5C\\x5C");
                        self.error(
                            format!(
                                "`{written}` in a text inside the braces of an f-string was read twice until 0.56 and gave {gave}; \
                                 it is read once now. For {gave} write `{one}`. For {other}, write the backslash as `\\x5C`: `{by_number}`"
                            ),
                            here,
                        );
                        for _ in 1..written.chars().count() {
                            self.advance();
                        }
                        continue;
                    }
                    match self.advance() {
                        Some(c) if c == quote && place == Place::Text(quote, place.depth()) => {
                            value.push(c);
                            place = Place::Inside(place.depth());
                        }
                        Some(c) => {
                            value.push('\\');
                            value.push(c);
                        }
                        None => {} // reported as a missing quote on the next turn
                    }
                    continue;
                }
                // Inside the braces and in no text, the f-string's escapes
                // are read as they always were (`f"{d[\"a\"]}"`); one by
                // number would be a piece of the code there: refused.
                Some('\\') if formatted && matches!(place, Place::Inside(_)) && matches!(self.peek_at(1), Some('x' | 'u')) => {
                    self.error("an escape stands in a text: inside the braces of an f-string, write the character itself", here);
                    self.advance();
                    let by = self.advance();
                    match by {
                        Some('x') => {
                            for _ in 0..2 {
                                if self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                                    self.advance();
                                }
                            }
                        }
                        _ if self.peek() == Some('{') => {
                            while self.peek().is_some_and(|c| c != '}' && c != quote && c != '\n') {
                                self.advance();
                            }
                            if self.peek() == Some('}') {
                                self.advance();
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                Some('\\') => {
                    self.advance();
                    match self.escape(here) {
                        // Outside the braces, a brace given by its number
                        // is a brace of the text.
                        Some(c @ ('{' | '}')) if formatted && place == Place::Outside => {
                            value.push(c);
                            value.push(c);
                            continue;
                        }
                        Some(c) => c,
                        None => continue,
                    }
                }
                // A zero byte typed into the file is refused as `\0` is.
                Some('\0') => {
                    self.error(ZERO_IN_TEXT, here);
                    self.advance();
                    continue;
                }
                Some(c) => {
                    self.advance();
                    // `{{` outside the braces is one brace of the text.
                    if formatted && place == Place::Outside && matches!(c, '{' | '}') && self.peek() == Some(c) {
                        self.advance();
                        value.push(c);
                        value.push(c);
                        continue;
                    }
                    c
                }
            };
            value.push(c);
            if formatted {
                place = place.after(c);
            }
        }

        self.push(TokenKind::Str { value, formatted, lines: false, braces: Vec::new() }, span);
    }

    /// A text over several lines, between `"""` (decision 119.1): the
    /// opening `"""` ends its line, and a line that holds only spaces and
    /// `"""` closes it. The spaces before the closing `"""` are the margin,
    /// taken off every line; the lines are joined with one `\n` between
    /// two, whatever the file's own line ends are. Spaces and tabs at the
    /// end of a line are not text. A `\` at the end of a line joins the
    /// next one to it. An `f"""` is read as an f-string is, with two
    /// differences (119.2): a `"` inside its braces opens a text of the
    /// expression, read once there, and a brace closes on its own line.
    /// Where each `{` stands in the file is kept for the parser (119.4).
    fn long_string(&mut self, formatted: bool, span: Span) {
        let blank = |c: char| c == ' ' || c == '\t';
        for _ in 0..3 {
            self.advance();
        }
        // The opening line ends at the `"""`.
        while self.peek().is_some_and(blank) {
            self.advance();
        }
        if self.peek() == Some('\r') && self.peek_at(1) == Some('\n') {
            self.advance();
        }
        match self.peek() {
            Some('\n') => {
                self.advance();
            }
            None => {}
            Some(_) => {
                let here = Span { line: self.line, col: self.col };
                self.error(
                    "the text begins on the next line: nothing may follow `\"\"\"` on its line, not even a comment",
                    here,
                );
                while self.peek().is_some_and(|c| c != '\n') {
                    self.advance();
                }
                self.advance();
            }
        }

        // The lines, up to the closing one: where each begins and ends.
        let mut lines = Vec::new();
        let mut at = self.pos;
        let closing = loop {
            if at >= self.chars.len() {
                break None;
            }
            let end = self.chars[at..].iter().position(|&c| c == '\n').map_or(self.chars.len(), |n| at + n);
            let lead = self.chars[at..end].iter().take_while(|&&c| blank(c)).count();
            if self.chars[at + lead..end].starts_with(&['"', '"', '"']) {
                break Some((at, lead));
            }
            lines.push((at, end));
            at = end + 1;
        };
        let Some((closing, margin)) = closing else {
            self.error(
                "this text has no closing line: it ends at a line that holds only spaces and `\"\"\"`, \
                 as far in as its lines",
                span,
            );
            while self.advance().is_some() {}
            return;
        };
        let margin: Vec<char> = self.chars[closing..closing + margin].to_vec();

        let mut value = String::new();
        let mut braces = Vec::new();
        let count = lines.len();
        for (index, &(start, end)) in lines.iter().enumerate() {
            let last = index + 1 == count;
            // Spaces at the end of a line are not text: taken off before
            // any escape is read (119.1, 119.8).
            let mut trimmed = end;
            if trimmed > start && self.chars[trimmed - 1] == '\r' {
                trimmed -= 1;
            }
            while trimmed > start && blank(self.chars[trimmed - 1]) {
                trimmed -= 1;
            }
            let mut joins = false;
            if trimmed > start {
                if !self.chars[start..trimmed].starts_with(&margin) {
                    let wrong = (0..margin.len()).find(|&n| start + n >= trimmed || self.chars[start + n] != margin[n]).unwrap_or(0);
                    let here = Span { line: self.line, col: self.col + wrong };
                    let message = match self.chars.get(start + wrong) {
                        Some('\t') if start + wrong < trimmed && margin[wrong] == ' ' => {
                            "this line has a tab where the closing `\"\"\"` has a space: the margin is the closing line's, \
                             character for character"
                        }
                        Some(' ') if start + wrong < trimmed && margin[wrong] == '\t' => {
                            "this line has a space where the closing `\"\"\"` has a tab: the margin is the closing line's, \
                             character for character"
                        }
                        _ => {
                            "this line begins left of the closing `\"\"\"`: every line of the text begins with the \
                             spaces before it"
                        }
                    };
                    self.error(message, here);
                } else {
                    for _ in 0..margin.len() {
                        self.advance();
                    }
                    let backslashes = self.chars[self.pos..trimmed].iter().rev().take_while(|&&c| c == '\\').count();
                    joins = backslashes % 2 == 1;
                    let ends = if joins { trimmed - 1 } else { trimmed };
                    if joins && last {
                        let here = Span { line: self.line, col: self.col + (ends - self.pos) };
                        self.error(
                            "a `\\` at the end of the last line joins it to nothing: the text ends on this line, \
                             so take the `\\` away",
                            here,
                        );
                    }
                    self.long_line(formatted, ends, &mut value, &mut braces);
                }
            }
            while self.pos < end {
                self.advance();
            }
            self.advance(); // the line end
            if !last && !joins {
                value.push('\n');
            }
        }
        for _ in 0..margin.len() + 3 {
            self.advance();
        }
        self.push(TokenKind::Str { value, formatted, lines: true, braces }, span);
    }

    /// One line of a `"""` text, after its margin, up to `ends`: its
    /// characters and escapes into `value`, and for an `f"""` the place of
    /// each `{` of an expression into `braces`.
    fn long_line(&mut self, formatted: bool, ends: usize, value: &mut String, braces: &mut Vec<Span>) {
        let mut place = Place::Outside;
        while self.pos < ends {
            let here = Span { line: self.line, col: self.col };
            let c = match self.peek() {
                // In a text inside the braces, the escape is the text's
                // own, read once by the expression (119.11).
                Some('\\') if formatted && matches!(place, Place::Text(..)) => {
                    self.advance();
                    if self.pos < ends {
                        let c = self.advance().unwrap_or('\\');
                        value.push('\\');
                        value.push(c);
                    }
                    continue;
                }
                Some('\\') if formatted && matches!(place, Place::Inside(_)) && matches!(self.peek_at(1), Some('x' | 'u')) => {
                    self.error("an escape stands in a text: inside the braces of an f-string, write the character itself", here);
                    self.advance();
                    continue;
                }
                Some('\\') => {
                    self.advance();
                    match self.escape(here) {
                        Some(c @ ('{' | '}')) if formatted && place == Place::Outside => {
                            value.push(c);
                            value.push(c);
                            continue;
                        }
                        Some(c) => c,
                        None => continue,
                    }
                }
                Some('\0') => {
                    self.error(ZERO_IN_TEXT, here);
                    self.advance();
                    continue;
                }
                Some('"') if self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"') => {
                    self.error(
                        "three quotes in a row inside a text are written `\\\"\"\"`: the text ends on a line of its own",
                        here,
                    );
                    for _ in 0..3 {
                        self.advance();
                    }
                    continue;
                }
                Some(c) => {
                    self.advance();
                    if formatted && place == Place::Outside && matches!(c, '{' | '}') && self.peek() == Some(c) && self.pos < ends {
                        self.advance();
                        value.push(c);
                        value.push(c);
                        continue;
                    }
                    if formatted && place == Place::Outside && c == '{' {
                        braces.push(here);
                    }
                    c
                }
                None => break,
            };
            value.push(c);
            if formatted {
                place = place.after(c);
            }
        }
        if place != Place::Outside {
            let here = Span { line: self.line, col: self.col };
            self.error(
                "a `{` of an `f\"\"\"` closes on the line it opens on: give a long expression a name with `let` before the text",
                here,
            );
        }
    }

    /// In a text inside the braces of an f-string, after a `\` that has
    /// been read: a form that 0.56 read twice into something else (118.8),
    /// as written, what it gave, how that is written now, and what it is
    /// now. `\\n`, `\\t`, `\\r`, `\\"`, `\\'`, `\\\\`, `\\\"`, `\\\'`: found by
    /// trying every pair and triple of escapes in such a text on both.
    fn read_twice(&self) -> Option<(String, &'static str, &'static str, &'static str)> {
        if self.peek() != Some('\\') {
            return None;
        }
        Some(match (self.peek_at(1)?, self.peek_at(2)) {
            ('n', _) => ("\\\\n".into(), "a line end", "\\n", "a backslash and an `n`"),
            ('t', _) => ("\\\\t".into(), "a tab", "\\t", "a backslash and a `t`"),
            ('r', _) => ("\\\\r".into(), "a carriage return", "\\r", "a backslash and an `r`"),
            ('"', _) => ("\\\\\"".into(), "a quote", "\\\"", "a backslash and a quote"),
            ('\'', _) => ("\\\\'".into(), "a quote", "\\'", "a backslash and a quote"),
            ('\\', Some('\\')) => ("\\\\\\\\".into(), "one backslash", "\\\\", "two backslashes"),
            ('\\', Some('"')) => ("\\\\\\\"".into(), "a quote", "\\\"", "a backslash and a quote"),
            ('\\', Some('\'')) => ("\\\\\\'".into(), "a quote", "\\'", "a backslash and a quote"),
            _ => return None,
        })
    }

    /// The escape after a `\`, which has been read: the character it
    /// stands for. `None` when it is not one, which has been said.
    fn escape(&mut self, here: Span) -> Option<char> {
        let c = match self.advance() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some(c @ ('\\' | '"' | '\'')) => c,
            Some('0') => {
                self.error(ZERO_IN_TEXT, here);
                return None;
            }
            Some('x') => {
                let digits: String = (0..2).filter_map(|at| self.peek_at(at)).take_while(char::is_ascii_hexdigit).collect();
                if digits.len() < 2 {
                    self.error("`\\x` is followed by two hex digits, as in `\\x1B`", here);
                    return None;
                }
                self.advance();
                self.advance();
                let number = u32::from_str_radix(&digits, 16).unwrap_or(0);
                if number == 0 {
                    self.error(ZERO_IN_TEXT, here);
                    return None;
                }
                if number > 0x7F {
                    // The character named where it can be seen: é, not a
                    // control character of Latin-1.
                    let character = match char::from_u32(number) {
                        Some(c) if number > 0xA0 => format!("the character {c}"),
                        _ => "a character".to_string(),
                    };
                    self.error(
                        format!(
                            "a text holds characters, and `\\x{digits}` could be a byte or {character}. \
                             The character is `\\u{{{digits}}}`; bytes are a `list[u8]`"
                        ),
                        here,
                    );
                    return None;
                }
                char::from_u32(number)?
            }
            Some('u') => return self.unicode_escape(here),
            Some(c) => {
                self.error(
                    format!(
                        "unknown escape `\\{c}`. A text has `\\n \\t \\r \\\\ \\\" \\'`, \
                         and a character by its number as `\\x1B` or `\\u{{1B}}`"
                    ),
                    here,
                );
                return None;
            }
            None => return None, // reported as a missing quote on the next turn
        };
        Some(c)
    }

    /// `\u{E9}`, after the `\u`: a character by its number, one to six hex
    /// digits in braces. Braces, so that `\u{1F600}` cannot be taken for
    /// two characters, as four digits fixed would be.
    fn unicode_escape(&mut self, here: Span) -> Option<char> {
        const HOW: &str = "a character by its number is written `\\u{E9}`: one to six hex digits in braces";
        if self.peek() != Some('{') {
            self.error(format!("`\\u` is not followed by `{{`: {HOW}"), here);
            return None;
        }
        self.advance();
        let mut digits = String::new();
        while let Some(c) = self.peek().filter(char::is_ascii_hexdigit) {
            digits.push(c);
            self.advance();
        }
        if self.peek() != Some('}') {
            self.error(format!("`\\u{{{digits}` is not closed with `}}`: {HOW}"), here);
            return None;
        }
        self.advance();
        if digits.is_empty() {
            self.error(format!("`\\u{{}}` has no number in it: {HOW}"), here);
            return None;
        }
        if digits.len() > 6 {
            self.error(format!("`\\u{{{digits}}}` has {} hex digits: {HOW}", digits.len()), here);
            return None;
        }
        let number = u32::from_str_radix(&digits, 16).unwrap_or(0);
        match number {
            0 => self.error(ZERO_IN_TEXT, here),
            0xD800..=0xDFFF => self.error(
                format!("`\\u{{{digits}}}` is half of a pair that UTF-16 uses, not a character. Write the character's own number"),
                here,
            ),
            0x110000.. => self.error(format!("`\\u{{{digits}}}` is past the last character, `\\u{{10FFFF}}`"), here),
            _ => return char::from_u32(number),
        }
        None
    }

    /// Punctuation and operators. Two-character ones (`==`, `->`, `**`, ...)
    /// are found by checking the character after the first.
    fn symbol(&mut self, span: Span) {
        use TokenKind::*;
        let c = self.advance().unwrap();

        let kind = match c {
            '(' => {
                self.depth += 1;
                LParen
            }
            ')' => {
                self.depth = self.depth.saturating_sub(1);
                RParen
            }
            '[' => {
                self.depth += 1;
                LBracket
            }
            ']' => {
                self.depth = self.depth.saturating_sub(1);
                RBracket
            }
            '{' => {
                self.outer_depths.push(self.depth);
                self.depth = 0;
                LBrace
            }
            '}' => {
                self.depth = self.outer_depths.pop().unwrap_or(0);
                RBrace
            }
            ',' => Comma,
            '.' => Dot,
            ':' => Colon,
            '%' => if self.eat('=') { PercentAssign } else { Percent },
            '+' => if self.eat('=') { PlusAssign } else { Plus },
            '-' => {
                if self.eat('>') {
                    Arrow
                } else if self.eat('=') {
                    MinusAssign
                } else {
                    Minus
                }
            }
            '*' => {
                if self.eat('*') {
                    if self.eat('=') { StarStarAssign } else { StarStar }
                } else if self.eat('=') {
                    StarAssign
                } else {
                    Star
                }
            }
            '/' => {
                if self.eat('/') {
                    if self.eat('=') { SlashSlashAssign } else { SlashSlash }
                } else if self.eat('=') {
                    SlashAssign
                } else {
                    Slash
                }
            }
            '=' => if self.eat('=') { Eq } else { Assign },
            '<' => {
                if self.eat('<') {
                    if self.eat('=') { ShlAssign } else { Shl }
                } else if self.eat('=') {
                    LtEq
                } else {
                    Lt
                }
            }
            '>' => {
                if self.eat('>') {
                    if self.eat('=') { ShrAssign } else { Shr }
                } else if self.eat('=') {
                    GtEq
                } else {
                    Gt
                }
            }
            '!' => {
                if self.eat('=') {
                    NotEq
                } else {
                    return self.error("unexpected `!`. Zeno spells this `not`", span);
                }
            }

            // One `&` or `|` works on the bits of a whole number. Two is a
            // habit from other languages, and gets a hint.
            '&' => {
                if self.eat('&') {
                    return self.error("Zeno spells this `and`", span);
                }
                if self.eat('=') { AmpAssign } else { Amp }
            }
            '|' => {
                if self.eat('|') {
                    return self.error("Zeno spells this `or`", span);
                }
                if self.eat('=') { PipeAssign } else { Pipe }
            }
            '^' => if self.eat('=') { CaretAssign } else { Caret },
            '~' => Tilde,
            ';' => {
                return self.error("Zeno has no semicolons. A line break ends a statement", span);
            }
            // `c ? a : b` (108.1).
            '?' => {
                // `a ?? b`, `a?.b`: one mistake, one message.
                let _ = self.eat('?') || self.eat('.');
                return self.error(
                    "Zeno has no `?`. A value chosen by a test is written `if c { a } else { b }`, \
                     and a value that may be `none` is asked with `x is none`",
                    span,
                );
            }
            other => return self.error(format!("unexpected character `{other}`"), span),
        };

        self.push(kind, span);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TokenKind::*;

    /// Lex `source` and return just the kinds, without the trailing Eof.
    fn kinds(source: &str) -> Vec<TokenKind> {
        let mut kinds: Vec<_> = lex(source).unwrap().into_iter().map(|t| t.kind).collect();
        assert_eq!(kinds.pop(), Some(Eof));
        kinds
    }

    fn ident(name: &str) -> TokenKind {
        Ident(name.to_string())
    }

    fn string(value: &str) -> TokenKind {
        Str { value: value.to_string(), formatted: false, lines: false, braces: Vec::new() }
    }

    #[test]
    fn empty_source_is_just_eof() {
        assert_eq!(kinds(""), vec![]);
        assert_eq!(kinds("\n\n   \n# only a comment\n"), vec![]);
    }

    #[test]
    fn let_statement() {
        assert_eq!(
            kinds("let count = 3"),
            vec![Let, ident("count"), Assign, Int(3), Newline]
        );
    }

    #[test]
    fn keywords_and_identifiers() {
        assert_eq!(
            kinds("function if_ready not nothing none"),
            vec![Function, ident("if_ready"), Not, ident("nothing"), None, Newline]
        );
    }

    #[test]
    fn numbers() {
        assert_eq!(
            kinds("42 1_000 3.14 1e3 2.5e-3 0xFF 0b1010 0o17"),
            vec![
                Int(42), Int(1000), Float(3.14), Float(1000.0), Float(0.0025),
                Int(255), Int(10), Int(15), Newline
            ]
        );
    }

    #[test]
    fn number_followed_by_a_unit_or_method() {
        assert_eq!(kinds("500 ms"), vec![Int(500), ident("ms"), Newline]);
        assert_eq!(kinds("500ms"), vec![Int(500), ident("ms"), Newline]);
        assert_eq!(kinds("5.abs"), vec![Int(5), Dot, ident("abs"), Newline]);
    }

    #[test]
    fn strings() {
        assert_eq!(kinds(r#""hi" 'there'"#), vec![string("hi"), string("there"), Newline]);
        assert_eq!(kinds(r#""a\tb\n\"q\"""#), vec![string("a\tb\n\"q\""), Newline]);
        assert_eq!(kinds(r#""it's""#), vec![string("it's"), Newline]);
    }

    #[test]
    fn formatted_strings() {
        assert_eq!(
            kinds(r#"f"Hello, {who}!""#),
            vec![Str { value: "Hello, {who}!".to_string(), formatted: true, lines: false, braces: Vec::new() }, Newline]
        );
        // A name that merely starts with f is still a name.
        assert_eq!(kinds("f foo"), vec![ident("f"), ident("foo"), Newline]);
    }

    #[test]
    fn operators() {
        assert_eq!(
            kinds("a + b - c * d / e % f ** g // h"),
            vec![
                ident("a"), Plus, ident("b"), Minus, ident("c"), Star, ident("d"),
                Slash, ident("e"), Percent, ident("f"), StarStar, ident("g"),
                SlashSlash, ident("h"), Newline
            ]
        );
        assert_eq!(
            kinds("== != < <= > >= = += -= *= /= ->  x"),
            vec![
                Eq, NotEq, Lt, LtEq, Gt, GtEq, Assign, PlusAssign, MinusAssign,
                StarAssign, SlashAssign, Arrow, ident("x"), Newline
            ]
        );
        // Every operator on two numbers has an `=` form.
        assert_eq!(
            kinds("a //= b %= c **= d ** e // f % g"),
            vec![
                ident("a"), SlashSlashAssign, ident("b"), PercentAssign, ident("c"), StarStarAssign, ident("d"),
                StarStar, ident("e"), SlashSlash, ident("f"), Percent, ident("g"), Newline
            ]
        );
    }

    #[test]
    fn function_signature() {
        assert_eq!(
            kinds("function area(shape: Shape) -> float {"),
            vec![
                Function, ident("area"), LParen, ident("shape"), Colon, ident("Shape"),
                RParen, Arrow, ident("float"), LBrace, Newline
            ]
        );
    }

    #[test]
    fn a_line_break_ends_a_statement() {
        assert_eq!(
            kinds("let a = 1\nlet b = 2\n"),
            vec![Let, ident("a"), Assign, Int(1), Newline, Let, ident("b"), Assign, Int(2), Newline]
        );
    }

    #[test]
    fn blank_lines_and_comments_do_not_add_newlines() {
        assert_eq!(
            kinds("\n\na  # trailing comment\n\n# full line\n\nb"),
            vec![ident("a"), Newline, ident("b"), Newline]
        );
    }

    #[test]
    fn no_newline_inside_parentheses_or_brackets() {
        assert_eq!(
            kinds("f(\n  1,\n  2\n)"),
            vec![ident("f"), LParen, Int(1), Comma, Int(2), RParen, Newline]
        );
        assert_eq!(
            kinds("[\n1,\n2\n]"),
            vec![LBracket, Int(1), Comma, Int(2), RBracket, Newline]
        );
    }

    #[test]
    fn line_breaks_count_again_inside_braces_inside_parentheses() {
        assert_eq!(
            kinds("f(function() {\n  a\n  b\n},\n  1)"),
            vec![
                ident("f"), LParen, Function, LParen, RParen, LBrace, Newline,
                ident("a"), Newline, ident("b"), Newline, RBrace, Comma, Int(1), RParen, Newline
            ]
        );
    }

    #[test]
    fn an_operator_at_the_end_of_a_line_continues_the_statement() {
        assert_eq!(
            kinds("let total = price +\n    tax"),
            vec![Let, ident("total"), Assign, ident("price"), Plus, ident("tax"), Newline]
        );
        assert_eq!(
            kinds("ready and\nwaiting"),
            vec![ident("ready"), And, ident("waiting"), Newline]
        );
    }

    #[test]
    fn positions_are_tracked() {
        let tokens = lex("let x\n  = 10").unwrap();
        let at: Vec<_> = tokens.iter().map(|t| (t.span.line, t.span.col)).collect();
        //             let     x       \n      =       10      \n(end)  eof
        assert_eq!(at, vec![(1, 1), (1, 5), (1, 6), (2, 3), (2, 5), (2, 7), (2, 7)]);
    }

    fn errors(source: &str) -> Vec<(String, usize, usize)> {
        lex(source)
            .unwrap_err()
            .into_iter()
            .map(|e| (e.message, e.span.line, e.span.col))
            .collect()
    }

    #[test]
    fn unterminated_string() {
        assert_eq!(
            errors("let s = \"oops\nlet t = 1"),
            vec![("string is missing its closing quote".to_string(), 1, 9)]
        );
    }

    #[test]
    fn bit_operators() {
        assert_eq!(
            kinds("a & b | c ^ ~d << 1 >> 2"),
            vec![ident("a"), Amp, ident("b"), Pipe, ident("c"), Caret, Tilde, ident("d"), Shl, Int(1), Shr, Int(2), Newline]
        );
        assert_eq!(kinds("&= |= ^= <<= >>= x"), vec![AmpAssign, PipeAssign, CaretAssign, ShlAssign, ShrAssign, ident("x"), Newline]);
        // The comparisons that begin the same way are still themselves.
        assert_eq!(kinds("< <= << > >= >> x"), vec![Lt, LtEq, Shl, Gt, GtEq, Shr, ident("x"), Newline]);
    }

    #[test]
    fn hints_for_habits_from_other_languages() {
        let found = errors("let x = 1;\nif a && b || !c {");
        let messages: Vec<_> = found.iter().map(|e| e.0.as_str()).collect();
        assert_eq!(
            messages,
            vec![
                "Zeno has no semicolons. A line break ends a statement",
                "Zeno spells this `and`",
                "Zeno spells this `or`",
                "unexpected `!`. Zeno spells this `not`",
            ]
        );
        assert_eq!((found[0].1, found[0].2), (1, 10));
        assert_eq!((found[1].1, found[1].2), (2, 6));
    }

    #[test]
    fn bad_numbers_and_characters() {
        assert_eq!(errors("0xZZ")[0].0, "invalid hexadecimal number");
        assert_eq!(errors("0b102")[0].0, "invalid binary number");
        assert_eq!(errors("99999999999999999999999")[0].0, TOO_BIG);
        assert_eq!(errors("18446744073709551616")[0].0, TOO_BIG);
        assert_eq!(errors("0x1_0000_0000_0000_0000")[0].0, TOO_BIG);
        assert!(lex("18446744073709551615").is_ok());
        assert_eq!(errors("a $ b"), vec![("unexpected character `$`".to_string(), 1, 3)]);
        assert_eq!(
            errors(r#""bad \q""#)[0].0,
            "unknown escape `\\q`. A text has `\\n \\t \\r \\\\ \\\" \\'`, and a character by its number as `\\x1B` or `\\u{1B}`"
        );
        // No text holds a zero, plain or formatted, written as `\0` or
        // typed into the file.
        for text in [r#""a\0b""#, r#"f"a\0{1}""#, "\"a\u{0}b\"", "f\"a\u{0}{1}\""] {
            assert!(errors(text)[0].0.starts_with("a text cannot hold a zero byte"), "{text}");
        }
    }

    fn formatted(value: &str) -> TokenKind {
        Str { value: value.to_string(), formatted: true, lines: false, braces: Vec::new() }
    }

    #[test]
    fn a_character_by_its_number() {
        assert_eq!(kinds(r#""\x1A\x41\x7f""#)[0], string("\u{1A}A\u{7F}"));
        assert_eq!(kinds(r#""\u{E9}\u{1F600}\u{41}""#)[0], string("é😀A"));
        // Two digits exactly, and braces round the other: a hex digit
        // after one is a character of its own.
        assert_eq!(kinds(r#""\x1Bb\u{41}1""#)[0], string("\u{1B}bA1"));
        assert_eq!(kinds(r#"'\x27\u{22}'"#)[0], string("'\""));
    }

    #[test]
    fn a_number_that_is_no_character_is_refused() {
        let first = |text: &str| errors(text).remove(0).0;
        assert!(first(r#""\x00""#).starts_with("a text cannot hold a zero byte"));
        assert!(first(r#""\u{0}""#).starts_with("a text cannot hold a zero byte"));
        assert_eq!(first(r#""\xG1""#), "`\\x` is followed by two hex digits, as in `\\x1B`");
        assert_eq!(first(r#""\x4""#), "`\\x` is followed by two hex digits, as in `\\x1B`");
        assert_eq!(
            first(r#""\xE9""#),
            "a text holds characters, and `\\xE9` could be a byte or the character é. The character is `\\u{E9}`; bytes are a `list[u8]`"
        );
        assert!(first(r#""\x80""#).contains("could be a byte or a character. The character is `\\u{80}`"));
        assert!(first(r#""\u{}""#).starts_with("`\\u{}` has no number in it"));
        assert!(first(r#""\u{1234567}""#).starts_with("`\\u{1234567}` has 7 hex digits"));
        assert!(first(r#""\u{D800}""#).starts_with("`\\u{D800}` is half of a pair that UTF-16 uses"));
        assert!(first(r#""\u{110000}""#).starts_with("`\\u{110000}` is past the last character"));
        assert!(first(r#""\u1234""#).starts_with("`\\u` is not followed by `{`"));
        assert!(first(r#""\u{41""#).starts_with("`\\u{41` is not closed with `}`"));
        // One mistake, one message.
        assert_eq!(errors(r#""\xE9 and more""#).len(), 1);
    }

    #[test]
    fn in_an_f_string_an_escape_knows_where_it_is() {
        // Outside the braces, a brace by its number is a brace of the
        // text, as `{{` is.
        assert_eq!(kinds(r#"f"\x7B{x}\u{7D}""#)[0], formatted("{{{x}}}"));
        assert_eq!(kinds(r#"f"{{\x41}}""#)[0], formatted("{{A}}"));
        // In a text inside the braces, an escape is the text's own, for
        // its own reading; the quote that could not be written bare
        // closes it.
        assert_eq!(kinds(r#"f"{'a\nb'}""#)[0], formatted("{'a\\nb'}"));
        assert_eq!(kinds(r#"f"{'it\'s \x41'}""#)[0], formatted("{'it\\'s \\x41'}"));
        assert_eq!(kinds(r#"f"{d[\"a\nb\"]}""#)[0], formatted("{d[\"a\\nb\"]}"));
        // Inside the braces but in no text, as it always was.
        assert_eq!(kinds(r#"f"{d[\"a\"]:>5} \x22""#)[0], formatted("{d[\"a\"]:>5} \""));
        // A plain text knows no braces.
        assert_eq!(kinds(r#""\x7B{""#)[0], string("{{"));
    }

    #[test]
    fn inside_the_braces_an_escape_by_number_stands_in_a_text_only() {
        let said = "an escape stands in a text: inside the braces of an f-string, write the character itself";
        for source in [r#"f"{\x41}""#, r#"f"{x\x7D|""#, r#"f"{x:\x33}""#, r#"f"{x:\u{33}}""#] {
            assert_eq!(errors(source), vec![(said.to_string(), 1, 1 + source.find('\\').unwrap())], "{source}");
        }
        // In a text there, and outside the braces, it is a character.
        assert_eq!(kinds(r#"f"\x41{'\x41'}""#)[0], formatted("A{'\\x41'}"));
    }

    #[test]
    fn a_text_in_the_braces_that_was_read_twice_is_refused() {
        // Until 0.56 a text inside the braces was read twice: these gave
        // what the message says, and read once they give something else.
        for (inner, gave, one, other) in [
            (r"\\n", "a line end", r"\n", "a backslash and an `n`"),
            (r"\\t", "a tab", r"\t", "a backslash and a `t`"),
            (r"\\r", "a carriage return", r"\r", "a backslash and an `r`"),
            (r"\\\\", "one backslash", r"\\", "two backslashes"),
            (r#"\\\""#, "a quote", r#"\""#, "a backslash and a quote"),
            (r"\\\'", "a quote", r"\'", "a backslash and a quote"),
            (r"\\'", "a quote", r"\'", "a backslash and a quote"),
        ] {
            let source = format!("f\"{{f('a{inner}b')}}\"");
            let by_number = format!(r"\x5C{}", &inner[2..]).replace(r"\x5C\\", r"\x5C\x5C");
            let said = format!(
                "`{inner}` in a text inside the braces of an f-string was read twice until 0.56 and gave {gave}; \
                 it is read once now. For {gave} write `{one}`. For {other}, write the backslash as `\\x5C`: `{by_number}`"
            );
            assert_eq!(errors(&source), vec![(said, 1, 8)], "{source}");
        }
        // What 0.56 refused, or read the same, stays as it is read now.
        assert_eq!(kinds(r#"f"{f('a\\x41 \n')}""#)[0], formatted("{f('a\\\\x41 \\n')}"));
        assert!(lex(r#"f"{f('a\\b')}""#).is_ok());
        // A backslash by its number is read once: 0.56 refused `\x`.
        assert_eq!(kinds(r#"f"{dir + '\x5C'}""#)[0], formatted(r"{dir + '\x5C'}"));
    }

    #[test]
    fn a_quote_inside_the_braces_ends_the_f_string() {
        assert_eq!(
            errors(r#"print(f"{d["a"]}")"#),
            vec![("a `\"` inside the braces of an f-string ends the f-string. Write `'a'` there".to_string(), 1, 12)]
        );
        assert_eq!(errors(r#"f"{"ab":5}""#)[0].0, "a `\"` inside the braces of an f-string ends the f-string. Write `'ab'` there");
        assert_eq!(errors(r#"f'{d['a']}'"#)[0].0, "a `'` inside the braces of an f-string ends the f-string. Write `\"a\"` there");
        // What is glued on after it is not said again.
        assert_eq!(
            errors(r#"print(f"{"\x41"} {d["\u{7B}"]}")"#),
            vec![("a `\"` inside the braces of an f-string ends the f-string. Write `'a'` there".to_string(), 1, 10)]
        );
        // A brace left open at the end is the parser's to say.
        assert!(lex(r#"print(f"{x")"#).is_ok());
    }

    #[test]
    fn all_reported_errors_not_just_the_first() {
        assert_eq!(errors("$\n@\n`").len(), 3);
    }

    #[test]
    fn an_inline_block_is_taken_as_it_was_written() {
        // Everything between the first line and the `}` under it is
        // one token: the text, with the indentation its lines share
        // taken off, and nothing in it read as Zeno.
        let source = "let lib = inline c {\n    int f(void) {\n        return '}' + \"}\"[0]; // }\n    }\n\n    # not a comment of Zeno\n}\nprint(1)\n";
        let tokens = kinds(source);
        assert_eq!(
            tokens[..5],
            [
                TokenKind::Let,
                ident("lib"),
                TokenKind::Assign,
                TokenKind::Inline {
                    language: "c".to_string(),
                    text: "int f(void) {\n    return '}' + \"}\"[0]; // }\n}\n\n# not a comment of Zeno\n".to_string()
                },
                TokenKind::Newline,
            ]
        );
        assert_eq!(tokens[5], ident("print"));
        // The lines after it are counted as they are in the file.
        let all = lex(source).unwrap();
        assert_eq!((all[5].span.line, all[5].span.col), (8, 1));
        // A block further in ends at a `}` as far in as its own line.
        let nested = "function f() {\n    let m = inline python {\n        def g():\n            return {\n            }\n    }\n}\n";
        assert!(kinds(nested).contains(&TokenKind::Inline { language: "python".to_string(), text: "def g():\n    return {\n    }\n".to_string() }));
        // An empty block is a block.
        assert!(kinds("let m = inline c {\n}\n").contains(&TokenKind::Inline { language: "c".to_string(), text: String::new() }));
    }

    #[test]
    fn inline_is_a_name_wherever_it_does_not_open_a_block() {
        // `inline` is not a word of Zeno. It begins a block only with a
        // name and a `{` that ends the line after it, which nothing
        // else can be.
        assert_eq!(kinds("let inline = 3")[1], ident("inline"));
        assert_eq!(kinds("inline(c)")[0], ident("inline"));
        assert_eq!(kinds("if inline {\n}")[1], ident("inline"));
        assert_eq!(kinds("inline c { }")[0], ident("inline"));
        assert_eq!(kinds("for inline in c {\n}")[1], ident("inline"));
    }

    #[test]
    fn an_inline_block_that_does_not_end_says_how_one_ends() {
        let said = errors("let m = inline c {\n    int f(void);\n");
        assert_eq!(said.len(), 1);
        assert_eq!(
            said[0],
            (
                "this `inline c` block has no end. It ends at a line that holds only `}`, as far in as the line that opened it".to_string(),
                1,
                9
            )
        );
        // A line that is not further in than the first is where the
        // mistake is: a `}` in the wrong place, most often.
        let said = errors("function f() {\n    let m = inline c {\n        int f(void);\n  }\n}\n");
        assert_eq!(said.len(), 1);
        assert!(said[0].0.starts_with("this line of the `inline c` block is not further in than the line that opens the block."), "{said:?}");
        assert_eq!((said[0].1, said[0].2), (4, 3));
    }

    #[test]
    fn the_example_programs_lex_cleanly() {
        for (name, source) in [
            ("hello", include_str!("../examples/hello.zeno")),
            ("tour", include_str!("../examples/tour.zeno")),
            ("blink", include_str!("../examples/blink.zeno")),
            ("packet", include_str!("../examples/packet.zeno")),
            ("generics", include_str!("../examples/generics.zeno")),
        ] {
            if let Err(errors) = lex(source) {
                panic!("examples/{name}.zeno: {errors:?}");
            }
        }
    }

    /// The value of the one text in `source`, a `"""` text.
    fn long(source: &str) -> String {
        match &kinds(source)[3] {
            Str { value, lines: true, .. } => value.clone(),
            other => panic!("not a text over lines: {other:?}"),
        }
    }

    #[test]
    fn a_text_between_three_quotes_is_its_lines_without_the_margin() {
        // 119.1: the margin is the closing line's; one `\n` between lines.
        assert_eq!(long("let t = \"\"\"\n    one\n      two\n\n    three\n    \"\"\"\n"), "one\n  two\n\nthree");
        // No margin, and the closing line going on.
        assert_eq!(long("let t = \"\"\"\nleft\n\"\"\".upper()\n"), "left");
        assert_eq!(kinds("let t = \"\"\"\nleft\n\"\"\".upper()\n")[4], Dot);
        // Nothing between is the empty text; a blank line before the end
        // is a line end after the last line.
        assert_eq!(long("let t = \"\"\"\n    \"\"\"\n"), "");
        assert_eq!(long("let t = \"\"\"\n    a\n\n    \"\"\"\n"), "a\n");
        // Spaces and tabs at a line's end are not text, and taken off
        // before an escape is read; a blank line is an empty line.
        assert_eq!(long("let t = \"\"\"\n    a  \t\n     \n    b\\x20\\t  \n    \"\"\"\n"), "a\n\nb \t");
        // Every escape of a text is read; `"` and `""` stand for
        // themselves, and three are written with a backslash.
        assert_eq!(long("let t = \"\"\"\n    \\n\\t\\\"\\x41\\u{E9} \"a\" \"\" \\\"\"\"\n    \"\"\"\n"), "\n\t\"A\u{e9} \"a\" \"\" \"\"\"");
        // `#`, `{` and `}` are characters of a text that is not an f-string.
        assert_eq!(long("let t = \"\"\"\n    # {x} }\n    \"\"\"\n"), "# {x} }");
        // A `\` at a line's end joins the next line to it, spaces after
        // it aside; `\\` there is a backslash, and the line ends.
        assert_eq!(long("let t = \"\"\"\n    one \\   \n    two\n    \"\"\"\n"), "one two");
        assert_eq!(long("let t = \"\"\"\n    one \\\\\n    two\n    \"\"\"\n"), "one \\\ntwo");
        // A tab as the margin, compared character for character.
        assert_eq!(long("let t = \"\"\"\n\tone\n\t  two\n\t\"\"\"\n"), "one\n  two");
        // A lone carriage return is a character; one before a line end
        // is part of the line end, so a CRLF file gives the same text.
        assert_eq!(long("let t = \"\"\"\n    a\rb\n    \"\"\"\n"), "a\rb");
        let lf = "let t = \"\"\"\n    one \\\n    two\n      three\n\n    \"\"\"\nprint(t)\n";
        assert_eq!(long(&lf.replace('\n', "\r\n")), long(lf));
        assert_eq!(long(lf), "one two\n  three\n");
        // Three single quotes are what they were: texts in a row.
        assert!(matches!(kinds("let x = '''a'''\n")[3], Str { lines: false, .. }));
    }

    #[test]
    fn what_a_text_between_three_quotes_refuses_is_told_at_its_place() {
        let at = |source: &str| errors(source).into_iter().next().expect("an error");
        assert_eq!(
            at("let t = \"\"\" # note\n    a\n    \"\"\"\n"),
            ("the text begins on the next line: nothing may follow `\"\"\"` on its line, not even a comment".to_string(), 1, 13)
        );
        assert_eq!(
            at("let t = \"\"\"\n    a\n  b\n    \"\"\"\n"),
            ("this line begins left of the closing `\"\"\"`: every line of the text begins with the spaces before it".to_string(), 3, 3)
        );
        assert!(at("let t = \"\"\"\n\ta\n    \"\"\"\n").0.starts_with("this line has a tab where the closing `\"\"\"` has a space"));
        assert!(at("let t = \"\"\"\n    a\n\t\"\"\"\n").0.starts_with("this line has a space where the closing `\"\"\"` has a tab"));
        assert_eq!(
            at("let t = \"\"\"\n    a \\\n    \"\"\"\n"),
            ("a `\\` at the end of the last line joins it to nothing: the text ends on this line, so take the `\\` away".to_string(), 2, 7)
        );
        assert_eq!(
            at("let t = \"\"\"\n    a\"\"\"b\n    \"\"\"\n"),
            ("three quotes in a row inside a text are written `\\\"\"\"`: the text ends on a line of its own".to_string(), 2, 6)
        );
        assert_eq!(
            at("let t = \"\"\"\n    a\n"),
            ("this text has no closing line: it ends at a line that holds only spaces and `\"\"\"`, as far in as its lines".to_string(), 1, 9)
        );
        // An escape that is not one is told where it is, on its line.
        let (_, line, col) = at("let t = \"\"\"\n    a\n    b \\q\n    \"\"\"\n");
        assert_eq!((line, col), (3, 7));
        // A brace of an `f"""` closes on its line.
        assert!(at("let t = f\"\"\"\n    {1 +\n    2}\n    \"\"\"\n").0.starts_with("a `{` of an `f\"\"\"` closes on the line it opens on"));
    }

    #[test]
    fn an_f_string_over_lines_keeps_where_each_brace_stands() {
        // 119.2, 119.4, 119.11: a `"` inside the braces opens a text of
        // the expression, kept as written, read once by it; `{{` and `}}`
        // are braces of the text.
        let tokens = lex("let t = f\"\"\"\n    {a} {{b}}\n      {d[\"k\\n\"]:>4}\n    \"\"\"\n").unwrap();
        let Str { value, formatted: true, lines: true, braces } = &tokens[3].kind else { panic!("{:?}", tokens[3]) };
        assert_eq!(value, "{a} {{b}}\n  {d[\"k\\n\"]:>4}");
        assert_eq!(braces, &[Span { line: 2, col: 5 }, Span { line: 3, col: 7 }]);
        // A one-line f-string has none, as before.
        assert!(matches!(&kinds("let t = f\"{a}\"\n")[3], Str { braces, .. } if braces.is_empty()));
    }

    #[test]
    fn a_file_that_is_not_a_program_refuses_a_text_over_lines() {
        // 119.1: `zeno.board`, `zeno.package`, the lock and the index.
        let refused = lex_words("flags \"\"\"\n    -O2\n    \"\"\"\n", 0).unwrap_err();
        assert!(refused[0].message.starts_with("a text in this file is a word on its line"), "{}", refused[0].message);
        assert_eq!(
            lex_words("flags \"\"\"-O2\"\"\"\n", 0).unwrap_err()[0].message,
            "the text begins on the next line: nothing may follow `\"\"\"` on its line, not even a comment"
        );
        assert!(lex_words("flags \"-O2\"\n", 0).is_ok());
    }
}

/// A sign that is part of a name after its first letter, though Rust does
/// not call it alphanumeric: the joining sign (virama) and the vowel signs
/// of the scripts of India and South East Asia, as in `தமிழ்`, and the
/// combining marks (audit PARSER-8). The marks of punctuation in those
/// blocks, such as the danda, are not.
fn joins_a_name(c: char) -> bool {
    let n = c as u32;
    let indic = (0x0900..=0x0DFF).contains(&n) || (0x0E00..=0x0EFF).contains(&n) || (0x1000..=0x109F).contains(&n) || (0x1780..=0x17FF).contains(&n);
    let punctuation = matches!(n, 0x0964 | 0x0965 | 0x0970 | 0x0DF4 | 0x0E4F | 0x0E5A | 0x0E5B | 0x104A | 0x104B | 0x17D4..=0x17DA);
    let marks = (0x0300..=0x036F).contains(&n)
        || (0x1AB0..=0x1AFF).contains(&n)
        || (0x1DC0..=0x1DFF).contains(&n)
        || (0x20D0..=0x20FF).contains(&n)
        || (0xFE20..=0xFE2F).contains(&n)
        || n == 0x200C
        || n == 0x200D;
    (indic && !punctuation && !c.is_whitespace()) || marks
}

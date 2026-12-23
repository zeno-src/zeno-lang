/-
Reads the part of Zeno that is in the core from a `.zeno` file.

Nothing here is proved. What is outside the core is refused by name, so
a program is never read as another one on purpose; that the reading
agrees with Zeno's own is what the differential tests are for.
-/
namespace ZenoCore.Parse

inductive Tok where
  | int (n : Int)
  | str (s : String)
  /-- An f-string: text, and expressions as they are written. -/
  | fstr (ps : List (Bool × String))
  | name (s : String)
  | sym (s : String)
  | nl
  | eof
deriving BEq, Repr, Inhabited

structure Token where
  tok : Tok
  line : Nat
deriving Inhabited

def symbols : List String :=
  ["->", "**", "//", "<<", ">>", "==", "!=", "<=", ">=", "+=", "-=", "*=", "%=", "&=", "|=", "^=",
   "+", "-", "*", "/", "%", "&", "|", "^", "~", "<", ">", "=", "(", ")", "[", "]", "{", "}", ",",
   ":", "."]

def longSymbols : List String := ["//=", "<<=", ">>=", "**="]

partial def lex (src : String) : Except String (Array Token) := do
  let cs := src.toList.toArray
  let isName (c : Char) := c.isAlphanum || c == '_'
  let rec go (i line : Nat) (open_ : List Char) (out : Array Token) :
      Except String (Array Token) := do
    if h : i < cs.size then
      let c := cs[i]
      if c == '\n' then
        let out := match open_ with
          | '(' :: _ | '[' :: _ => out
          | _ => out.push ⟨.nl, line⟩
        go (i + 1) (line + 1) open_ out
      else if c.isWhitespace then go (i + 1) line open_ out
      else if c == '#' then
        let mut j := i
        while j < cs.size && cs[j]! != '\n' do j := j + 1
        go j line open_ out
      else if c.isDigit then
        let mut j := i
        let mut n := 0
        if c == '0' && (cs[i+1]?.getD ' ') == 'x' then
          j := i + 2
          let hex (c : Char) : Option Nat :=
            if c.isDigit then some (c.toNat - 48)
            else if 'a' ≤ c && c ≤ 'f' then some (c.toNat - 87)
            else if 'A' ≤ c && c ≤ 'F' then some (c.toNat - 55) else none
          while (hex (cs[j]?.getD ' ')).isSome || (cs[j]?.getD ' ') == '_' do
            if let some d := hex cs[j]! then n := n * 16 + d
            j := j + 1
        else
          while j < cs.size && (cs[j]!.isDigit || cs[j]! == '_') do
            if cs[j]! != '_' then n := n * 10 + (cs[j]!.toNat - 48)
            j := j + 1
        if (cs[j]?.getD ' ') == '.' && (cs[j+1]?.getD ' ').isDigit then
          throw s!"line {line}: outside the core: a float"
        if isName (cs[j]?.getD ' ') then throw s!"line {line}: outside the core: a number like this"
        go j line open_ (out.push ⟨.int n, line⟩)
      else if isName c then
        let mut j := i
        let mut s := ""
        while j < cs.size && isName cs[j]! do
          s := s.push cs[j]!
          j := j + 1
        if s == "f" && (cs[j]?.getD ' ') == '"' then
          let mut parts : List (Bool × String) := []
          let mut cur := ""
          j := j + 1
          while (cs[j]?.getD '"') != '"' do
            let d := cs[j]!
            let e := cs[j+1]?.getD ' '
            if d == '\n' then throw s!"line {line}: a text that does not end"
            else if (d == '{' || d == '}') && e == d then
              cur := cur.push d
              j := j + 2
            else if d == '{' then
              parts := (true, cur) :: parts
              cur := ""
              j := j + 1
              let mut depth := 0
              while depth > 0 || (cs[j]?.getD '}') != '}' do
                let d := cs[j]?.getD '"'
                if d == '"' then throw s!"line {line}: an expression in an f-string that does not end"
                if d == '{' then depth := depth + 1
                if d == '}' then depth := depth - 1
                if d == ':' then throw s!"line {line}: outside the core: a format"
                if d == '\\' then throw s!"line {line}: outside the core: this f-string"
                cur := cur.push (if d == '\'' then '"' else d)
                j := j + 1
              parts := (false, cur) :: parts
              cur := ""
              j := j + 1
            else if d == '\\' then
              match e with
              | 'n' => cur := cur.push '\n'
              | 't' => cur := cur.push '\t'
              | '"' => cur := cur.push '"'
              | '\\' => cur := cur.push '\\'
              | _ => throw s!"line {line}: outside the core: this escape in a text"
              j := j + 2
            else
              cur := cur.push d
              j := j + 1
          return ← go (j + 1) line open_ (out.push ⟨.fstr ((true, cur) :: parts).reverse, line⟩)
        go j line open_ (out.push ⟨.name s, line⟩)
      else if c == '"' then
        let mut j := i + 1
        let mut s := ""
        if (cs[j]?.getD ' ') == '"' && (cs[j+1]?.getD ' ') == '"' then
          throw s!"line {line}: outside the core: a text over several lines"
        while (cs[j]?.getD '"') != '"' do
          if cs[j]! == '\n' then throw s!"line {line}: a text that does not end"
          if cs[j]! == '\\' then
            j := j + 1
            match cs[j]?.getD ' ' with
            | 'n' => s := s.push '\n'
            | 't' => s := s.push '\t'
            | 'r' => s := s.push '\r'
            | '"' => s := s.push '"'
            | '\\' => s := s.push '\\'
            | _ => throw s!"line {line}: outside the core: this escape in a text"
          else s := s.push cs[j]!
          j := j + 1
        go (j + 1) line open_ (out.push ⟨.str s, line⟩)
      else
        let at_ (n : Nat) := String.ofList ((List.range n).filterMap fun k => cs[i+k]?)
        if longSymbols.contains (at_ 3) then
          go (i + 3) line open_ (out.push ⟨.sym (at_ 3), line⟩)
        else
          match symbols.find? (fun s => s == at_ s.length) with
          | some s =>
            let open_ := if s == "(" || s == "[" || s == "{" then c :: open_
              else if s == ")" || s == "]" || s == "}" then open_.drop 1 else open_
            go (i + s.length) line open_ (out.push ⟨.sym s, line⟩)
          | none => throw s!"line {line}: unexpected character {c}"
    else return (out.push ⟨.nl, line⟩).push ⟨.eof, line⟩
  go 0 1 [] #[]

inductive STy where
  | name (s : String)
  | opt (t : STy)
  | list (t : STy)
  | fn (ps : List STy) (r : Option STy)
deriving Inhabited, Repr

inductive SPat where
  | wild
  | name (s : String)
  | qual (e c : String)
  | int (n : Int)
  | range (a b : Int)
  | bool (b : Bool)
  | str (s : String)
  | none
  | case (e : Option String) (c : String) (ps : List SPat)
deriving Inhabited, Repr

mutual
inductive SE where
  | int (n : Int)
  | str (s : String)
  | bool (b : Bool)
  | none
  | name (s : String)
  | fstr (ps : List (Sum String SE))
  | list (es : List SE)
  | un (op : String) (e : SE)
  | bin (op : String) (a b : SE)
  | isNone (no : Bool) (e : SE)
  | call (f : SE) (args : List SE)
  | attr (e : SE) (f : String)
  | idx (a i : SE)
  | cond (c a b : SE)
  | mtch (e : SE) (arms : List (List SPat × Option SE × SE))
  | lam (ps : List (String × STy)) (r : Option STy) (body : List (Nat × SS))
inductive SS where
  | decl (kind : String) (x : String) (t : Option STy) (e : SE)
  | assign (target : SE) (op : String) (e : SE)
  | expr (e : SE)
  | ite (c : SE) (a b : List (Nat × SS))
  | while (c : SE) (b : List (Nat × SS))
  | for (x : String) (e : SE) (b : List (Nat × SS))
  | brk
  | cont
  | ret (e : Option SE)
  | raise (e : SE)
  | try (b : List (Nat × SS)) (hs : List (Option String × Option String × List (Nat × SS)))
  | func (f : String) (ps : List (String × STy)) (r : Option STy) (body : List (Nat × SS))
  | mtch (e : SE) (arms : List (List SPat × Option SE × List (Nat × SS)))
  | cls (c : String) (fs : List (String × STy))
  | enum (e : String) (cs : List (String × List STy))
end
instance : Inhabited SE := ⟨.none⟩
instance : Inhabited SS := ⟨.brk⟩

structure PS where
  toks : Array Token
  pos : Nat := 0

abbrev P := StateT PS (Except String)

def peek : P Tok := do let s ← get; return (s.toks[s.pos]?.getD ⟨.eof, 0⟩).tok
def peek2 : P Tok := do let s ← get; return (s.toks[s.pos+1]?.getD ⟨.eof, 0⟩).tok
def lineNo : P Nat := do let s ← get; return (s.toks[s.pos]?.getD ⟨.eof, 0⟩).line
def advance : P Unit := modify fun s => { s with pos := s.pos + 1 }
def bad (m : String) : P α := do throw s!"line {← lineNo}: {m}"
def outside (m : String) : P α := bad s!"outside the core: {m}"
def isSym (s : String) : P Bool := do return (← peek) == .sym s
def isWord (s : String) : P Bool := do return (← peek) == .name s
def eat (s : String) : P Bool := do if ← isSym s then advance; return true else return false
def eatWord (s : String) : P Bool := do if ← isWord s then advance; return true else return false
def need (s : String) : P Unit := do unless ← eat s do bad s!"expected `{s}`, found {repr (← peek)}"
def needWord (s : String) : P Unit := do unless ← eatWord s do bad s!"expected `{s}`"
partial def skipNl : P Unit := do if (← peek) == .nl then advance; skipNl

def keywords : List String :=
  ["let", "var", "const", "function", "return", "if", "else", "while", "for", "in", "break",
   "continue", "match", "case", "class", "enum", "interface", "implements", "import", "from",
   "try", "except", "raise", "raises", "true", "false", "none", "and", "or", "not", "is", "test",
   "take", "owned", "extern", "packed", "unsafe", "inline", "wait", "private", "to"]

def ident : P String := do
  match ← peek with
  | .name s => if keywords.contains s && s != "to" && s != "test" then bad s!"`{s}` where a name is expected"
               else advance; return s
  | t => bad s!"expected a name, found {repr t}"

/-- What may stand between two parts of a `,` list. -/
partial def sepBy (close : String) (p : P α) : P (List α) := do
  let rec go (acc : List α) : P (List α) := do
    skipNl
    if ← eat close then return acc.reverse
    let a ← p
    skipNl
    if ← eat "," then go (a :: acc)
    else need close; return (a :: acc).reverse
  go []

mutual
partial def ty : P STy := do
  let t ← ty1
  if (← isWord "or") then
    advance; needWord "none"; return .opt t
  return t
partial def ty1 : P STy := do
  if ← eat "(" then
    let t ← ty
    if ← isSym "," then outside "several values"
    need ")"; return t
  if ← eatWord "function" then
    need "("
    let ps ← sepBy ")" ty
    let r ← if ← eat "->" then some <$> ty1 else pure none
    if ← isWord "raises" then outside "a function type that says what it raises"
    return .fn ps r
  if ← eatWord "take" then outside "`take`"
  if ← eatWord "none" then return .name "none"
  let n ← ident
  if n == "list" then
    need "["; let t ← ty; need "]"; return .list t
  if ← isSym "[" then outside s!"the type `{n}[..]`"
  if ← isSym "." then outside "a name of another file"
  return .name n
end

/-- A function's parameters, what it gives and what it raises. -/
partial def heading : P (List (String × STy) × Option STy) := do
  need "("
  let ps ← sepBy ")" do
    let x ← ident
    unless ← eat ":" do outside "a parameter with no type"
    let t ← ty
    if ← isSym "=" then outside "a default"
    return (x, t)
  let r ← if ← eat "->" then some <$> ty else pure none
  if ← eatWord "raises" then
    let _ ← ident
    while ← eat "," do let _ ← ident
  return (ps, r)

def sint : P Int := do
  let neg ← eat "-"
  match ← peek with
  | .int n => advance; return if neg then -n else n
  | _ => outside "this pattern"

mutual
partial def pat : P SPat := do
  match ← peek with
  | .str s => advance; return .str s
  | .int _ | .sym "-" =>
    let a ← sint
    if ← eatWord "to" then return .range a (← sint)
    return .int a
  | .name "_" => advance; return .wild
  | .name "true" => advance; return .bool true
  | .name "false" => advance; return .bool false
  | .name "none" => advance; return .none
  | .name _ =>
    let a ← ident
    let (e, c) ← if ← eat "." then pure (some a, ← ident) else pure (none, a)
    if ← eat "(" then return .case e c (← sepBy ")" pat)
    match e with
    | some e => return .qual e c
    | none => return .name c
  | _ => bad "a pattern is expected"

partial def pats : P (List SPat) := do
  let p ← pat
  if ← eat "," then return p :: (← pats)
  return [p]

partial def expr : P SE := orE

partial def orE : P SE := do
  let mut a ← andE
  while ← eatWord "or" do a := .bin "or" a (← andE)
  return a
partial def andE : P SE := do
  let mut a ← notE
  while ← eatWord "and" do a := .bin "and" a (← notE)
  return a
partial def notE : P SE := do
  if ← eatWord "not" then return .un "not" (← notE)
  cmpE
partial def cmpE : P SE := do
  let a ← binE 0
  match ← peek with
  | .sym s =>
    if ["==", "!=", "<", "<=", ">", ">="].contains s then
      advance
      let b ← binE 0
      match ← peek with
      | .sym t => if ["==", "!=", "<", "<=", ">", ">="].contains t then outside "comparisons in a chain"
      | .name t => if t == "is" || t == "in" then outside "comparisons in a chain"
      | _ => pure ()
      return .bin s a b
    else return a
  | .name "is" =>
    advance
    let no ← eatWord "not"
    needWord "none"
    return .isNone no a
  | .name "in" => outside "`in`"
  | .name "not" => outside "`not in`"
  | _ => return a

partial def binE (level : Nat) : P SE := do
  let ops := [["|"], ["^"], ["&"], ["<<", ">>"], ["+", "-"], ["*", "/", "//", "%"]]
  match ops[level]? with
  | none => unE
  | some ops => do
    let mut a ← binE (level + 1)
    repeat
      match ← peek with
      | .sym s =>
        if ops.contains s then
          if s == "/" then outside "`/`, which gives a float"
          advance
          a := .bin s a (← binE (level + 1))
        else break
      | _ => break
    return a

partial def unE : P SE := do
  if ← eat "-" then
    match ← peek with
    | .int n =>
      -- `-5` is a number; `-2 ** 2` is not in the core.
      match ← peek2 with
      | .sym "**" => outside "`**`"
      | .sym "." | .sym "[" | .sym "(" => return .un "-" (← unE)
      | _ => advance; return .int (-n)
    | _ => return .un "-" (← unE)
  if ← eat "~" then return .un "~" (← unE)
  let a ← postE (← atomE)
  if ← isSym "**" then outside "`**`"
  return a

partial def postE (a : SE) : P SE := do
  if ← eat "(" then
    let args ← sepBy ")" do
      match ← peek, ← peek2 with
      | .name _, .sym "=" => outside "a named argument"
      | _, _ => expr
    postE (.call a args)
  else if ← eat "[" then
    let i ← expr
    if ← isSym ":" then outside "a slice"
    need "]"
    postE (.idx a i)
  else if ← eat "." then postE (.attr a (← ident))
  else return a

partial def atomE : P SE := do
  match ← peek with
  | .int n => advance; return .int n
  | .str s => advance; return .str s
  | .fstr ps =>
    advance
    let l ← lineNo
    let ps ← ps.mapM fun (text, s) => do
      if text then return .inl s
      let toks ← match lex s with
        | .ok t => pure t
        | .error m => throw m
      match (do let e ← expr; skipNl; return (e, ← peek)).run' { toks } with
      | .ok (e, .eof) => return .inr e
      | .ok _ => throw s!"line {l}: this expression in an f-string"
      | .error m => throw m
    return .fstr ps
  | .sym "(" => advance; let e ← expr; need ")"; return e
  | .sym "[" =>
    advance
    skipNl
    if ← isSym ":" then outside "a dict"
    if ← eat "]" then return .list []
    let e ← expr
    if ← isWord "for" then outside "a comprehension"
    if ← isSym ":" then outside "a dict"
    skipNl
    if ← eat "," then return .list (e :: (← sepBy "]" expr))
    need "]"; return .list [e]
  | .name "true" => advance; return .bool true
  | .name "false" => advance; return .bool false
  | .name "none" => advance; return .none
  | .name "take" => outside "`take`"
  | .name "if" =>
    advance
    condE
  | .name "match" =>
    advance
    let e ← expr
    return .mtch e (← arms (do let e ← expr; skipNl; need "}"; return e))
  | .name "function" =>
    advance
    let (ps, r) ← heading
    return .lam ps r (← block)
  | .name _ => return .name (← ident)
  | t => bad s!"a value is expected, found {repr t}"

partial def condE : P SE := do
  let c ← expr
  need "{"; skipNl; let a ← expr; skipNl; need "}"
  needWord "else"
  if ← eatWord "if" then return .cond c a (← condE)
  need "{"; skipNl; let b ← expr; skipNl; need "}"
  return .cond c a b

/-- The cases of a `match`; `body` reads what is after the `{` of one. -/
partial def arms (body : P α) : P (List (List SPat × Option SE × α)) := do
  need "{"
  let rec go (acc : List (List SPat × Option SE × α)) : P (List (List SPat × Option SE × α)) := do
    skipNl
    if ← eat "}" then return acc.reverse
    needWord "case"
    let ps ← pats
    let g ← if ← eatWord "if" then some <$> expr else pure none
    need "{"; skipNl
    let b ← body
    go ((ps, g, b) :: acc)
  go []

partial def block : P (List (Nat × SS)) := do need "{"; stmts

/-- Statements, up to the `}` that ends them. -/
partial def stmts : P (List (Nat × SS)) := do
  let rec go (acc : List (Nat × SS)) : P (List (Nat × SS)) := do
    skipNl
    if ← eat "}" then return acc.reverse
    if (← peek) == .eof then bad "a `{` that is not closed"
    let l ← lineNo
    let s ← stmt
    unless (← peek) == .nl || (← isSym "}") do bad "expected the end of the line"
    go ((l, s) :: acc)
  go []

partial def stmt : P SS := do
  match ← peek with
  | .name "let" | .name "var" | .name "const" =>
    let k := match ← peek with | .name s => s | _ => ""
    advance
    let x ← ident
    if ← isSym "," then outside "several values"
    let t ← if ← eat ":" then some <$> ty else pure none
    need "="
    return .decl k x t (← expr)
  | .name "if" => advance; ifS
  | .name "while" => advance; let c ← expr; return .while c (← block)
  | .name "for" =>
    advance
    let x ← ident
    if ← isSym "," then outside "`for` with two names"
    needWord "in"
    let e ← expr
    return .for x e (← block)
  | .name "break" => advance; return .brk
  | .name "continue" => advance; return .cont
  | .name "return" =>
    advance
    if (← peek) == .nl || (← isSym "}") then return .ret none
    let e ← expr
    if ← isSym "," then outside "several values"
    return .ret (some e)
  | .name "raise" => advance; return .raise (← expr)
  | .name "try" =>
    advance
    let b ← block
    let rec go (acc : List (Option String × Option String × List (Nat × SS))) :
        P (List (Option String × Option String × List (Nat × SS))) := do
      if ← eatWord "except" then
        let k ← if ← isSym "{" then pure none else some <$> ident
        let x ← if ← eatWord "as" then some <$> ident else pure none
        let h ← block
        go ((k, x, h) :: acc)
      else return acc.reverse
    let hs ← go []
    if hs.isEmpty then bad "a `try` with no `except`"
    return .try b hs
  | .name "function" =>
    if (← peek2) == .sym "(" then exprS
    else
      advance
      let f ← ident
      if ← isSym "[" then outside "a generic function"
      let (ps, r) ← heading
      return .func f ps r (← block)
  | .name "match" =>
    advance
    let e ← expr
    return .mtch e (← arms stmts)
  | .name "class" =>
    advance
    let c ← ident
    if ← isSym "[" then outside "a generic class"
    if ← isWord "implements" then outside "an interface"
    if ← isWord "is" then outside "an interface"
    need "{"
    let rec goF (acc : List (String × STy)) : P (List (String × STy)) := do
      skipNl
      if ← eat "}" then return acc.reverse
      if ← isWord "function" then outside "a method"
      let f ← ident
      unless ← eat ":" do outside "a field with no type"
      let t ← ty
      if ← isSym "=" then outside "a default"
      unless (← peek) == .nl || (← isSym "}") do bad "expected the end of the line"
      goF ((f, t) :: acc)
    return .cls c (← goF [])
  | .name "enum" =>
    advance
    let e ← ident
    if ← isSym "[" then outside "a generic enum"
    need "{"
    let rec goC (acc : List (String × List STy)) : P (List (String × List STy)) := do
      skipNl
      if ← eat "}" then return acc.reverse
      let c ← ident
      if ← isSym "=" then outside "a number for a case"
      let ts ← if ← eat "(" then
          sepBy ")" (do let _ ← ident; need ":"; ty)
        else pure []
      unless (← peek) == .nl || (← isSym "}") do bad "expected the end of the line"
      goC ((c, ts) :: acc)
    return .enum e (← goC [])
  | .name s =>
    if ["import", "from", "interface", "test", "owned", "packed", "unsafe", "inline", "wait",
        "private", "extern", "strict"].contains s && !((← peek2) == .sym "=" || (← peek2) == .sym "(") then
      outside s!"`{s}`"
    exprS
  | _ => exprS

partial def exprS : P SS := do
  let e ← expr
  match ← peek with
  | .sym s =>
    if ["=", "+=", "-=", "*=", "//=", "%=", "&=", "|=", "^=", "<<=", ">>=", "**="].contains s then
      advance
      if s == "**=" then outside "`**`"
      return .assign e s (← expr)
    if s == "," then outside "several values"
    return .expr e
  | _ => return .expr e

partial def ifS : P SS := do
  let c ← expr
  let a ← block
  if ← eatWord "else" then
    if ← isWord "if" then
      let l ← lineNo
      advance
      return .ite c a [(l, ← ifS)]
    return .ite c a (← block)
  return .ite c a []
end

partial def program : P (List (Nat × SS)) := do
  let rec go (acc : List (Nat × SS)) : P (List (Nat × SS)) := do
    skipNl
    if (← peek) == .eof then return acc.reverse
    let l ← lineNo
    let s ← stmt
    unless (← peek) == .nl do bad "expected the end of the line"
    go ((l, s) :: acc)
  go []

def parse (src : String) : Except String (List (Nat × SS)) := do
  let toks ← lex src
  (program.run' { toks })

end ZenoCore.Parse

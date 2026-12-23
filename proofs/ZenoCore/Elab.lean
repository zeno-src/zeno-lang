/-
From what `Parse` read to a program of the core: which variable a name
is, what type a written list or choice has, and which reads of a
variable rely on an earlier test for `none`.

Nothing here is proved, and nothing needs to be for the program that
comes out to be safe: `Check` looks at it afterwards. What is trusted is
that this is the program the `.zeno` file says (docs/proofs.md).
-/
import ZenoCore.Syntax
import ZenoCore.Typing
import ZenoCore.Check
import ZenoCore.Parse
namespace ZenoCore.Elab
open Parse (SE SS SPat STy parse)

/-- What earlier lines say of a variable of type `t or none`. -/
inductive Fact where
  | open_ | known | isNone
deriving BEq, Inhabited

structure Var where
  name : String
  mu : Bool := false
  const : Bool := false
  t : Ty
  fact : Fact := .open_
  id : Nat
deriving Inhabited

structure Scope where
  vars : List Var := []
  /-- Functions this block declares further down. -/
  later : List String := []
deriving Inhabited

structure ES where
  scopes : List Scope := []
  next : Nat := 0
  line : Nat := 0

abbrev E := StateT ES (Except String)

structure Ctxt where
  D : Decls
  ret : Option Ty := none
  loop : Bool := false

def bad (m : String) : E α := do throw s!"line {(← get).line}: {m}"
def outside (m : String) : E α := bad s!"outside the core: {m}"

def kinds : List String :=
  ["ValueError", "IndexError", "KeyError", "ZeroDivisionError", "OverflowError", "Error"]

def builtins : List String := ["print", "len", "str", "range", "int", "float", "bool"] ++ kinds

partial def ty (D : Decls) : STy → E Ty
  | .name "int" => return .int
  | .name "bool" => return .bool
  | .name "str" => return .str
  | .name "none" => return .none
  | .name "Error" => return .err
  | .name n =>
    if (D.cls n).isSome then return .obj n
    else if (D.enum n).isSome then return .enum n
    else outside s!"the type `{n}`"
  | .opt t => do
    match ← ty D t with
    | .opt _ | .none => outside "this `or none`"
    | t => return .opt t
  | .list t => return .list (← ty D t)
  | .fn ps r => do
    let r ← match r with | some r => ty D r | none => pure .none
    return .fn (← ps.mapM (ty D)) r

/-! ### Scopes and facts -/

def find (x : String) : E (Option Var) := do
  for sc in (← get).scopes do
    match sc.vars.find? (·.name == x) with
    | some v => return some v
    | none =>
      if sc.later.contains x then
        outside s!"`{x}` is used above its line, past something else declared between"
  return none

def declare (x : String) (t : Ty) (mu const : Bool := false) : E Unit := do
  let s ← get
  match s.scopes with
  | [] => bad "no scope"
  | sc :: rest =>
    if sc.vars.any (·.name == x) || sc.later.contains x then
      bad s!"`{x}` is declared twice in one block"
    let v : Var := { name := x, mu, const, t, id := s.next }
    set { s with scopes := { sc with vars := v :: sc.vars } :: rest, next := s.next + 1 }

def mapVars (f : Var → Var) : E Unit := modify fun s =>
  { s with scopes := s.scopes.map fun sc => { sc with vars := sc.vars.map f } }

def setFact (id : Nat) (f : Fact) : E Unit :=
  mapVars fun v => if v.id == id then { v with fact := f } else v

abbrev Facts := List (Nat × Fact)

def facts : E Facts := return (← get).scopes.flatMap fun sc => sc.vars.map fun v => (v.id, v.fact)

def setFacts (fs : Facts) : E Unit :=
  mapVars fun v => { v with fact := (fs.lookup v.id).getD v.fact }

/-- What holds after either of two ways here. -/
def bothFacts (a b : Facts) : Facts :=
  a.map fun (i, f) => (i, if b.lookup i == some f then f else .open_)

/-- A scope of its own for `m`. -/
def inScope (later : List String) (m : E α) : E α := do
  modify fun s => { s with scopes := { later } :: s.scopes }
  let a ← m
  modify fun s => { s with scopes := s.scopes.drop 1 }
  return a

mutual
partial def assignedS : SS → List String
  | .assign (.name x) _ e => x :: assignedE e
  | .assign a _ e => assignedE a ++ assignedE e
  | .decl _ _ _ e | .expr e | .raise e => assignedE e
  | .ret (some e) => assignedE e
  | .ite c a b => assignedE c ++ assigned a ++ assigned b
  | .while c b => assignedE c ++ assigned b
  | .for _ e b => assignedE e ++ assigned b
  | .try b hs => assigned b ++ hs.flatMap (assigned ·.2.2)
  | .func _ _ _ b => assigned b
  | .mtch e arms => assignedE e ++ arms.flatMap (assigned ·.2.2)
  | _ => []
partial def assigned (b : List (Nat × SS)) : List String := b.flatMap (assignedS ·.2)
partial def assignedE : SE → List String
  | .lam _ _ b => assigned b
  | .list es => es.flatMap assignedE
  | .fstr ps => ps.flatMap fun p => match p with | .inr e => assignedE e | _ => []
  | .un _ e | .isNone _ e | .attr e _ => assignedE e
  | .bin _ a b | .idx a b => assignedE a ++ assignedE b
  | .call f es => assignedE f ++ es.flatMap assignedE
  | .cond a b c => assignedE a ++ assignedE b ++ assignedE c
  | .mtch e arms => assignedE e ++ arms.flatMap fun a => assignedE a.2.2
  | _ => []
end

/-- A part that may run any number of times, or stop anywhere, may have
changed what it assigns. -/
def forget (xs : List String) : E Unit := do
  for x in xs do
    for sc in (← get).scopes do
      if let some v := sc.vars.find? (·.name == x) then setFact v.id .open_

/-! ### Types that come together -/

def join (a b : Ty) : Option Ty :=
  if fits a b then some b
  else if fits b a then some a
  else if Ty.same a .none then some (.opt b)
  else if Ty.same b .none then some (.opt a)
  else none

def exps : List Exp → Exps
  | [] => .nil
  | e :: es => .cons e (exps es)
def blockOf : List Stmt → Block
  | [] => .nil
  | s :: b => .cons s (blockOf b)
def patsOf : List Pat → Pats
  | [] => .nil
  | p :: ps => .cons p (patsOf ps)

/-! ### Patterns -/

partial def pat (D : Decls) (t : Ty) (noneDone : Bool) (p : SPat) :
    E (Pat × List (String × Ty)) := do
  match t with
  | .opt t' =>
    match p with
    | .none => return (.none, [])
    | .wild => return (.wild, [])
    | .name x =>
      let (q, B) ← pat D t' false p
      match q with
      | .bind _ => if noneDone then return (.known q, B) else return (.bind x, [(x, t)])
      | _ => return (.known q, B)
    | _ => let (q, B) ← pat D t' false p; return (.known q, B)
  | _ =>
    let theCase (c : String) (ps : List SPat) : E (Pat × List (String × Ty)) := do
      match t with
      | .enum e =>
        match (D.enum e).bind (caseTys · c) with
        | none => bad s!"`{c}` is no case of `{e}`"
        | some ts =>
          if ts.length != ps.length then bad s!"`{c}` carries {ts.length} values"
          let qs ← (ts.zip ps).mapM fun (t, p) => pat D t false p
          return (.case c (patsOf (qs.map (·.1))), qs.flatMap (·.2))
      | _ => bad "a case of an enum for another type"
    let ofTy (u : Ty) : E Unit := unless Ty.same t u do bad "a pattern of another type"
    match p with
    | .none => bad "a `case none` for what is never `none`"
    | .int _ | .range .. => ofTy .int
    | .bool _ => ofTy .bool
    | .str _ => ofTy .str
    | _ => pure ()
    match p with
    | .wild => return (.wild, [])
    | .none => return (.none, [])
    | .int n => return (.int n, [])
    | .range a b => if a > b then bad "this range is empty" else return (.range a b, [])
    | .bool b => return (.bool b, [])
    | .str s => return (.str s, [])
    | .qual e c =>
      match t with
      | .enum e' => if e == e' then theCase c [] else bad "a case of another enum"
      | _ => outside "this pattern"
    | .case (some e) c ps =>
      match t with
      | .enum e' => if e == e' then theCase c ps else bad "a case of another enum"
      | _ => outside "this pattern"
    | .case none c ps => theCase c ps
    | .name x =>
      let v ← find x
      let isCase := match t with
        | .enum e => ((D.enum e).bind (caseTys · x)).isSome
        | _ => false
      if isCase then
        if v.isSome then bad s!"`{x}` is a case and another name too"
        theCase x []
      else
        if let some v := v then if v.const then outside "a `const` in a case"
        return (.bind x, [(x, t)])

/-! ### Expressions -/

def intOps : List (String × BinOp) :=
  [("+", .add), ("-", .sub), ("*", .mul), ("//", .div), ("%", .mod), ("&", .band), ("|", .bor),
   ("^", .bxor), ("<<", .shl), (">>", .shr)]
def cmpOps : List (String × CmpOp) := [("<", .lt), ("<=", .le), (">", .gt), (">=", .ge)]

/-- What a condition says when it is true, and when it is false. -/
partial def narrow : SE → E (List (Nat × Fact) × List (Nat × Fact))
  | .isNone no (.name x) => do
    match ← find x with
    | some v =>
      match v.t with
      | .opt _ =>
        let a := [(v.id, Fact.isNone)]
        let b := [(v.id, Fact.known)]
        return if no then (b, a) else (a, b)
      | _ => return ([], [])
    | none => return ([], [])
  | .un "not" e => do let (a, b) ← narrow e; return (b, a)
  | .bin "and" a b => do return ((← narrow a).1 ++ (← narrow b).1, [])
  | .bin "or" a b => do return ([], (← narrow a).2 ++ (← narrow b).2)
  | _ => return ([], [])

def learn (fs : List (Nat × Fact)) : E Unit := for (i, f) in fs do setFact i f

mutual

partial def expr (C : Ctxt) (want : Option Ty) (e : SE) : E (Exp × Ty) := do
  match e with
  | .int n => if inRange n then return (.int n, .int) else bad "a number too big for an int"
  | .str s => return (.str s, .str)
  | .bool b => return (.bool b, .bool)
  | .none => return (.none, .none)
  | .name x =>
    match ← find x with
    | some v =>
      match v.t, v.fact with
      | .opt t, .known => return (.known x, t)
      | .opt _, .isNone => outside s!"`{x}` where it is known to be `none`"
      | t, _ => return (.var x, t)
    | none => theCase C none x []
  | .attr (.name m) c =>
    if (← find m).isNone && (C.D.enum m).isSome then theCase C (some m) c []
    else field C (.name m) c
  | .attr a f => field C a f
  -- Each part is turned into text when its turn comes.
  | .fstr ps =>
    let ps ← ps.mapM fun p => match p with
      | .inl s => pure (Exp.str s)
      | .inr e => do
        let (e, t) ← expr C none e
        match t with
        | .str => pure e
        | _ => if t.plain then pure (.show e) else outside "this in an f-string"
    match ps with
    | [] => return (.str "", .str)
    | p :: ps => return (ps.foldl .scat p, .str)
  | .list es =>
    let item := match want with
      | some (.list t) => some t
      | some (.opt (.list t)) => some t
      | _ => none
    let ps ← es.mapM (expr C item)
    let t ← match item with
      | some t =>
        if ps.all (fun p => fits p.2 t) then pure t else bad "an item of another type"
      | none =>
        match ps with
        | [] => outside "`[]` where nothing says its type"
        | p :: ps =>
          let mut t := p.2
          for q in ps do
            match join t q.2 with
            | some u => t := u
            | none => bad "items of two types"
          match t with
          | .none => outside "a list of `none`"
          | _ => pure t
    return (.list t (exps (ps.map (·.1))), .list t)
  | .un "-" a => return (.neg (← the C .int a), .int)
  | .un "~" a => return (.bnot (← the C .int a), .int)
  | .un "not" a => return (.not (← the C .bool a), .bool)
  | .un _ _ => outside "this operator"
  | .isNone no a =>
    match a with
    | .name x =>
      match ← find x with
      | some v =>
        match v.t, v.fact with
        | .opt _, .isNone => outside s!"a test of `{x}` where it is known to be `none`"
        | .opt _, _ => return (.isNone no (.var x), .bool)
        | _, _ => bad "this is never `none`"
      | none => bad "this is never `none`"
    | _ =>
      let (a, t) ← expr C none a
      match t with
      | .opt _ => return (.isNone no a, .bool)
      | _ => bad "this is never `none`"
  | .bin "and" a b =>
    let ea ← the C .bool a
    let before ← facts
    learn (← narrow a).1
    let eb ← the C .bool b
    setFacts before
    return (.and ea eb, .bool)
  | .bin "or" a b =>
    let ea ← the C .bool a
    let before ← facts
    learn (← narrow a).2
    let eb ← the C .bool b
    setFacts before
    return (.or ea eb, .bool)
  | .bin op a b => do
    -- A written `[]` or `none` takes its type from the other side.
    let bare := match a with | .list _ => true | _ => false
    let ((a, t), (b, u)) ← if bare then do
        let r ← expr C none b
        let l ← expr C (some r.2) a
        pure (l, r)
      else do
        let l ← expr C none a
        let r ← expr C (some l.2) b
        pure (l, r)
    if op == "==" || op == "!=" then
      if Ty.same t .none || Ty.same u .none then bad "`none` is tested for with `is`"
      if canEq t u then return (.eq (op == "!=") a b, .bool) else bad "these are never equal"
    match t, u with
    | .int, .int =>
      match intOps.lookup op, cmpOps.lookup op with
      | some o, _ => return (.bin o a b, .int)
      | _, some o => return (.cmp o a b, .bool)
      | _, _ => outside "this operator"
    | .str, .str =>
      match op, cmpOps.lookup op with
      | "+", _ => return (.scat a b, .str)
      | _, some o => return (.scmp o a b, .bool)
      | _, _ => bad "this operator on text"
    | .list t, .list u =>
      if op == "+" && Ty.same t u then return (.lcat a b, .list t)
      else outside "this operator on lists"
    | _, _ => bad s!"`{op}` on these two types"
  | .idx a i =>
    let (a, t) ← expr C none a
    let i ← the C .int i
    match t with
    | .list t => return (.index a i, t)
    | _ => outside "`[ ]` on this"
  | .cond c a b =>
    let ec ← the C .bool c
    let before ← facts
    let (yes, no) ← narrow c
    learn yes
    let (ea, t) ← expr C want a
    setFacts before
    learn no
    let (eb, u) ← expr C want b
    setFacts before
    let t ← oneType want [t, u]
    return (.cond t ec ea eb, t)
  | .mtch e arms =>
    let (e, u) ← expr C none e
    let before ← facts
    let mut out := []
    let mut ts := []
    let mut noneDone := false
    for (ps, g, body) in arms do
      let (qs, B) ← alts C.D u noneDone ps out.length
      let ((g', e'), t) ← inScope [] do
        for (x, t) in B do declare x t
        let g' ← match g with
          | some g => do
            let r ← the C .bool g
            learn (← narrow g).1
            pure r
          | none => pure (.bool true)
        let (e', t) ← expr C want body
        return ((g', e'), t)
      setFacts before
      if g.isNone && qs.any Pat.isNone then noneDone := true
      if g.isSome && g'.isTrue then outside "a test that is `true`"
      out := (qs, g', e') :: out
      ts := t :: ts
    let t ← oneType want ts.reverse
    let arms := out.foldl (fun r (qs, g, e) => EArms.cons (patsOf qs) g e r) .nil
    unless covers C.D u arms.pats do bad "a value has no case"
    return (.mtch t e arms, t)
  | .lam ps r body =>
    let ps ← ps.mapM fun (x, t) => return (x, ← ty C.D t)
    let r ← match r with | some r => ty C.D r | none => pure .none
    let body ← funcBody C ps r body
    return (.lam ps r body, .fn (ps.map (·.2)) r)
  | .call f args => call C want f args

/-- The type of several values of which one is taken. -/
partial def oneType (want : Option Ty) (ts : List Ty) : E Ty := do
  let joined := match ts with
    | [] => none
    | t :: ts => ts.foldl (fun a t => a.bind (join · t)) (some t)
  match joined, want with
  | some t, some w => if fits t w || !ts.all (fits · w) then return t else return w
  | some t, none => return t
  | none, some w => if ts.all (fits · w) then return w else bad "values of two types"
  | none, none => bad "values of two types"

partial def alts (D : Decls) (u : Ty) (noneDone : Bool) (ps : List SPat) (_ : Nat) :
    E (List Pat × List (String × Ty)) := do
  let qs ← ps.mapM (pat D u noneDone)
  match qs with
  | [(q, B)] =>
    if (B.map (·.1)).eraseDups.length != B.length then bad "one name twice in a pattern"
    return ([q], B)
  | _ =>
    if qs.any (fun q => !q.2.isEmpty) then bad "a case of several patterns gives no names"
    return (qs.map (·.1), [])

/-- A value of exactly this type. -/
partial def the (C : Ctxt) (t : Ty) (e : SE) : E Exp := do
  let (e, u) ← expr C (some t) e
  if Ty.same t u then return e else bad s!"a value of another type: {repr u} for {repr t}"

/-- A value that may go where this type is wanted. -/
partial def fit (C : Ctxt) (t : Ty) (e : SE) : E Exp := do
  let (e, u) ← expr C (some t) e
  if fits u t then return e else bad s!"a value of another type: {repr u} for {repr t}"

partial def field (C : Ctxt) (a : SE) (f : String) : E (Exp × Ty) := do
  let (a, t) ← expr C none a
  match t with
  | .err =>
    if f == "message" then return (.msgOf a, .str)
    if f == "kind" then return (.kindOf a, .str)
    bad "an error has `kind` and `message`"
  | .obj c =>
    match (C.D.cls c).bind (fieldTy · f) with
    | some t => return (.field a f, t)
    | none => bad s!"`{c}` has no field `{f}`"
  | _ => outside s!"`.{f}` on this"

partial def theCase (C : Ctxt) (e : Option String) (c : String) (args : List SE) :
    E (Exp × Ty) := do
  let found := C.D.enums.filterMap fun (d, cs) =>
    if e.isNone || e == some d then (caseTys cs c).map fun ts => (d, ts) else none
  match found with
  | [(d, ts)] =>
    if ts.length != args.length then outside s!"`{c}` with other than {ts.length} values"
    let args ← (ts.zip args).mapM fun (t, a) => fit C t a
    return (.case d c (exps args), .enum d)
  | [] => if builtins.contains c then outside s!"`{c}` used this way" else outside s!"the name `{c}`"
  | _ => outside s!"`{c}` is a case of two enums"

partial def call (C : Ctxt) (_want : Option Ty) (f : SE) (args : List SE) : E (Exp × Ty) := do
  let value (f : SE) : E (Exp × Ty) := do
    let (f, t) ← expr C none f
    match t with
    | .fn ts r =>
      if ts.length != args.length then bad "another number of arguments"
      let args ← (ts.zip args).mapM fun (t, a) => fit C t a
      return (.call f (exps args), r)
    | _ => bad "this is no function"
  match f with
  | .name n =>
    if (← find n).isSome then value f
    else match n, args with
    | "len", [a] =>
      let (a, t) ← expr C none a
      match t with
      | .str | .list _ => return (.len a, .int)
      | _ => outside "`len` of this"
    | "str", [a] =>
      let (a, t) ← expr C none a
      if t.plain then return (.show a, .str) else outside "`str` of this"
    | _, _ =>
      match C.D.cls n with
      | some fs =>
        if fs.length != args.length then bad "another number of fields"
        let args ← (fs.zip args).mapM fun (f, a) => fit C f.2 a
        return (.new n (exps args), .obj n)
      | none => theCase C none n args
  | .attr (.name m) c =>
    if (← find m).isNone && (C.D.enum m).isSome then theCase C (some m) c args
    else method C (.name m) c args value f
  | .attr a m => method C a m args value f
  | _ => value f

partial def method (C : Ctxt) (a : SE) (m : String) (args : List SE)
    (value : SE → E (Exp × Ty)) (f : SE) : E (Exp × Ty) := do
  let (ea, t) ← expr C none a
  match t, m, args with
  | .list t, "append", [x] => return (.append ea (← fit C t x), .none)
  | .list t, "pop", [] => return (.pop ea, t)
  | .obj c, _, _ =>
    match (C.D.cls c).bind (fieldTy · m) with
    | some (.fn _ _) => value f
    | _ => outside "a method"
  | _, _, _ => outside s!"the method `{m}`"

partial def funcBody (C : Ctxt) (ps : List (String × Ty)) (r : Ty) (body : List (Nat × SS)) :
    E Block := do
  let before ← facts
  let line := (← get).line
  let (b, out) ← inScope [] do
    for (x, t) in ps do declare x t
    stmts { C with ret := some r, loop := false } body
  setFacts before
  modify fun s => { s with line }
  unless endOk r out do bad "a path of this function gives nothing"
  return blockOf b

-- Statements.

/-- The statements of a block, and whether the program goes on below. -/
partial def stmts (C : Ctxt) (body : List (Nat × SS)) : E (List Stmt × Bool) := do
  let names := body.filterMap fun (_, s) => match s with | .func f .. => some f | _ => none
  if names.eraseDups.length != names.length then bad "one name twice in a block"
  modify fun s => match s.scopes with
    | sc :: rest => { s with scopes := { sc with later := names } :: rest }
    | [] => s
  let rec go (body : List (Nat × SS)) (acc : List Stmt) (out : Bool) : E (List Stmt × Bool) := do
    match body with
    | [] => return (acc.reverse, out)
    | (l, .func ..) :: _ =>
      modify fun s => { s with line := l }
      let group := body.takeWhile fun (_, s) => match s with | .func .. => true | _ => false
      let fs ← funs C group
      go (body.drop group.length) (.funs fs :: acc) out
    | (l, s) :: rest =>
      modify fun s => { s with line := l }
      let (s, o) ← stmt C s
      go rest (s :: acc) (out || o)
  go body [] false

partial def funs (C : Ctxt) (group : List (Nat × SS)) : E Funs := do
  let heads ← group.mapM fun (l, s) => do
    modify fun s => { s with line := l }
    match s with
    | .func f ps r body =>
      let ps ← ps.mapM fun (x, t) => return (x, ← ty C.D t)
      let r ← match r with | some r => ty C.D r | none => pure .none
      return (l, f, ps, r, body)
    | _ => bad "no function"
  modify fun s => match s.scopes with
    | sc :: rest =>
      { s with scopes := { sc with later := sc.later.filter fun n => !heads.any (·.2.1 == n) } :: rest }
    | [] => s
  for (_, f, ps, r, _) in heads do
    if builtins.contains f then outside s!"a function called `{f}`"
    declare f (.fn (ps.map (·.2)) r)
  -- A function with a name may be called where a test no longer holds.
  let before ← facts
  mapVars fun v => { v with fact := .open_ }
  let bodies ← heads.mapM fun (l, f, ps, r, body) => do
    modify fun s => { s with line := l }
    return (f, ps, r, ← funcBody C ps r body)
  setFacts before
  return bodies.foldr (fun (f, ps, r, b) fs => .cons f ps r b fs) .nil

/-- A block in a scope of its own, with the names `B`. -/
partial def block (C : Ctxt) (B : List (String × Ty)) (b : List (Nat × SS)) :
    E (Block × Bool) := inScope [] do
  for (x, t) in B do declare x t
  let (b, out) ← stmts C b
  return (blockOf b, out)

partial def stmt (C : Ctxt) (s : SS) : E (Stmt × Bool) := do
  match s with
  | .decl kind x t e =>
    if builtins.contains x then outside s!"a variable called `{x}`"
    let (e, t) ← match t with
      | some t => do let t ← ty C.D t; pure (← fit C t e, t)
      | none => expr C none e
    match t with
    | .none => outside "a variable of type `none`"
    | .err => outside "a variable that holds an error"
    | _ => pure ()
    declare x t (kind == "var") (kind == "const")
    return (.decl (kind == "var") x t e, false)
  | .assign (.name x) op e =>
    match ← find x with
    | none => bad s!"`{x}` is not defined"
    | some v =>
      unless v.mu do bad s!"`{x}` cannot be changed"
      let (e, t) ← if op == "=" then expr C (some v.t) e else opAssign C (.name x) op e
      unless fits t v.t do bad "a value of another type"
      match v.t, t with
      | .opt _, .opt _ | .opt _, .none => setFact v.id .open_
      | .opt _, _ => setFact v.id .known
      | _, _ => pure ()
      return (.assign x e, false)
  | .assign (.idx a i) op e =>
    let (ea, t) ← expr C none a
    let ei ← the C .int i
    match t with
    | .list t =>
      if op == "=" then return (.setIndex ea ei (← fit C t e), false)
      if hasCall a || hasCall i then bad "a call in the place of an `op=`"
      let (e, u) ← opAssign C (.idx a i) op e
      unless fits u t do bad "a value of another type"
      return (.setIndex ea ei e, false)
    | _ => outside "`[ ] =` on this"
  | .assign (.attr a f) op e =>
    let (ea, t) ← expr C none a
    match t with
    | .obj c =>
      match (C.D.cls c).bind (fieldTy · f) with
      | none => bad "no such field"
      | some t =>
        if op == "=" then return (.setField ea f (← fit C t e), false)
        if hasCall a then bad "a call in the place of an `op=`"
        let (e, u) ← opAssign C (.attr a f) op e
        unless fits u t do bad "a value of another type"
        return (.setField ea f e, false)
    | _ => outside "a field of this"
  | .assign .. => outside "this place for a value"
  | .expr (.call (.name "print") args) =>
    if (← find "print").isSome then outside "a name `print`"
    let args ← args.mapM fun a => do
      let (a, t) ← expr C none a
      if t.plain then return a else outside "`print` of this"
    return (.print (exps args), false)
  | .expr e => return (.expr (← expr C none e).1, false)
  | .ite c a b =>
    let ec ← the C .bool c
    let before ← facts
    let (yes, no) ← narrow c
    learn yes
    let (a, oa) ← block C [] a
    let fa ← facts
    setFacts before
    learn no
    let (b, ob) ← block C [] b
    let fb ← facts
    setFacts (if oa then fb else if ob then fa else bothFacts fa fb)
    return (.ite ec a b, oa && ob)
  | .while c b =>
    forget (assignedS s)
    let ec ← the C .bool c
    let before ← facts
    learn (← narrow c).1
    let (b, _) ← block { C with loop := true } [] b
    setFacts before
    return (.while ec b, false)
  | .for x e b =>
    match e with
    | .call (.name "range") args =>
      if (← find "range").isSome then outside "a name `range`"
      let args ← args.mapM (the C .int)
      let (lo, hi, step) ← match args with
        | [hi] => pure (Exp.int 0, hi, Exp.int 1)
        | [lo, hi] => pure (lo, hi, Exp.int 1)
        | [lo, hi, step] => pure (lo, hi, step)
        | _ => bad "`range` takes one to three ints"
      forget (assigned b)
      let before ← facts
      let (b, _) ← block { C with loop := true } [(x, .int)] b
      setFacts before
      return (.forRange x lo hi step b, false)
    | _ =>
      let (e, t) ← expr C none e
      match t with
      | .list t =>
        forget (assigned b)
        let before ← facts
        let (b, _) ← block { C with loop := true } [(x, t)] b
        setFacts before
        return (.forIn x e b, false)
      | _ => outside "a loop over this"
  | .brk => if C.loop then return (.brk, true) else bad "`break` outside a loop"
  | .cont => if C.loop then return (.cont, true) else bad "`continue` outside a loop"
  | .ret e =>
    match C.ret with
    | none => bad "`return` outside a function"
    | some r =>
      match e with
      | none => if fits .none r then return (.ret .none, true) else bad "`return` with no value"
      | some e => return (.ret (← fit C r e), true)
  | .raise (.call (.name k) [e]) =>
    if (← find k).isNone && kinds.contains k then
      return (.raise (.error k (← the C .str e)), true)
    outside "a `raise` of this"
  | .raise (.name x) => return (.raise (← the C .err (.name x)), true)
  | .raise _ => outside "a `raise` of this"
  | .try b hs =>
    forget (assignedS s)
    let before ← facts
    let (b, o) ← block C [] b
    let mut out := o
    let mut hs' := []
    for (k, x, h) in hs do
      setFacts before
      let k := k.getD "Error"
      unless kinds.contains k do outside s!"`except {k}`"
      let (h, o) ← block C (match x with | some x => [(x, .err)] | none => []) h
      out := out && o
      hs' := (k, x.getD "", h) :: hs'
    setFacts before
    return (.try b (hs'.foldl (fun r (k, x, h) => .cons k x h r) .nil), out)
  | .mtch e arms =>
    let (e, u) ← expr C none e
    let start ← facts
    let mut out := true
    let mut arms' := []
    let mut noneDone := false
    for (ps, g, body) in arms do
      let (qs, B) ← alts C.D u noneDone ps 0
      let (g', b, o) ← inScope [] do
        for (x, t) in B do declare x t
        let g' ← match g with
          | some g => do
            let r ← the C .bool g
            learn (← narrow g).1
            pure r
          | none => pure (.bool true)
        let (b, o) ← stmts C body
        return (g', blockOf b, o)
      setFacts start
      if g.isNone && qs.any Pat.isNone then noneDone := true
      if g.isSome && g'.isTrue then outside "a test that is `true`"
      arms' := (qs, g', b) :: arms'
      out := out && o
    forget (assignedS s)
    let arms := arms'.foldl (fun r (qs, g, b) => SArms.cons (patsOf qs) g b r) .nil
    unless covers C.D u arms.pats do bad "a value has no case"
    return (.mtch e arms, out)
  | .cls .. | .enum .. => outside "a class or an enum inside a block"
  | .func .. => bad "a function out of its group"

partial def hasCall : SE → Bool
  | .call .. => true
  | .lam .. => true
  | .list es => es.any hasCall
  | .fstr _ => true
  | .un _ e | .isNone _ e | .attr e _ => hasCall e
  | .bin _ a b | .idx a b => hasCall a || hasCall b
  | .cond a b c => hasCall a || hasCall b || hasCall c
  | .mtch .. => true
  | _ => false

/-- `x += e` is `x = x + e`, with `x` read first (decision 24.22). -/
partial def opAssign (C : Ctxt) (place : SE) (op : String) (e : SE) : E (Exp × Ty) := do
  let (a, t) ← expr C none (.bin (op.dropEnd 1).toString place e)
  match t with
  | .list _ => outside "`+=` on a list"
  | _ => return (a, t)

end

/-- The whole file. -/
def program (body : List (Nat × SS)) : Except String Program := do
  let run : E Program := do
    let names := body.filterMap fun (_, s) => match s with
      | .cls c _ => some c | .enum e _ => some e | .func f .. => some f | _ => none
    if names.eraseDups.length != names.length then bad "one name twice"
    -- The names first, since a class may hold one further down.
    let D₀ : Decls := {
      classes := body.filterMap fun (_, s) => match s with | .cls c _ => some (c, []) | _ => none
      enums := body.filterMap fun (_, s) => match s with | .enum e _ => some (e, []) | _ => none }
    let classes ← body.filterMapM fun (l, s) => do
      modify fun s => { s with line := l }
      match s with
      | .cls c fs =>
        if (fs.map (·.1)).eraseDups.length != fs.length then bad "a field twice"
        return some (c, ← fs.mapM fun (f, t) => return (f, ← ty D₀ t))
      | _ => return none
    let enums ← body.filterMapM fun (l, s) => do
      modify fun s => { s with line := l }
      match s with
      | .enum e cs =>
        if (cs.map (·.1)).eraseDups.length != cs.length then bad "a case twice"
        return some (e, ← cs.mapM fun (c, ts) => return (c, ← ts.mapM (ty D₀)))
      | _ => return none
    let D : Decls := { classes, enums }
    unless D.ok do outside "a function or an error in a class or an enum"
    let rest := body.filter fun (_, s) => match s with | .cls .. | .enum .. => false | _ => true
    let (b, _) ← inScope [] (stmts { D } rest)
    return { decls := D, body := blockOf b }
  run.run' {}

/-- A program of the core that the checker has accepted, from the text
of a `.zeno` file. -/
def load (src : String) : Except String { p : Program // p.check = true } := do
  let p ← program (← parse src)
  if h : p.check = true then return ⟨p, h⟩
  else throw "the checker of the core refuses what was read. This is a fault in Elab.lean"

end ZenoCore.Elab

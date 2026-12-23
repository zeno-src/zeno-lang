/-
What a program of the core does: an evaluator that runs, and that is
also the definition the proofs are about.

It takes `fuel`, a number that goes down by one each time a part of the
program is entered. When it reaches 0 the answer is `timeout`, so every
function here ends and Lean takes it as a definition. `Fuel.lean` proves
that more fuel never changes an answer that is not `timeout`.

`stuck` is what the evaluator says when it meets something no rule
speaks of: a text added to an int, a name that is not there, an enum
value no `case` takes. `Sound.lean` proves that a program the checker
of `Check.lean` accepts never gets there.
-/
import ZenoCore.Syntax
namespace ZenoCore

/-- Where each name in sight keeps its value: the innermost first. -/
abbrev Env := List (String × Nat)

inductive Val where
  | int (n : Int)
  | bool (b : Bool)
  | str (s : String)
  | none
  | err (kind msg : String)
  /-- A list or an object: its place on the heap. Two names can hold the
  same place, and then see each other's changes (decision 3.10). -/
  | ref (l : Nat)
  | enum (e c : String) (args : List Val)
  /-- A function, with the variables in sight where it was written. It
  keeps the variables themselves, not copies (decision 3.6c). -/
  | clos (env : Env) (ps : List String) (body : Block)
deriving Inhabited

inductive HObj where
  | list (vs : Array Val)
  | obj (c : String) (fs : List Val)
deriving Inhabited

structure St where
  /-- One cell for each variable that was ever declared. -/
  cells : Array Val := #[]
  heap : Array HObj := #[]
  /-- The lines printed. -/
  out : Array String := #[]
deriving Inhabited

/-- What ends a program and cannot be caught. -/
inductive Stop where
  /-- A variable was `none` where an earlier test said it is not. -/
  | gone
  /-- A list longer than an int can count. No machine holds one. -/
  | memory

inductive R (α : Type) where
  | ok (a : α) (s : St)
  | raise (kind msg : String) (s : St)
  | stop (w : Stop) (s : St)
  | timeout
  | stuck

def M (α : Type) := St → R α

@[inline] def M.pure (a : α) : M α := fun s => .ok a s

@[inline] def M.bind (m : M α) (f : α → M β) : M β := fun s =>
  match m s with
  | .ok a s => f a s
  | .raise k m s => .raise k m s
  | .stop w s => .stop w s
  | .timeout => .timeout
  | .stuck => .stuck

/-- `m`, and if it raises, `h`. What `m` changed stays changed. -/
@[inline] def M.catch (m : M α) (h : String → String → M α) : M α := fun s =>
  match m s with
  | .raise k m s => h k m s
  | r => r

instance : Monad M where
  pure := M.pure
  bind := M.bind

def stuck : M α := fun _ => .stuck
def timeout : M α := fun _ => .timeout
def fail (k m : String) : M α := fun s => .raise k m s
def halt (w : Stop) : M α := fun s => .stop w s

/-! ### Ints -/

def minInt : Int := -9223372036854775808
def maxInt : Int := 9223372036854775807
def inRange (n : Int) : Bool := decide (minInt ≤ n) && decide (n ≤ maxInt)

/-- An int is 64 bits, and an answer that does not fit raises
(decision 2.2). -/
def chk (n : Int) : M Val :=
  if inRange n then pure (.int n)
  else fail "OverflowError" "the result is too big for an int"

def bits (f : BitVec 64 → BitVec 64 → BitVec 64) (a b : Int) : Int :=
  (f (BitVec.ofInt 64 a) (BitVec.ofInt 64 b)).toInt

def byZero : M α := fail "ZeroDivisionError" "division by zero"

def badShift (n : Int) : M α :=
  fail "ValueError" s!"cannot shift by {n}. An int has 64 bits, so a shift is 0 to 63"

/-- `//` rounds down and `%` takes the sign of the right side
(decision 2.1), which is `Int.fdiv` and `Int.fmod`. A shift right is a
division that rounds down (decision 2.7b). -/
def binOp : BinOp → Int → Int → M Val
  | .add, a, b => chk (a + b)
  | .sub, a, b => chk (a - b)
  | .mul, a, b => chk (a * b)
  | .div, a, b => if b = 0 then byZero else chk (a.fdiv b)
  | .mod, a, b => if b = 0 then byZero else chk (a.fmod b)
  | .band, a, b => chk (bits (· &&& ·) a b)
  | .bor, a, b => chk (bits (· ||| ·) a b)
  | .bxor, a, b => chk (bits (· ^^^ ·) a b)
  | .shl, a, b => if 0 ≤ b ∧ b < 64 then chk (a * 2 ^ b.toNat) else badShift b
  | .shr, a, b => if 0 ≤ b ∧ b < 64 then chk (a.fdiv (2 ^ b.toNat)) else badShift b

def cmpOp : CmpOp → Int → Int → Bool
  | .lt, a, b => decide (a < b)
  | .le, a, b => decide (a ≤ b)
  | .gt, a, b => decide (b < a)
  | .ge, a, b => decide (b ≤ a)

/-- Text is ordered character by character. -/
def scmpOp : CmpOp → String → String → Bool
  | .lt, a, b => decide (a < b)
  | .le, a, b => !decide (b < a)
  | .gt, a, b => decide (b < a)
  | .ge, a, b => !decide (a < b)

/-! ### Reading a value as what it should be -/

def asInt : Val → M Int
  | .int n => pure n
  | _ => stuck
def asBool : Val → M Bool
  | .bool b => pure b
  | _ => stuck
def asStr : Val → M String
  | .str s => pure s
  | _ => stuck
def asErr : Val → M (String × String)
  | .err k m => pure (k, m)
  | _ => stuck
/-- The place and the items of a list. -/
def asList : Val → M (Nat × Array Val)
  | .ref l => fun s =>
    match s.heap[l]? with
    | some (.list vs) => .ok (l, vs) s
    | _ => .stuck
  | _ => stuck
/-- The place, the class and the fields of an object. -/
def asObj : Val → M (Nat × String × List Val)
  | .ref l => fun s =>
    match s.heap[l]? with
    | some (.obj c fs) => .ok (l, c, fs) s
    | _ => .stuck
  | _ => stuck

/-! ### Variables and the heap -/

def lookup : Env → String → Option Nat
  | [], _ => none
  | (y, l) :: ρ, x => if x = y then some l else lookup ρ x

def readVar (ρ : Env) (x : String) : M Val :=
  match lookup ρ x with
  | none => stuck
  | some l => fun s =>
    match s.cells[l]? with
    | some v => .ok v s
    | none => .stuck

def writeVar (ρ : Env) (x : String) (v : Val) : M Unit :=
  match lookup ρ x with
  | none => stuck
  | some l => fun s =>
    if l < s.cells.size then .ok () { s with cells := s.cells.setIfInBounds l v } else .stuck

/-- A new variable, in front of the ones in sight. -/
def newVar (ρ : Env) (x : String) (v : Val) : M Env := fun s =>
  .ok ((x, s.cells.size) :: ρ) { s with cells := s.cells.push v }

def newVars (ρ : Env) : List String → List Val → M Env
  | [], [] => pure ρ
  | x :: xs, v :: vs => do
    let ρ ← newVar ρ x v
    newVars ρ xs vs
  | _, _ => stuck

def alloc (o : HObj) : M Val := fun s =>
  .ok (.ref s.heap.size) { s with heap := s.heap.push o }

def store (l : Nat) (o : HObj) : M Unit := fun s =>
  if l < s.heap.size then .ok () { s with heap := s.heap.setIfInBounds l o } else .stuck

def printLine (t : String) : M Unit := fun s => .ok () { s with out := s.out.push t }

def badIndex (i : Int) (n : Nat) : M α :=
  fail "IndexError" s!"index {i} is out of range for a list of length {n}"

def getItem (vs : Array Val) (i : Int) : M Val :=
  if 0 ≤ i then
    match vs[i.toNat]? with
    | some v => pure v
    | none => badIndex i vs.size
  else badIndex i vs.size

def setItem (l : Nat) (vs : Array Val) (i : Int) (v : Val) : M Unit :=
  if 0 ≤ i ∧ i.toNat < vs.size then store l (.list (vs.setIfInBounds i.toNat v))
  else badIndex i vs.size

def lengthOf (n : Nat) : M Val :=
  if inRange n then pure (.int n) else halt .memory

def popItem (l : Nat) (vs : Array Val) : M Val :=
  match vs.back? with
  | none => fail "IndexError" "cannot pop from an empty list"
  | some v => do
    store l (.list vs.pop)
    pure v

/-! ### Fields -/

def fieldAt : List (String × Ty) → List Val → String → Option Val
  | (g, _) :: fs, v :: vs, f => if f = g then some v else fieldAt fs vs f
  | _, _, _ => none

def setAt : List (String × Ty) → List Val → String → Val → List Val
  | (g, _) :: fs, v :: vs, f, w => if f = g then w :: vs else v :: setAt fs vs f w
  | _, vs, _, _ => vs

/-! ### `==` compares contents (decision 2.5) -/

mutual
def eqv : Nat → Val → Val → M Bool
  | 0, _, _ => timeout
  | n + 1, v, w =>
    match v, w with
    | .int a, .int b => pure (a == b)
    | .bool a, .bool b => pure (a == b)
    | .str a, .str b => pure (a == b)
    | .none, .none => pure true
    | .enum e c vs, .enum e' c' ws =>
      if e = e' ∧ c = c' then eqvs n vs ws else pure false
    | .ref a, .ref b => fun s =>
      match s.heap[a]?, s.heap[b]? with
      | some (.list vs), some (.list ws) => eqvs n vs.toList ws.toList s
      | some (.obj c vs), some (.obj d ws) =>
        if c = d then eqvs n vs ws s else .ok false s
      | some _, some _ => .ok false s
      | _, _ => .stuck
    | .clos .., _ => stuck
    | _, .clos .. => stuck
    | .err .., _ => stuck
    | _, .err .. => stuck
    | _, _ => pure false
def eqvs : Nat → List Val → List Val → M Bool
  | 0, _, _ => timeout
  | n + 1, vs, ws =>
    match vs, ws with
    | [], [] => pure true
    | v :: vs, w :: ws => do
      if ← eqv n v w then eqvs n vs ws else pure false
    | _, _ => pure false
end

/-! ### A value as text -/

def quoteChar (c : Char) : String :=
  if c = '\n' then "\\n" else if c = '\t' then "\\t" else if c = '\r' then "\\r"
  else if c = '"' then "\\\"" else if c = '\\' then "\\\\" else c.toString

def quote (s : String) : String := "\"" ++ String.join (s.toList.map quoteChar) ++ "\""

def nameFields : List (String × Ty) → List String → List String
  | (f, _) :: fs, t :: ts => (f ++ "=" ++ t) :: nameFields fs ts
  | _, _ => []

mutual
/-- As a value is shown inside another: a text has its quotes. -/
def showIn (D : Decls) : Nat → Val → M String
  | 0, _ => timeout
  | n + 1, v =>
    match v with
    | .int a => pure (toString a)
    | .bool a => pure (toString a)
    | .str a => pure (quote a)
    | .none => pure "none"
    | .enum _ c vs => do
      let ts ← showAll D n vs
      pure (if vs.isEmpty then c else c ++ "(" ++ ", ".intercalate ts ++ ")")
    | .ref l => fun s =>
      match s.heap[l]? with
      | some (.list vs) => (do
          let ts ← showAll D n vs.toList
          pure ("[" ++ ", ".intercalate ts ++ "]") : M String) s
      | some (.obj c vs) =>
        match D.cls c with
        | some fs => (do
            let ts ← showAll D n vs
            pure (c ++ "(" ++ ", ".intercalate (nameFields fs ts) ++ ")") : M String) s
        | none => .stuck
      | none => .stuck
    | .clos .. => stuck
    | .err .. => stuck
def showAll (D : Decls) : Nat → List Val → M (List String)
  | 0, _ => timeout
  | n + 1, vs =>
    match vs with
    | [] => pure []
    | v :: vs => do
      let t ← showIn D n v
      let ts ← showAll D n vs
      pure (t :: ts)
end

/-- As `print` and `str()` show a value: a text is itself. -/
def showTop (D : Decls) (n : Nat) : Val → M String
  | .str a => pure a
  | v => showIn D n v

def showTops (D : Decls) (n : Nat) : List Val → M (List String)
  | [] => pure []
  | v :: vs => do
    let t ← showTop D n v
    let ts ← showTops D n vs
    pure (t :: ts)

/-! ### Patterns -/

mutual
/-- The names a pattern gives when it fits, or `none`. -/
def matchPat : Pat → Val → Option (List (String × Val))
  | .wild, _ => some []
  | .bind x, v => some [(x, v)]
  | .int a, .int b => if a = b then some [] else none
  | .range lo hi, .int b => if lo ≤ b ∧ b ≤ hi then some [] else none
  | .bool a, .bool b => if a = b then some [] else none
  | .str a, .str b => if a = b then some [] else none
  | .none, .none => some []
  | .known _, .none => none
  | .known p, v => matchPat p v
  | .case c ps, .enum _ d vs => if c = d then matchPats ps vs else none
  | _, _ => none
def matchPats : Pats → List Val → Option (List (String × Val))
  | .nil, [] => some []
  | .cons p ps, v :: vs =>
    match matchPat p v, matchPats ps vs with
    | some a, some b => some (a ++ b)
    | _, _ => none
  | _, _ => none
end

/-- The first of the patterns of a case that fits. -/
def matchAny : Pats → Val → Option (List (String × Val))
  | .nil, _ => none
  | .cons p ps, v =>
    match matchPat p v with
    | some b => some b
    | none => matchAny ps v

def bindAll (ρ : Env) : List (String × Val) → M Env
  | [] => pure ρ
  | (x, v) :: bs => do
    let ρ ← newVar ρ x v
    bindAll ρ bs

/-! ### Statements and expressions -/

/-- How a statement ends: the program goes on with these names in sight,
or leaves. -/
inductive Sig where
  | next (ρ : Env)
  | brk
  | cont
  | ret (v : Val)

/-- The names a block declares end with it (decision 3.1). -/
def leave (ρ : Env) : Sig → Sig
  | .next _ => .next ρ
  | g => g

/-- The places the functions of a group get: one after the other from
`l` on, all in sight of all of them. -/
def funsEnv (ρ : Env) : Funs → Nat → Env
  | .nil, _ => ρ
  | .cons f _ _ _ fs, l => funsEnv ((f, l) :: ρ) fs (l + 1)

def funsVals (ρ : Env) : Funs → List Val
  | .nil => []
  | .cons _ ps _ body fs => .clos ρ (ps.map (·.1)) body :: funsVals ρ fs

def newFuns (ρ : Env) (fs : Funs) : M Env := fun s =>
  let ρ' := funsEnv ρ fs s.cells.size
  .ok ρ' { s with cells := s.cells ++ (funsVals ρ' fs).toArray }

def catches (k kind : String) : Bool := k == "Error" || k == kind

/-- Is a value of a variable that was tested still there? -/
def present : Val → M Val
  | .none => halt .gone
  | v => pure v

/-- Does the loop over a range go on at `i`? -/
def rangeGoes (hi step i : Int) : Bool :=
  if 0 < step then decide (i < hi) else decide (hi < i)

section
variable (D : Decls)

mutual

def eval : Nat → Env → Exp → M Val
  | 0, _, _ => timeout
  | n + 1, ρ, e =>
    match e with
    | .int a => pure (.int a)
    | .bool b => pure (.bool b)
    | .str s => pure (.str s)
    | .none => pure .none
    | .var x => readVar ρ x
    | .known x => do present (← readVar ρ x)
    | .neg e => do chk (- (← asInt (← eval n ρ e)))
    | .bnot e => do chk (- (← asInt (← eval n ρ e)) - 1)
    | .not e => do pure (.bool (! (← asBool (← eval n ρ e))))
    | .bin op a b => do
      let a ← asInt (← eval n ρ a)
      let b ← asInt (← eval n ρ b)
      binOp op a b
    | .cmp op a b => do
      let a ← asInt (← eval n ρ a)
      let b ← asInt (← eval n ρ b)
      pure (.bool (cmpOp op a b))
    | .scmp op a b => do
      let a ← asStr (← eval n ρ a)
      let b ← asStr (← eval n ρ b)
      pure (.bool (scmpOp op a b))
    | .eq no a b => do
      let a ← eval n ρ a
      let b ← eval n ρ b
      pure (.bool ((← eqv n a b) != no))
    | .and a b => do
      if ← asBool (← eval n ρ a) then eval n ρ b else pure (.bool false)
    | .or a b => do
      if ← asBool (← eval n ρ a) then pure (.bool true) else eval n ρ b
    | .isNone no e => do
      match ← eval n ρ e with
      | .none => pure (.bool (!no))
      | _ => pure (.bool no)
    | .cond _ c a b => do
      if ← asBool (← eval n ρ c) then eval n ρ a else eval n ρ b
    | .call f args => do
      let f ← eval n ρ f
      let vs ← evals n ρ args
      apply n f vs
    | .lam ps _ body => pure (.clos ρ (ps.map (·.1)) body)
    | .list _ es => do
      let vs ← evals n ρ es
      alloc (.list vs.toArray)
    | .len e => do
      match ← eval n ρ e with
      | .str s => lengthOf s.length
      | v => do lengthOf (← asList v).2.size
    | .index a i => do
      let a ← eval n ρ a
      let i ← asInt (← eval n ρ i)
      let (_, vs) ← asList a
      getItem vs i
    | .append a e => do
      let a ← eval n ρ a
      let v ← eval n ρ e
      let (l, vs) ← asList a
      store l (.list (vs.push v))
      pure .none
    | .pop a => do
      let (l, vs) ← asList (← eval n ρ a)
      popItem l vs
    | .lcat a b => do
      let a ← eval n ρ a
      let b ← eval n ρ b
      let (_, vs) ← asList a
      let (_, ws) ← asList b
      alloc (.list (vs ++ ws))
    | .scat a b => do
      let a ← asStr (← eval n ρ a)
      let b ← asStr (← eval n ρ b)
      pure (.str (a ++ b))
    | .show e => do pure (.str (← showTop D n (← eval n ρ e)))
    | .new c args => do
      let vs ← evals n ρ args
      alloc (.obj c vs)
    | .field e f => do
      let (_, c, vs) ← asObj (← eval n ρ e)
      match D.cls c with
      | none => stuck
      | some fs =>
        match fieldAt fs vs f with
        | some v => pure v
        | none => stuck
    | .case e c args => do
      let vs ← evals n ρ args
      pure (.enum e c vs)
    | .mtch _ e arms => do
      let v ← eval n ρ e
      evalArms n ρ v arms
    | .error k e => do pure (.err k (← asStr (← eval n ρ e)))
    | .kindOf e => do pure (.str (← asErr (← eval n ρ e)).1)
    | .msgOf e => do pure (.str (← asErr (← eval n ρ e)).2)

/-- From left to right (decision 24.22). -/
def evals : Nat → Env → Exps → M (List Val)
  | 0, _, _ => timeout
  | n + 1, ρ, es =>
    match es with
    | .nil => pure []
    | .cons e es => do
      let v ← eval n ρ e
      let vs ← evals n ρ es
      pure (v :: vs)

/-- A call: the body runs with the variables in sight where the function
was written, and the parameters. -/
def apply : Nat → Val → List Val → M Val
  | 0, _, _ => timeout
  | n + 1, f, vs =>
    match f with
    | .clos ρ ps body => do
      let ρ ← newVars ρ ps vs
      match ← execs n ρ body with
      | .ret v => pure v
      | .next _ => pure .none
      | _ => stuck
    | _ => stuck

def evalArms : Nat → Env → Val → EArms → M Val
  | 0, _, _, _ => timeout
  | n + 1, ρ, v, arms =>
    match arms with
    | .nil => stuck
    | .cons ps test e arms =>
      match matchAny ps v with
      | none => evalArms n ρ v arms
      | some bs => do
        let ρ' ← bindAll ρ bs
        if ← asBool (← eval n ρ' test) then eval n ρ' e else evalArms n ρ v arms

def exec : Nat → Env → Stmt → M Sig
  | 0, _, _ => timeout
  | n + 1, ρ, st =>
    match st with
    | .decl _ x _ e => do
      let v ← eval n ρ e
      pure (.next (← newVar ρ x v))
    | .assign x e => do
      let v ← eval n ρ e
      writeVar ρ x v
      pure (.next ρ)
    -- The value first, then the list, then the index (decision 5.15i).
    | .setIndex a i e => do
      let v ← eval n ρ e
      let a ← eval n ρ a
      let i ← asInt (← eval n ρ i)
      let (l, vs) ← asList a
      setItem l vs i v
      pure (.next ρ)
    | .setField a f e => do
      let v ← eval n ρ e
      let (l, c, vs) ← asObj (← eval n ρ a)
      match D.cls c with
      | none => stuck
      | some fs => do
        store l (.obj c (setAt fs vs f v))
        pure (.next ρ)
    | .expr e => do
      let _ ← eval n ρ e
      pure (.next ρ)
    | .print es => do
      let vs ← evals n ρ es
      printLine (" ".intercalate (← showTops D n vs))
      pure (.next ρ)
    | .ite c a b => do
      if ← asBool (← eval n ρ c) then pure (leave ρ (← execs n ρ a))
      else pure (leave ρ (← execs n ρ b))
    | .while c b => whileLoop n ρ c b
    | .forRange x lo hi step b => do
      let lo ← asInt (← eval n ρ lo)
      let hi ← asInt (← eval n ρ hi)
      let step ← asInt (← eval n ρ step)
      if step = 0 then fail "ValueError" "the step of a range cannot be 0"
      else rangeLoop n ρ x hi step lo b
    -- The loop sees the list as it was when it began (decision 3.10a).
    | .forIn x e b => do
      let (_, vs) ← asList (← eval n ρ e)
      listLoop n ρ x vs.toList b
    | .brk => pure .brk
    | .cont => pure .cont
    | .ret e => do pure (.ret (← eval n ρ e))
    | .raise e => do
      let (k, m) ← asErr (← eval n ρ e)
      fail k m
    | .try b hs =>
      M.catch (do pure (leave ρ (← execs n ρ b))) (fun k m => handle n ρ k m hs)
    | .funs fs => do pure (.next (← newFuns ρ fs))
    | .mtch e arms => do
      let v ← eval n ρ e
      execArms n ρ v arms

def execs : Nat → Env → Block → M Sig
  | 0, _, _ => timeout
  | n + 1, ρ, b =>
    match b with
    | .nil => pure (.next ρ)
    | .cons s b => do
      match ← exec n ρ s with
      | .next ρ => execs n ρ b
      | g => pure g

def whileLoop : Nat → Env → Exp → Block → M Sig
  | 0, _, _, _ => timeout
  | n + 1, ρ, c, b => do
    if ← asBool (← eval n ρ c) then
      match ← execs n ρ b with
      | .brk => pure (.next ρ)
      | .ret v => pure (.ret v)
      | _ => whileLoop n ρ c b
    else pure (.next ρ)

def rangeLoop : Nat → Env → String → Int → Int → Int → Block → M Sig
  | 0, _, _, _, _, _, _ => timeout
  | n + 1, ρ, x, hi, step, i, b => do
    if rangeGoes hi step i then
      let ρ' ← newVar ρ x (.int i)
      match ← execs n ρ' b with
      | .brk => pure (.next ρ)
      | .ret v => pure (.ret v)
      | _ => rangeLoop n ρ x hi step (i + step) b
    else pure (.next ρ)

def listLoop : Nat → Env → String → List Val → Block → M Sig
  | 0, _, _, _, _ => timeout
  | n + 1, ρ, x, vs, b =>
    match vs with
    | [] => pure (.next ρ)
    | v :: vs => do
      let ρ' ← newVar ρ x v
      match ← execs n ρ' b with
      | .brk => pure (.next ρ)
      | .ret v => pure (.ret v)
      | _ => listLoop n ρ x vs b

def handle : Nat → Env → String → String → Excepts → M Sig
  | 0, _, _, _, _ => timeout
  | n + 1, ρ, k, m, hs =>
    match hs with
    | .nil => fail k m
    | .cons kind x b hs =>
      if catches kind k then do
        let ρ' ← newVar ρ x (.err k m)
        pure (leave ρ (← execs n ρ' b))
      else handle n ρ k m hs

def execArms : Nat → Env → Val → SArms → M Sig
  | 0, _, _, _ => timeout
  | n + 1, ρ, v, arms =>
    match arms with
    | .nil => stuck
    | .cons ps test b arms =>
      match matchAny ps v with
      | none => execArms n ρ v arms
      | some bs => do
        let ρ' ← bindAll ρ bs
        if ← asBool (← eval n ρ' test) then pure (leave ρ (← execs n ρ' b))
        else execArms n ρ v arms

end
end

/-- A whole program, from nothing. -/
def Program.run (p : Program) (fuel : Nat) : R Sig := execs p.decls fuel [] p.body {}

end ZenoCore

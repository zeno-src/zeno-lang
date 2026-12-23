/-
The type rules of the core.

`HasE D Γ e t` says that the expression `e` has the type `t` where the
names in `Γ` are in sight. `HasS D r loop Γ s Γ' out` says that the
statement `s` is well typed in a function that gives an `r`, inside a
loop if `loop`; that the names in `Γ'` are in sight after it; and, when
`out` is true, that the program never goes on below it.
-/
import ZenoCore.Syntax
import ZenoCore.Semantics
namespace ZenoCore

/-- The names in sight: whether each is a `var`, and its type. -/
abbrev Ctx := List (String × Bool × Ty)

def Ctx.find : Ctx → String → Option (Bool × Ty)
  | [], _ => none
  | (y, t) :: Γ, x => if x = y then some t else Ctx.find Γ x

/-- Names that cannot be given a new value: parameters, the variable of
a loop, the names a pattern gives (decision 3.3). -/
def bindCtx (Γ : Ctx) : List (String × Ty) → Ctx
  | [] => Γ
  | (x, t) :: B => bindCtx ((x, false, t) :: Γ) B

def funsCtx (Γ : Ctx) : Funs → Ctx
  | .nil => Γ
  | .cons f ps r _ fs => funsCtx ((f, false, .fn (ps.map (·.2)) r) :: Γ) fs

def fieldTy : List (String × Ty) → String → Option Ty
  | [], _ => none
  | (g, t) :: fs, f => if f = g then some t else fieldTy fs f

def caseTys : List (String × List Ty) → String → Option (List Ty)
  | [], _ => none
  | (d, ts) :: cs, c => if c = d then some ts else caseTys cs c

/-- Can a value of the type be printed and compared? A function and an
error cannot, nor what holds one. -/
def Ty.plain : Ty → Bool
  | .err => false
  | .fn _ _ => false
  | .opt t => t.plain
  | .list t => t.plain
  | _ => true

/-- `==` is for two values that may be equal (decision 2.5a). -/
def canEq (a b : Ty) : Bool := a.plain && b.plain && (fits a b || fits b a)

/-- A function may reach its end with no `return` when `none` is one of
the answers it promised (decision 3.13). -/
def endOk (r : Ty) (out : Bool) : Bool := out || fits .none r

/-- What the classes and enums of a program must be. -/
def Decls.ok (D : Decls) : Bool :=
  D.classes.all (fun c => c.2.all (fun f => f.2.plain)) &&
  D.enums.all (fun e => e.2.all (fun c => c.2.all Ty.plain))

/-! ### Every value has a case -/

def Pat.isNone : Pat → Bool
  | .none => true
  | _ => false
def Pat.isBool (b : Bool) : Pat → Bool
  | .bool c => b == c
  | _ => false
/-- The whole of the case `c`: `Go(_, x)`, and not `Go(1, _)`. -/
def Pat.isCase (c : String) : Pat → Bool
  | .case d ps => c == d && ps.all
  | _ => false
def Pat.inner : Pat → List Pat
  | .known p => [p]
  | _ => []

/-- Do these patterns take every value of the type? -/
def covers (D : Decls) : Ty → List Pat → Bool
  | t, ps => ps.any Pat.all ||
    match t with
    | .bool => ps.any (Pat.isBool true) && ps.any (Pat.isBool false)
    | .none => ps.any Pat.isNone
    | .opt t => ps.any Pat.isNone && covers D t (ps.flatMap Pat.inner)
    | .enum e =>
      match D.enum e with
      | some cs => cs.all (fun c => ps.any (Pat.isCase c.1))
      | none => false
    | _ => false

/-- The patterns of the cases with no test: a case with a test covers
nothing. -/
def EArms.pats : EArms → List Pat
  | .nil => []
  | .cons ps test _ arms => (if test.isTrue then ps.toList else []) ++ arms.pats
def SArms.pats : SArms → List Pat
  | .nil => []
  | .cons ps test _ arms => (if test.isTrue then ps.toList else []) ++ arms.pats

/-! ### Patterns -/

mutual
/-- The pattern fits values of the type, and gives these names. -/
inductive HasPat (D : Decls) : Ty → Pat → List (String × Ty) → Prop where
  | wild : HasPat D t .wild []
  | bind : HasPat D t (.bind x) [(x, t)]
  | int : HasPat D .int (.int n) []
  | range : HasPat D .int (.range lo hi) []
  | bool : HasPat D .bool (.bool b) []
  | str : HasPat D .str (.str s) []
  | none : HasPat D (.opt t) .none []
  | noneT : HasPat D .none .none []
  | known : HasPat D t p B → HasPat D (.opt t) (.known p) B
  | case : D.enum e = some cs → caseTys cs c = some ts → HasPats D ts ps B →
      HasPat D (.enum e) (.case c ps) B
inductive HasPats (D : Decls) : List Ty → Pats → List (String × Ty) → Prop where
  | nil : HasPats D [] .nil []
  | cons : HasPat D t p A → HasPats D ts ps B → HasPats D (t :: ts) (.cons p ps) (A ++ B)
end

/-- Every pattern of a case gives the same names. (Zeno lets a case of
several patterns give none; that rule is Elab.lean's.) -/
inductive HasAlts (D : Decls) (t : Ty) (B : List (String × Ty)) : Pats → Prop where
  | nil : HasAlts D t B .nil
  | cons : HasPat D t p B → HasAlts D t B ps → HasAlts D t B (.cons p ps)

/-! ### Expressions and statements -/

mutual

inductive HasE (D : Decls) : Ctx → Exp → Ty → Prop where
  | int : inRange n = true → HasE D Γ (.int n) .int
  | bool : HasE D Γ (.bool b) .bool
  | str : HasE D Γ (.str s) .str
  | none : HasE D Γ .none .none
  | var : Γ.find x = some (m, t) → HasE D Γ (.var x) t
  | known : Γ.find x = some (m, .opt t) → HasE D Γ (.known x) t
  | neg : HasE D Γ e .int → HasE D Γ (.neg e) .int
  | bnot : HasE D Γ e .int → HasE D Γ (.bnot e) .int
  | not : HasE D Γ e .bool → HasE D Γ (.not e) .bool
  | bin : HasE D Γ a .int → HasE D Γ b .int → HasE D Γ (.bin op a b) .int
  | cmp : HasE D Γ a .int → HasE D Γ b .int → HasE D Γ (.cmp op a b) .bool
  | scmp : HasE D Γ a .str → HasE D Γ b .str → HasE D Γ (.scmp op a b) .bool
  | eq : HasE D Γ a t → HasE D Γ b u → canEq t u = true → HasE D Γ (.eq no a b) .bool
  | and : HasE D Γ a .bool → HasE D Γ b .bool → HasE D Γ (.and a b) .bool
  | or : HasE D Γ a .bool → HasE D Γ b .bool → HasE D Γ (.or a b) .bool
  | isNone : HasE D Γ e (.opt t) → HasE D Γ (.isNone no e) .bool
  | cond : HasE D Γ c .bool → HasE D Γ a u → fits u t = true →
      HasE D Γ b v → fits v t = true → HasE D Γ (.cond t c a b) t
  | call : HasE D Γ f (.fn ts r) → HasArgs D Γ args ts → HasE D Γ (.call f args) r
  | lam : HasB D r false (bindCtx Γ ps) body Γ' out → endOk r out = true →
      HasE D Γ (.lam ps r body) (.fn (ps.map (·.2)) r)
  | list : HasAll D Γ es t → HasE D Γ (.list t es) (.list t)
  | lenL : HasE D Γ e (.list t) → HasE D Γ (.len e) .int
  | lenS : HasE D Γ e .str → HasE D Γ (.len e) .int
  | index : HasE D Γ a (.list t) → HasE D Γ i .int → HasE D Γ (.index a i) t
  | append : HasE D Γ a (.list t) → HasE D Γ e u → fits u t = true →
      HasE D Γ (.append a e) .none
  | pop : HasE D Γ a (.list t) → HasE D Γ (.pop a) t
  | lcat : HasE D Γ a (.list t) → HasE D Γ b (.list t) → HasE D Γ (.lcat a b) (.list t)
  | scat : HasE D Γ a .str → HasE D Γ b .str → HasE D Γ (.scat a b) .str
  | show : HasE D Γ e t → t.plain = true → HasE D Γ (.show e) .str
  | new : D.cls c = some fs → HasArgs D Γ args (fs.map (·.2)) → HasE D Γ (.new c args) (.obj c)
  | field : HasE D Γ e (.obj c) → D.cls c = some fs → fieldTy fs f = some t →
      HasE D Γ (.field e f) t
  | case : D.enum e = some cs → caseTys cs c = some ts → HasArgs D Γ args ts →
      HasE D Γ (.case e c args) (.enum e)
  | mtch : HasE D Γ e u → HasEArms D Γ u t arms → covers D u arms.pats = true →
      HasE D Γ (.mtch t e arms) t
  | error : HasE D Γ e .str → HasE D Γ (.error k e) .err
  | kindOf : HasE D Γ e .err → HasE D Γ (.kindOf e) .str
  | msgOf : HasE D Γ e .err → HasE D Γ (.msgOf e) .str

/-- The arguments of a call, one for each type. -/
inductive HasArgs (D : Decls) : Ctx → Exps → List Ty → Prop where
  | nil : HasArgs D Γ .nil []
  | cons : HasE D Γ e u → fits u t = true → HasArgs D Γ es ts → HasArgs D Γ (.cons e es) (t :: ts)

/-- The items of a written list. -/
inductive HasAll (D : Decls) : Ctx → Exps → Ty → Prop where
  | nil : HasAll D Γ .nil t
  | cons : HasE D Γ e u → fits u t = true → HasAll D Γ es t → HasAll D Γ (.cons e es) t

/-- What `print` takes. -/
inductive HasShown (D : Decls) : Ctx → Exps → Prop where
  | nil : HasShown D Γ .nil
  | cons : HasE D Γ e t → t.plain = true → HasShown D Γ es → HasShown D Γ (.cons e es)

inductive HasEArms (D : Decls) : Ctx → Ty → Ty → EArms → Prop where
  | nil : HasEArms D Γ u t .nil
  | cons : HasAlts D u B ps → HasE D (bindCtx Γ B) test .bool →
      HasE D (bindCtx Γ B) e v → fits v t = true → HasEArms D Γ u t arms →
      HasEArms D Γ u t (.cons ps test e arms)

inductive HasS (D : Decls) : Ty → Bool → Ctx → Stmt → Ctx → Bool → Prop where
  | decl : HasE D Γ e u → fits u t = true →
      HasS D r loop Γ (.decl mu x t e) ((x, mu, t) :: Γ) false
  | assign : Γ.find x = some (true, t) → HasE D Γ e u → fits u t = true →
      HasS D r loop Γ (.assign x e) Γ false
  | setIndex : HasE D Γ a (.list t) → HasE D Γ i .int → HasE D Γ e u → fits u t = true →
      HasS D r loop Γ (.setIndex a i e) Γ false
  | setField : HasE D Γ a (.obj c) → D.cls c = some fs → fieldTy fs f = some t →
      HasE D Γ e u → fits u t = true → HasS D r loop Γ (.setField a f e) Γ false
  | expr : HasE D Γ e t → HasS D r loop Γ (.expr e) Γ false
  | print : HasShown D Γ es → HasS D r loop Γ (.print es) Γ false
  | ite : HasE D Γ c .bool → HasB D r loop Γ a Γ₁ o₁ → HasB D r loop Γ b Γ₂ o₂ →
      HasS D r loop Γ (.ite c a b) Γ (o₁ && o₂)
  | while : HasE D Γ c .bool → HasB D r true Γ b Γ' o → HasS D r loop Γ (.while c b) Γ false
  | forRange : HasE D Γ lo .int → HasE D Γ hi .int → HasE D Γ step .int →
      HasB D r true ((x, false, .int) :: Γ) b Γ' o →
      HasS D r loop Γ (.forRange x lo hi step b) Γ false
  | forIn : HasE D Γ e (.list t) → HasB D r true ((x, false, t) :: Γ) b Γ' o →
      HasS D r loop Γ (.forIn x e b) Γ false
  | brk : HasS D r true Γ .brk Γ true
  | cont : HasS D r true Γ .cont Γ true
  | ret : HasE D Γ e u → fits u r = true → HasS D r loop Γ (.ret e) Γ true
  | raise : HasE D Γ e .err → HasS D r loop Γ (.raise e) Γ true
  | try : HasB D r loop Γ b Γ' o₁ → HasHs D r loop Γ hs o₂ →
      HasS D r loop Γ (.try b hs) Γ (o₁ && o₂)
  | funs : HasFuns D (funsCtx Γ fs) fs → HasS D r loop Γ (.funs fs) (funsCtx Γ fs) false
  | mtch : HasE D Γ e u → HasSArms D r loop Γ u arms o → covers D u arms.pats = true →
      HasS D r loop Γ (.mtch e arms) Γ o

inductive HasB (D : Decls) : Ty → Bool → Ctx → Block → Ctx → Bool → Prop where
  | nil : HasB D r loop Γ .nil Γ false
  | cons : HasS D r loop Γ s Γ₁ o₁ → HasB D r loop Γ₁ b Γ₂ o₂ →
      HasB D r loop Γ (.cons s b) Γ₂ (o₁ || o₂)

inductive HasSArms (D : Decls) : Ty → Bool → Ctx → Ty → SArms → Bool → Prop where
  | nil : HasSArms D r loop Γ u .nil true
  | cons : HasAlts D u B ps → HasE D (bindCtx Γ B) test .bool →
      HasB D r loop (bindCtx Γ B) b Γ' o₁ → HasSArms D r loop Γ u arms o₂ →
      HasSArms D r loop Γ u (.cons ps test b arms) (o₁ && o₂)

inductive HasHs (D : Decls) : Ty → Bool → Ctx → Excepts → Bool → Prop where
  | nil : HasHs D r loop Γ .nil true
  | cons : HasB D r loop ((x, false, .err) :: Γ) b Γ' o₁ → HasHs D r loop Γ hs o₂ →
      HasHs D r loop Γ (.cons k x b hs) (o₁ && o₂)

/-- The bodies of a group of functions, each with all of them in sight. -/
inductive HasFuns (D : Decls) : Ctx → Funs → Prop where
  | nil : HasFuns D Γ .nil
  | cons : HasB D r false (bindCtx Γ ps) body Γ' o → endOk r o = true → HasFuns D Γ fs →
      HasFuns D Γ (.cons f ps r body fs)

end

/-- A program is well typed when its classes and enums are, and its
lines are, with nothing in sight before the first and no `return`. -/
def Program.Typed (p : Program) : Prop :=
  p.decls.ok = true ∧ ∃ Γ o, HasB p.decls .none false [] p.body Γ o

end ZenoCore

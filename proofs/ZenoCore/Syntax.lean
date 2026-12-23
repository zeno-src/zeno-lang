/-
The syntax of Zeno's core.

A program of the core is what `zcore` makes of a `.zeno` file that
stays inside the core (Parse.lean and Elab.lean). Two things are
written out here that a `.zeno` file leaves to the checker: the type of
each written list, choice and variable, and which reads of a variable
rely on an earlier test for `none` (`Exp.known`).
-/
namespace ZenoCore

/-- The types of the core. `opt t` is `t or none`. -/
inductive Ty where
  | int
  | bool
  | str
  | none
  | err
  | opt (t : Ty)
  | list (t : Ty)
  | obj (c : String)
  | enum (e : String)
  | fn (ps : List Ty) (r : Ty)
deriving Inhabited, Repr

mutual
def Ty.same : Ty → Ty → Bool
  | .int, .int => true
  | .bool, .bool => true
  | .str, .str => true
  | .none, .none => true
  | .err, .err => true
  | .opt a, .opt b => Ty.same a b
  | .list a, .list b => Ty.same a b
  | .obj a, .obj b => a == b
  | .enum a, .enum b => a == b
  | .fn ps r, .fn qs s => Ty.sames ps qs && Ty.same r s
  | _, _ => false
def Ty.sames : List Ty → List Ty → Bool
  | [], [] => true
  | a :: as, b :: bs => Ty.same a b && Ty.sames as bs
  | _, _ => false
end

mutual
theorem Ty.same_eq : ∀ (a b : Ty), Ty.same a b = true → a = b := by
  intro a b h
  cases a <;> cases b <;> simp [Ty.same] at h ⊢
  case opt.opt a b => exact Ty.same_eq a b h
  case list.list a b => exact Ty.same_eq a b h
  case obj.obj => exact h
  case enum.enum => exact h
  case fn.fn ps r qs s => exact ⟨Ty.sames_eq ps qs h.1, Ty.same_eq r s h.2⟩
theorem Ty.sames_eq : ∀ (a b : List Ty), Ty.sames a b = true → a = b := by
  intro a b h
  cases a <;> cases b <;> simp [Ty.sames] at h ⊢
  case cons.cons a as b bs => exact ⟨Ty.same_eq a b h.1, Ty.sames_eq as bs h.2⟩
end

/-- May a value of the first type go where the second is wanted? The
same type may; and `t`, and `none`, may go where `t or none` is wanted.
A `list[t]` is no `list[t or none]`. -/
def fits (a b : Ty) : Bool :=
  Ty.same a b ||
    match b with
    | .opt b => Ty.same a b || Ty.same a .none
    | _ => false

/-- The operators that take two ints and give an int. -/
inductive BinOp where
  | add | sub | mul | div | mod | band | bor | bxor | shl | shr
deriving DecidableEq, Inhabited, Repr

inductive CmpOp where
  | lt | le | gt | ge
deriving DecidableEq, Inhabited, Repr

mutual
inductive Pat where
  /-- `_` -/
  | wild
  /-- A new name for the value. -/
  | bind (x : String)
  | int (n : Int)
  /-- `case 1 to 5`, both ends taken. -/
  | range (lo hi : Int)
  | bool (b : Bool)
  | str (s : String)
  | none
  /-- A pattern for a value of type `t or none` that is not `none`. -/
  | known (p : Pat)
  /-- `case Go(n, _)` -/
  | case (c : String) (ps : Pats)
inductive Pats where
  | nil
  | cons (p : Pat) (ps : Pats)
end

mutual
inductive Exp where
  | int (n : Int)
  | bool (b : Bool)
  | str (s : String)
  | none
  | var (x : String)
  /-- A read of a variable of type `t or none` that an earlier test says
  is not `none`. The value is looked at once more here (decision 3.12). -/
  | known (x : String)
  | neg (e : Exp)
  | bnot (e : Exp)
  | not (e : Exp)
  | bin (op : BinOp) (a b : Exp)
  | cmp (op : CmpOp) (a b : Exp)
  /-- `<` and its kin on text. -/
  | scmp (op : CmpOp) (a b : Exp)
  /-- `==`, or `!=` when `no` is true. -/
  | eq (no : Bool) (a b : Exp)
  | and (a b : Exp)
  | or (a b : Exp)
  /-- `is none`, or `is not none` when `no` is true. -/
  | isNone (no : Bool) (e : Exp)
  /-- `if c { a } else { b }` as a value of type `t`. -/
  | cond (t : Ty) (c a b : Exp)
  | call (f : Exp) (args : Exps)
  /-- `function(..) -> r { .. }` as a value. -/
  | lam (ps : List (String × Ty)) (r : Ty) (body : Block)
  /-- `[..]`, a `list[t]`. -/
  | list (t : Ty) (es : Exps)
  | len (e : Exp)
  | index (a i : Exp)
  | append (a e : Exp)
  | pop (a : Exp)
  /-- `+` on two lists. -/
  | lcat (a b : Exp)
  /-- `+` on two texts. -/
  | scat (a b : Exp)
  /-- `str(e)` -/
  | show (e : Exp)
  | new (c : String) (args : Exps)
  | field (e : Exp) (f : String)
  | case (e c : String) (args : Exps)
  /-- `match e { .. }` as a value of type `t`. -/
  | mtch (t : Ty) (e : Exp) (arms : EArms)
  /-- `ValueError(e)` and the other kinds. -/
  | error (k : String) (e : Exp)
  | kindOf (e : Exp)
  | msgOf (e : Exp)
inductive Exps where
  | nil
  | cons (e : Exp) (es : Exps)
/-- The cases of a `match` that gives a value. A case with no test has
the test `true`. -/
inductive EArms where
  | nil
  | cons (ps : Pats) (test : Exp) (e : Exp) (arms : EArms)
inductive Stmt where
  | decl (mu : Bool) (x : String) (t : Ty) (e : Exp)
  | assign (x : String) (e : Exp)
  | setIndex (a i e : Exp)
  | setField (a : Exp) (f : String) (e : Exp)
  | expr (e : Exp)
  | print (es : Exps)
  | ite (c : Exp) (a b : Block)
  | while (c : Exp) (b : Block)
  | forRange (x : String) (lo hi step : Exp) (b : Block)
  | forIn (x : String) (e : Exp) (b : Block)
  | brk
  | cont
  | ret (e : Exp)
  | raise (e : Exp)
  | try (b : Block) (hs : Excepts)
  /-- Functions with names that stand next to each other. Each sees what
  is declared above the first of them, and all of them. -/
  | funs (fs : Funs)
  | mtch (e : Exp) (arms : SArms)
inductive Block where
  | nil
  | cons (s : Stmt) (b : Block)
inductive SArms where
  | nil
  | cons (ps : Pats) (test : Exp) (b : Block) (arms : SArms)
/-- `except Kind as x { .. }`; the kind `Error` catches every kind. -/
inductive Excepts where
  | nil
  | cons (k : String) (x : String) (b : Block) (hs : Excepts)
inductive Funs where
  | nil
  | cons (f : String) (ps : List (String × Ty)) (r : Ty) (body : Block) (fs : Funs)
end

instance : Inhabited Exp := ⟨.none⟩
instance : Inhabited Stmt := ⟨.brk⟩

/-- The classes and enums of a program. -/
structure Decls where
  /-- Each class with its fields. -/
  classes : List (String × List (String × Ty))
  /-- Each enum with its cases and what each carries. -/
  enums : List (String × List (String × List Ty))
deriving Inhabited

def Decls.cls (D : Decls) (c : String) : Option (List (String × Ty)) := D.classes.lookup c
def Decls.enum (D : Decls) (e : String) : Option (List (String × List Ty)) := D.enums.lookup e

structure Program where
  decls : Decls
  body : Block

def Funs.tys : Funs → List (String × Ty)
  | .nil => []
  | .cons f ps r _ fs => (f, .fn (ps.map (·.2)) r) :: fs.tys

/-- `true` for `_` and for a name: they fit every value. -/
def Pat.all : Pat → Bool
  | .wild => true
  | .bind _ => true
  | _ => false

def Pats.all : Pats → Bool
  | .nil => true
  | .cons p ps => p.all && ps.all

def Pats.toList : Pats → List Pat
  | .nil => []
  | .cons p ps => p :: ps.toList

def Exp.isTrue : Exp → Bool
  | .bool true => true
  | _ => false

end ZenoCore

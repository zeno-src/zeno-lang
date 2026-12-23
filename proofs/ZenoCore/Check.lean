/-
The checker of the core, as functions that run, and the proof that what
they accept follows the type rules.

`infer D Γ e` is the type of `e`, or `none` when no rule gives one.
-/
import ZenoCore.Typing
namespace ZenoCore

/-- `some a` when `b` holds. -/
@[inline] def need (b : Bool) (a : α) : Option α := if b then some a else none

theorem need_eq {b : Bool} {a c : α} (h : need b a = some c) : b = true ∧ a = c := by
  unfold need at h; split at h
  · next k => cases h; exact ⟨k, rfl⟩
  · cases h

mutual
def patBinds (D : Decls) : Ty → Pat → Option (List (String × Ty))
  | _, .wild => some []
  | t, .bind x => some [(x, t)]
  | .int, .int _ => some []
  | .int, .range _ _ => some []
  | .bool, .bool _ => some []
  | .str, .str _ => some []
  | .opt _, .none => some []
  | .none, .none => some []
  | .opt t, .known p => patBinds D t p
  | .enum e, .case c ps =>
    match D.enum e with
    | none => none
    | some cs =>
      match caseTys cs c with
      | none => none
      | some ts => patsBinds D ts ps
  | _, _ => none
def patsBinds (D : Decls) : List Ty → Pats → Option (List (String × Ty))
  | [], .nil => some []
  | t :: ts, .cons p ps =>
    match patBinds D t p, patsBinds D ts ps with
    | some A, some B => some (A ++ B)
    | _, _ => none
  | _, _ => none
end

def sameBinds : List (String × Ty) → List (String × Ty) → Bool
  | [], [] => true
  | (x, t) :: A, (y, u) :: B => x == y && Ty.same t u && sameBinds A B
  | _, _ => false

/-- Does each of the patterns give exactly these names? -/
def altsGive (D : Decls) (t : Ty) (B : List (String × Ty)) : Pats → Bool
  | .nil => true
  | .cons p ps =>
    (match patBinds D t p with
      | some A => sameBinds A B
      | none => false) && altsGive D t B ps

/-- The names a case gives: those of its first pattern, if the others
give the same. -/
def altBinds (D : Decls) (t : Ty) : Pats → Option (List (String × Ty))
  | .nil => some []
  | .cons p ps =>
    match patBinds D t p with
    | none => none
    | some B => need (altsGive D t B (.cons p ps)) B

def isTy (a : Option Ty) (t : Ty) : Bool :=
  match a with
  | some b => Ty.same b t
  | none => false

def fitsTy (a : Option Ty) (t : Ty) : Bool :=
  match a with
  | some b => fits b t
  | none => false

mutual

def infer (D : Decls) : Ctx → Exp → Option Ty
  | _, .int n => need (inRange n) .int
  | _, .bool _ => some .bool
  | _, .str _ => some .str
  | _, .none => some .none
  | Γ, .var x =>
    match Γ.find x with
    | some (_, t) => some t
    | none => none
  | Γ, .known x =>
    match Γ.find x with
    | some (_, .opt t) => some t
    | _ => none
  | Γ, .neg e => need (isTy (infer D Γ e) .int) .int
  | Γ, .bnot e => need (isTy (infer D Γ e) .int) .int
  | Γ, .not e => need (isTy (infer D Γ e) .bool) .bool
  | Γ, .bin _ a b => need (isTy (infer D Γ a) .int && isTy (infer D Γ b) .int) .int
  | Γ, .cmp _ a b => need (isTy (infer D Γ a) .int && isTy (infer D Γ b) .int) .bool
  | Γ, .scmp _ a b => need (isTy (infer D Γ a) .str && isTy (infer D Γ b) .str) .bool
  | Γ, .eq _ a b =>
    match infer D Γ a, infer D Γ b with
    | some t, some u => need (canEq t u) .bool
    | _, _ => none
  | Γ, .and a b => need (isTy (infer D Γ a) .bool && isTy (infer D Γ b) .bool) .bool
  | Γ, .or a b => need (isTy (infer D Γ a) .bool && isTy (infer D Γ b) .bool) .bool
  | Γ, .isNone _ e =>
    match infer D Γ e with
    | some (.opt _) => some .bool
    | _ => none
  | Γ, .cond t c a b =>
    need (isTy (infer D Γ c) .bool && fitsTy (infer D Γ a) t && fitsTy (infer D Γ b) t) t
  | Γ, .call f args =>
    match infer D Γ f with
    | some (.fn ts r) => need (checkArgs D Γ args ts) r
    | _ => none
  | Γ, .lam ps r body =>
    match checkB D r false (bindCtx Γ ps) body with
    | some (_, out) => need (endOk r out) (.fn (ps.map (·.2)) r)
    | none => none
  | Γ, .list t es => need (checkAll D Γ es t) (.list t)
  | Γ, .len e =>
    match infer D Γ e with
    | some (.list _) => some .int
    | some .str => some .int
    | _ => none
  | Γ, .index a i =>
    match infer D Γ a with
    | some (.list t) => need (isTy (infer D Γ i) .int) t
    | _ => none
  | Γ, .append a e =>
    match infer D Γ a with
    | some (.list t) => need (fitsTy (infer D Γ e) t) .none
    | _ => none
  | Γ, .pop a =>
    match infer D Γ a with
    | some (.list t) => some t
    | _ => none
  | Γ, .lcat a b =>
    match infer D Γ a with
    | some (.list t) => need (isTy (infer D Γ b) (.list t)) (.list t)
    | _ => none
  | Γ, .scat a b => need (isTy (infer D Γ a) .str && isTy (infer D Γ b) .str) .str
  | Γ, .show e =>
    match infer D Γ e with
    | some t => need t.plain .str
    | none => none
  | Γ, .new c args =>
    match D.cls c with
    | some fs => need (checkArgs D Γ args (fs.map (·.2))) (.obj c)
    | none => none
  | Γ, .field e f =>
    match infer D Γ e with
    | some (.obj c) =>
      match D.cls c with
      | some fs => fieldTy fs f
      | none => none
    | _ => none
  | Γ, .case e c args =>
    match D.enum e with
    | some cs =>
      match caseTys cs c with
      | some ts => need (checkArgs D Γ args ts) (.enum e)
      | none => none
    | none => none
  | Γ, .mtch t e arms =>
    match infer D Γ e with
    | some u => need (checkEArms D Γ u t arms && covers D u arms.pats) t
    | none => none
  | Γ, .error _ e => need (isTy (infer D Γ e) .str) .err
  | Γ, .kindOf e => need (isTy (infer D Γ e) .err) .str
  | Γ, .msgOf e => need (isTy (infer D Γ e) .err) .str

def checkArgs (D : Decls) : Ctx → Exps → List Ty → Bool
  | _, .nil, [] => true
  | Γ, .cons e es, t :: ts => fitsTy (infer D Γ e) t && checkArgs D Γ es ts
  | _, _, _ => false

def checkAll (D : Decls) : Ctx → Exps → Ty → Bool
  | _, .nil, _ => true
  | Γ, .cons e es, t => fitsTy (infer D Γ e) t && checkAll D Γ es t

def checkShown (D : Decls) : Ctx → Exps → Bool
  | _, .nil => true
  | Γ, .cons e es =>
    (match infer D Γ e with
      | some t => t.plain
      | none => false) && checkShown D Γ es

def checkEArms (D : Decls) : Ctx → Ty → Ty → EArms → Bool
  | _, _, _, .nil => true
  | Γ, u, t, .cons ps test e arms =>
    match altBinds D u ps with
    | none => false
    | some B =>
      isTy (infer D (bindCtx Γ B) test) .bool && fitsTy (infer D (bindCtx Γ B) e) t &&
        checkEArms D Γ u t arms

/-- The names in sight after the statement, and whether the program
never goes on below it. -/
def checkS (D : Decls) : Ty → Bool → Ctx → Stmt → Option (Ctx × Bool)
  | _, _, Γ, .decl mu x t e => need (fitsTy (infer D Γ e) t) ((x, mu, t) :: Γ, false)
  | _, _, Γ, .assign x e =>
    match Γ.find x with
    | some (true, t) => need (fitsTy (infer D Γ e) t) (Γ, false)
    | _ => none
  | _, _, Γ, .setIndex a i e =>
    match infer D Γ a with
    | some (.list t) => need (isTy (infer D Γ i) .int && fitsTy (infer D Γ e) t) (Γ, false)
    | _ => none
  | _, _, Γ, .setField a f e =>
    match infer D Γ a with
    | some (.obj c) =>
      match D.cls c with
      | some fs =>
        match fieldTy fs f with
        | some t => need (fitsTy (infer D Γ e) t) (Γ, false)
        | none => none
      | none => none
    | _ => none
  | _, _, Γ, .expr e =>
    match infer D Γ e with
    | some _ => some (Γ, false)
    | none => none
  | _, _, Γ, .print es => need (checkShown D Γ es) (Γ, false)
  | r, loop, Γ, .ite c a b =>
    match checkB D r loop Γ a, checkB D r loop Γ b with
    | some (_, o₁), some (_, o₂) => need (isTy (infer D Γ c) .bool) (Γ, o₁ && o₂)
    | _, _ => none
  | r, _, Γ, .while c b =>
    match checkB D r true Γ b with
    | some _ => need (isTy (infer D Γ c) .bool) (Γ, false)
    | none => none
  | r, _, Γ, .forRange x lo hi step b =>
    match checkB D r true ((x, false, .int) :: Γ) b with
    | some _ =>
      need (isTy (infer D Γ lo) .int && isTy (infer D Γ hi) .int && isTy (infer D Γ step) .int)
        (Γ, false)
    | none => none
  | r, _, Γ, .forIn x e b =>
    match infer D Γ e with
    | some (.list t) =>
      match checkB D r true ((x, false, t) :: Γ) b with
      | some _ => some (Γ, false)
      | none => none
    | _ => none
  | _, loop, Γ, .brk => need loop (Γ, true)
  | _, loop, Γ, .cont => need loop (Γ, true)
  | r, _, Γ, .ret e => need (fitsTy (infer D Γ e) r) (Γ, true)
  | _, _, Γ, .raise e => need (isTy (infer D Γ e) .err) (Γ, true)
  | r, loop, Γ, .try b hs =>
    match checkB D r loop Γ b, checkHs D r loop Γ hs with
    | some (_, o₁), some o₂ => some (Γ, o₁ && o₂)
    | _, _ => none
  | _, _, Γ, .funs fs => need (checkFuns D (funsCtx Γ fs) fs) (funsCtx Γ fs, false)
  | r, loop, Γ, .mtch e arms =>
    match infer D Γ e with
    | some u =>
      match checkSArms D r loop Γ u arms with
      | some o => need (covers D u arms.pats) (Γ, o)
      | none => none
    | none => none

def checkB (D : Decls) : Ty → Bool → Ctx → Block → Option (Ctx × Bool)
  | _, _, Γ, .nil => some (Γ, false)
  | r, loop, Γ, .cons s b =>
    match checkS D r loop Γ s with
    | some (Γ₁, o₁) =>
      match checkB D r loop Γ₁ b with
      | some (Γ₂, o₂) => some (Γ₂, o₁ || o₂)
      | none => none
    | none => none

def checkSArms (D : Decls) : Ty → Bool → Ctx → Ty → SArms → Option Bool
  | _, _, _, _, .nil => some true
  | r, loop, Γ, u, .cons ps test b arms =>
    match altBinds D u ps with
    | none => none
    | some B =>
      match checkB D r loop (bindCtx Γ B) b, checkSArms D r loop Γ u arms with
      | some (_, o₁), some o₂ => need (isTy (infer D (bindCtx Γ B) test) .bool) (o₁ && o₂)
      | _, _ => none

def checkHs (D : Decls) : Ty → Bool → Ctx → Excepts → Option Bool
  | _, _, _, .nil => some true
  | r, loop, Γ, .cons _ x b hs =>
    match checkB D r loop ((x, false, .err) :: Γ) b, checkHs D r loop Γ hs with
    | some (_, o₁), some o₂ => some (o₁ && o₂)
    | _, _ => none

def checkFuns (D : Decls) : Ctx → Funs → Bool
  | _, .nil => true
  | Γ, .cons _ ps r body fs =>
    (match checkB D r false (bindCtx Γ ps) body with
      | some (_, o) => endOk r o
      | none => false) && checkFuns D Γ fs

end

def Program.check (p : Program) : Bool :=
  p.decls.ok && (checkB p.decls .none false [] p.body).isSome

/-! ### What the checker accepts follows the rules -/

variable {D : Decls}

mutual
theorem patBinds_ok : ∀ {p : Pat} {t B}, patBinds D t p = some B → HasPat D t p B := by
  intro p t B h
  cases p <;> cases t <;> simp only [patBinds] at h <;> try cases h
  all_goals try (constructor; done)
  case known.opt => exact .known (patBinds_ok h)
  case case.enum c ps e =>
    split at h
    · cases h
    · next hc =>
      split at h
      · cases h
      · next ht => exact .case hc ht (patsBinds_ok h)
theorem patsBinds_ok : ∀ {ps : Pats} {ts B}, patsBinds D ts ps = some B → HasPats D ts ps B := by
  intro ps ts B h
  cases ps <;> cases ts <;> simp only [patsBinds] at h <;> try cases h
  case nil.nil => exact .nil
  case cons.cons =>
    split at h
    · next a b => cases h; exact .cons (patBinds_ok a) (patsBinds_ok b)
    · cases h
end

theorem sameBinds_eq : ∀ {A B : List (String × Ty)}, sameBinds A B = true → A = B
  | [], [], _ => rfl
  | [], _ :: _, h => by simp [sameBinds] at h
  | _ :: _, [], h => by simp [sameBinds] at h
  | (x, t) :: A, (y, u) :: B, h => by
    simp only [sameBinds, Bool.and_eq_true, beq_iff_eq] at h
    rw [h.1.1, Ty.same_eq _ _ h.1.2, sameBinds_eq h.2]

theorem altsGive_ok : ∀ {ps : Pats}, altsGive D t B ps = true → HasAlts D t B ps
  | .nil, _ => .nil
  | .cons p ps, h => by
    simp only [altsGive, Bool.and_eq_true] at h
    obtain ⟨h, k⟩ := h
    split at h
    · next a => cases sameBinds_eq h; exact .cons (patBinds_ok a) (altsGive_ok k)
    · cases h

theorem altBinds_ok {ps : Pats} (h : altBinds D t ps = some B) : HasAlts D t B ps := by
  cases ps with
  | nil => exact .nil
  | cons p ps =>
    simp only [altBinds] at h
    split at h
    · cases h
    · have := need_eq h; cases this.2; exact altsGive_ok this.1

theorem isTy_eq {a : Option Ty} (h : isTy a t = true) : a = some t := by
  unfold isTy at h; split at h
  · rw [Ty.same_eq _ _ h]
  · cases h

theorem fitsTy_eq {a : Option Ty} (h : fitsTy a t = true) : ∃ u, a = some u ∧ fits u t = true := by
  unfold fitsTy at h; split at h
  · exact ⟨_, rfl, h⟩
  · cases h

mutual

theorem infer_ok : ∀ {e : Exp} {Γ t}, infer D Γ e = some t → HasE D Γ e t := by
  intro e Γ t h
  cases e <;> simp only [infer] at h
  case int => obtain ⟨a, rfl⟩ := need_eq h; exact .int a
  case bool => cases h; exact .bool
  case str => cases h; exact .str
  case none => cases h; exact .none
  case var => split at h <;> cases h; next a => exact .var a
  case known => split at h <;> cases h; next a => exact .known a
  case neg => obtain ⟨a, rfl⟩ := need_eq h; exact .neg (infer_ok (isTy_eq a))
  case bnot => obtain ⟨a, rfl⟩ := need_eq h; exact .bnot (infer_ok (isTy_eq a))
  case not => obtain ⟨a, rfl⟩ := need_eq h; exact .not (infer_ok (isTy_eq a))
  case bin =>
    obtain ⟨a, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at a
    exact .bin (infer_ok (isTy_eq a.1)) (infer_ok (isTy_eq a.2))
  case cmp =>
    obtain ⟨a, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at a
    exact .cmp (infer_ok (isTy_eq a.1)) (infer_ok (isTy_eq a.2))
  case scmp =>
    obtain ⟨a, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at a
    exact .scmp (infer_ok (isTy_eq a.1)) (infer_ok (isTy_eq a.2))
  case and =>
    obtain ⟨a, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at a
    exact .and (infer_ok (isTy_eq a.1)) (infer_ok (isTy_eq a.2))
  case or =>
    obtain ⟨a, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at a
    exact .or (infer_ok (isTy_eq a.1)) (infer_ok (isTy_eq a.2))
  case scat =>
    obtain ⟨a, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at a
    exact .scat (infer_ok (isTy_eq a.1)) (infer_ok (isTy_eq a.2))
  case eq =>
    split at h
    · next a b => obtain ⟨c, rfl⟩ := need_eq h; exact .eq (infer_ok a) (infer_ok b) c
    · cases h
  case isNone => split at h <;> cases h; next a => exact .isNone (infer_ok a)
  case cond =>
    obtain ⟨a, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at a
    obtain ⟨_, x, fx⟩ := fitsTy_eq a.1.2
    obtain ⟨_, y, fy⟩ := fitsTy_eq a.2
    exact .cond (infer_ok (isTy_eq a.1.1)) (infer_ok x) fx (infer_ok y) fy
  case call =>
    split at h
    · next a => obtain ⟨b, rfl⟩ := need_eq h; exact .call (infer_ok a) (checkArgs_ok b)
    · cases h
  case lam =>
    split at h
    · next a => obtain ⟨b, rfl⟩ := need_eq h; exact .lam (checkB_ok a) b
    · cases h
  case list => obtain ⟨a, rfl⟩ := need_eq h; exact .list (checkAll_ok a)
  case len =>
    split at h <;> cases h
    · next a => exact .lenL (infer_ok a)
    · next a => exact .lenS (infer_ok a)
  case index =>
    split at h
    · next a => obtain ⟨b, rfl⟩ := need_eq h; exact .index (infer_ok a) (infer_ok (isTy_eq b))
    · cases h
  case append =>
    split at h
    · next a =>
      obtain ⟨b, rfl⟩ := need_eq h
      obtain ⟨_, x, fx⟩ := fitsTy_eq b
      exact .append (infer_ok a) (infer_ok x) fx
    · cases h
  case pop => split at h <;> cases h; next a => exact .pop (infer_ok a)
  case lcat =>
    split at h
    · next a => obtain ⟨b, rfl⟩ := need_eq h; exact .lcat (infer_ok a) (infer_ok (isTy_eq b))
    · cases h
  case «show» =>
    split at h
    · next a => obtain ⟨b, rfl⟩ := need_eq h; exact .show (infer_ok a) b
    · cases h
  case new =>
    split at h
    · next a => obtain ⟨b, rfl⟩ := need_eq h; exact .new a (checkArgs_ok b)
    · cases h
  case field =>
    split at h
    · next a =>
      split at h
      · next b => exact .field (infer_ok a) b h
      · cases h
    · cases h
  case case =>
    split at h
    · next a =>
      split at h
      · next b => obtain ⟨c, rfl⟩ := need_eq h; exact .case a b (checkArgs_ok c)
      · cases h
    · cases h
  case mtch =>
    split at h
    · next a =>
      obtain ⟨b, rfl⟩ := need_eq h; simp only [Bool.and_eq_true] at b
      exact .mtch (infer_ok a) (checkEArms_ok b.1) b.2
    · cases h
  case error => obtain ⟨a, rfl⟩ := need_eq h; exact .error (infer_ok (isTy_eq a))
  case kindOf => obtain ⟨a, rfl⟩ := need_eq h; exact .kindOf (infer_ok (isTy_eq a))
  case msgOf => obtain ⟨a, rfl⟩ := need_eq h; exact .msgOf (infer_ok (isTy_eq a))

theorem checkArgs_ok : ∀ {es : Exps} {Γ ts}, checkArgs D Γ es ts = true → HasArgs D Γ es ts := by
  intro es Γ ts h
  cases es <;> cases ts <;> simp only [checkArgs] at h
  case nil.nil => exact .nil
  case cons.cons =>
    simp only [Bool.and_eq_true] at h
    obtain ⟨_, x, fx⟩ := fitsTy_eq h.1
    exact .cons (infer_ok x) fx (checkArgs_ok h.2)
  all_goals cases h

theorem checkAll_ok : ∀ {es : Exps} {Γ t}, checkAll D Γ es t = true → HasAll D Γ es t := by
  intro es Γ t h
  cases es <;> simp only [checkAll] at h
  case nil => exact .nil
  case cons =>
    simp only [Bool.and_eq_true] at h
    obtain ⟨_, x, fx⟩ := fitsTy_eq h.1
    exact .cons (infer_ok x) fx (checkAll_ok h.2)

theorem checkShown_ok : ∀ {es : Exps} {Γ}, checkShown D Γ es = true → HasShown D Γ es := by
  intro es Γ h
  cases es <;> simp only [checkShown] at h
  case nil => exact .nil
  case cons =>
    simp only [Bool.and_eq_true] at h
    obtain ⟨a, b⟩ := h
    split at a
    · next c => exact .cons (infer_ok c) a (checkShown_ok b)
    · cases a

theorem checkEArms_ok : ∀ {arms : EArms} {Γ u t}, checkEArms D Γ u t arms = true →
    HasEArms D Γ u t arms := by
  intro arms Γ u t h
  cases arms <;> simp only [checkEArms] at h
  case nil => exact .nil
  case cons =>
    split at h
    · cases h
    · next a =>
      simp only [Bool.and_eq_true] at h
      obtain ⟨_, x, fx⟩ := fitsTy_eq h.1.2
      exact .cons (altBinds_ok a) (infer_ok (isTy_eq h.1.1)) (infer_ok x) fx (checkEArms_ok h.2)

theorem checkS_ok : ∀ {s : Stmt} {r loop Γ Γ' o}, checkS D r loop Γ s = some (Γ', o) →
    HasS D r loop Γ s Γ' o := by
  intro s r loop Γ Γ' o h
  cases s <;> simp only [checkS] at h
  case decl =>
    obtain ⟨a, b⟩ := need_eq h; cases b
    obtain ⟨_, x, fx⟩ := fitsTy_eq a
    exact .decl (infer_ok x) fx
  case assign =>
    split at h
    · next c =>
      obtain ⟨a, b⟩ := need_eq h; cases b
      obtain ⟨_, x, fx⟩ := fitsTy_eq a
      exact .assign c (infer_ok x) fx
    · cases h
  case setIndex =>
    split at h
    · next c =>
      obtain ⟨a, b⟩ := need_eq h; cases b; simp only [Bool.and_eq_true] at a
      obtain ⟨_, x, fx⟩ := fitsTy_eq a.2
      exact .setIndex (infer_ok c) (infer_ok (isTy_eq a.1)) (infer_ok x) fx
    · cases h
  case setField =>
    split at h
    · next c =>
      split at h
      · next d =>
        split at h
        · next f =>
          obtain ⟨a, b⟩ := need_eq h; cases b
          obtain ⟨_, x, fx⟩ := fitsTy_eq a
          exact .setField (infer_ok c) d f (infer_ok x) fx
        · cases h
      · cases h
    · cases h
  case expr => split at h <;> cases h; next a => exact .expr (infer_ok a)
  case print => obtain ⟨a, b⟩ := need_eq h; cases b; exact .print (checkShown_ok a)
  case ite =>
    split at h
    · next a b =>
      obtain ⟨c, d⟩ := need_eq h; cases d
      exact .ite (infer_ok (isTy_eq c)) (checkB_ok a) (checkB_ok b)
    · cases h
  case «while» =>
    split at h
    · next q a =>
      obtain ⟨c, d⟩ := need_eq h; cases d
      exact .while (infer_ok (isTy_eq c)) (checkB_ok (Γ' := q.1) (o := q.2) a)
    · cases h
  case forRange =>
    split at h
    · next q a =>
      obtain ⟨c, d⟩ := need_eq h; cases d; simp only [Bool.and_eq_true] at c
      exact .forRange (infer_ok (isTy_eq c.1.1)) (infer_ok (isTy_eq c.1.2))
        (infer_ok (isTy_eq c.2)) (checkB_ok (Γ' := q.1) (o := q.2) a)
    · cases h
  case forIn =>
    split at h
    · next c =>
      split at h <;> cases h
      next q a => exact .forIn (infer_ok c) (checkB_ok (Γ' := q.1) (o := q.2) a)
    · cases h
  case brk => obtain ⟨a, b⟩ := need_eq h; cases b; cases a; exact .brk
  case cont => obtain ⟨a, b⟩ := need_eq h; cases b; cases a; exact .cont
  case ret =>
    obtain ⟨a, b⟩ := need_eq h; cases b
    obtain ⟨_, x, fx⟩ := fitsTy_eq a
    exact .ret (infer_ok x) fx
  case raise => obtain ⟨a, b⟩ := need_eq h; cases b; exact .raise (infer_ok (isTy_eq a))
  case «try» =>
    split at h
    · next a b => cases h; exact .try (checkB_ok a) (checkHs_ok b)
    · cases h
  case funs => obtain ⟨a, b⟩ := need_eq h; cases b; exact .funs (checkFuns_ok a)
  case mtch =>
    split at h
    · next a =>
      split at h
      · next b =>
        obtain ⟨c, d⟩ := need_eq h; cases d
        exact .mtch (infer_ok a) (checkSArms_ok b) c
      · cases h
    · cases h

theorem checkB_ok : ∀ {b : Block} {r loop Γ Γ' o}, checkB D r loop Γ b = some (Γ', o) →
    HasB D r loop Γ b Γ' o := by
  intro b r loop Γ Γ' o h
  cases b <;> simp only [checkB] at h
  case nil => cases h; exact .nil
  case cons =>
    split at h
    · next a =>
      split at h <;> cases h
      next b => exact .cons (checkS_ok a) (checkB_ok b)
    · cases h

theorem checkSArms_ok : ∀ {arms : SArms} {r loop Γ u o},
    checkSArms D r loop Γ u arms = some o → HasSArms D r loop Γ u arms o := by
  intro arms r loop Γ u o h
  cases arms <;> simp only [checkSArms] at h
  case nil => cases h; exact .nil
  case cons =>
    split at h
    · cases h
    · next a =>
      split at h
      · next b c =>
        obtain ⟨d, rfl⟩ := need_eq h
        exact .cons (altBinds_ok a) (infer_ok (isTy_eq d)) (checkB_ok b) (checkSArms_ok c)
      · cases h

theorem checkHs_ok : ∀ {hs : Excepts} {r loop Γ o}, checkHs D r loop Γ hs = some o →
    HasHs D r loop Γ hs o := by
  intro hs r loop Γ o h
  cases hs <;> simp only [checkHs] at h
  case nil => cases h; exact .nil
  case cons =>
    split at h
    · next a b => cases h; exact .cons (checkB_ok a) (checkHs_ok b)
    · cases h

theorem checkFuns_ok : ∀ {fs : Funs} {Γ}, checkFuns D Γ fs = true → HasFuns D Γ fs := by
  intro fs Γ h
  cases fs <;> simp only [checkFuns] at h
  case nil => exact .nil
  case cons =>
    simp only [Bool.and_eq_true] at h
    obtain ⟨a, b⟩ := h
    split at a
    · next c => exact .cons (checkB_ok c) a (checkFuns_ok b)
    · cases a

end

/-- What the checker accepts is well typed. -/
theorem Program.check_ok {p : Program} (h : p.check = true) : p.Typed := by
  simp only [Program.check, Bool.and_eq_true, Option.isSome_iff_exists] at h
  obtain ⟨d, ⟨Γ, o⟩, h⟩ := h
  exact ⟨d, Γ, o, checkB_ok h⟩

end ZenoCore

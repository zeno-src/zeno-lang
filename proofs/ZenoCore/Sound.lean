/-
Type soundness: a well-typed program of the core never gets `stuck`.

Each part of the evaluator is shown to give an answer that is `Safe`: a
value of the type the rules say, an error that a `try` can catch, one
of the two stops, or `timeout`; with every variable and every place on
the heap still holding a value of its type. By induction on the fuel,
all the parts together.
-/
import ZenoCore.Parts
namespace ZenoCore

variable {D : Decls}

/-- What a statement may end with. -/
def SigT (D : Decls) (r : Ty) (loop : Bool) (Γ : Ctx) (out : Bool) (S : STy) : Sig → Prop
  | .next ρ => out = false ∧ EnvT S Γ ρ
  | .brk => loop = true
  | .cont => loop = true
  | .ret v => VT D S v r

theorem SigT.weaken (h : SigT D r loop Γ o S g) (k : o = false → o' = false) :
    SigT D r loop Γ o' S g := by
  cases g with
  | next => exact ⟨k h.1, h.2⟩
  | brk => exact h
  | cont => exact h
  | ret => exact h

theorem SigT.leave (e : EnvT S Γ ρ) (h : SigT D r loop Γ' o S g)
    (k' : o = false → o' = false) : SigT D r loop Γ o' S (leave ρ g) := by
  cases g with
  | next => exact ⟨k' h.1, e⟩
  | brk => exact h
  | cont => exact h
  | ret => exact h

theorem Safe.catch {m : M α} {h : String → String → M α} {s : St} (hm : Safe D S (m s) Q)
    (k : ∀ S' k m s', S.le S' → StOK D S' s' → Safe D S' (h k m s') Q) :
    Safe D S (M.catch m h s) Q := by
  unfold M.catch
  cases e : m s with
  | raise a b s' => rw [e] at hm; obtain ⟨S', l, o⟩ := hm; exact (k _ _ _ _ l o).earlier l
  | ok => rw [e] at hm; exact hm
  | stop => trivial
  | timeout => trivial
  | stuck => rw [e] at hm; exact hm

/-- One of the cases that are left takes the value, whatever tests say. -/
def Left (ps : List Pat) (v : Val) : Prop := ∃ p ∈ ps, Fits p v

structure Main (D : Decls) (n : Nat) : Prop where
  eval : ∀ {Γ ρ e t S s}, HasE D Γ e t → EnvT S Γ ρ → StOK D S s →
    Safe D S (eval D n ρ e s) (Is D t)
  args : ∀ {Γ ρ es ts S s}, HasArgs D Γ es ts → EnvT S Γ ρ → StOK D S s →
    Safe D S (evals D n ρ es s) (fun S vs => VTs D S vs ts)
  all : ∀ {Γ ρ es t S s}, HasAll D Γ es t → EnvT S Γ ρ → StOK D S s →
    Safe D S (evals D n ρ es s) (fun S vs => ∀ v ∈ vs, VT D S v t)
  shown : ∀ {Γ ρ es S s}, HasShown D Γ es → EnvT S Γ ρ → StOK D S s →
    Safe D S (evals D n ρ es s) (fun S vs => ∀ v ∈ vs, Plain D S v)
  apply : ∀ {f vs ts r S s}, VT D S f (.fn ts r) → VTs D S vs ts → StOK D S s →
    Safe D S (apply D n f vs s) (Is D r)
  arms : ∀ {Γ ρ u t v arms S s}, HasEArms D Γ u t arms → VT D S v u → Left arms.pats v →
    EnvT S Γ ρ → StOK D S s → Safe D S (evalArms D n ρ v arms s) (Is D t)
  exec : ∀ {r loop Γ ρ st Γ' o S s}, HasS D r loop Γ st Γ' o → EnvT S Γ ρ → StOK D S s →
    Safe D S (exec D n ρ st s) (SigT D r loop Γ' o)
  execs : ∀ {r loop Γ ρ b Γ' o S s}, HasB D r loop Γ b Γ' o → EnvT S Γ ρ → StOK D S s →
    Safe D S (execs D n ρ b s) (SigT D r loop Γ' o)
  loop : ∀ {r loop Γ ρ c b Γ' o S s}, HasE D Γ c .bool → HasB D r true Γ b Γ' o →
    EnvT S Γ ρ → StOK D S s →
    Safe D S (whileLoop D n ρ c b s) (SigT D r loop Γ false)
  range : ∀ {r loop Γ ρ x hi step i b Γ' o S s}, HasB D r true ((x, false, .int) :: Γ) b Γ' o →
    inRange hi = true → step ≠ 0 → (0 < step → minInt ≤ i) → (step < 0 → i ≤ maxInt) →
    EnvT S Γ ρ → StOK D S s →
    Safe D S (rangeLoop D n ρ x hi step i b s) (SigT D r loop Γ false)
  items : ∀ {r loop Γ ρ x t vs b Γ' o S s}, HasB D r true ((x, false, t) :: Γ) b Γ' o →
    (∀ v ∈ vs, VT D S v t) → EnvT S Γ ρ → StOK D S s →
    Safe D S (listLoop D n ρ x vs b s) (SigT D r loop Γ false)
  handle : ∀ {r loop Γ ρ k m hs o S s}, HasHs D r loop Γ hs o → EnvT S Γ ρ → StOK D S s →
    Safe D S (handle D n ρ k m hs s) (SigT D r loop Γ o)
  sarms : ∀ {r loop Γ ρ u v arms o S s}, HasSArms D r loop Γ u arms o → VT D S v u →
    Left arms.pats v → EnvT S Γ ρ → StOK D S s →
    Safe D S (execArms D n ρ v arms s) (SigT D r loop Γ o)

theorem Main.zero : Main D 0 := by
  constructor
  all_goals intros
  · unfold ZenoCore.eval; exact True.intro
  · unfold ZenoCore.evals; exact True.intro
  · unfold ZenoCore.evals; exact True.intro
  · unfold ZenoCore.evals; exact True.intro
  · unfold ZenoCore.apply; exact True.intro
  · unfold ZenoCore.evalArms; exact True.intro
  · unfold ZenoCore.exec; exact True.intro
  · unfold ZenoCore.execs; exact True.intro
  · unfold ZenoCore.whileLoop; exact True.intro
  · unfold ZenoCore.rangeLoop; exact True.intro
  · unfold ZenoCore.listLoop; exact True.intro
  · unfold ZenoCore.handle; exact True.intro
  · unfold ZenoCore.execArms; exact True.intro

section
variable {n : Nat} (ih : Main D n)
include ih

theorem args_step (h : HasArgs D Γ es ts) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (evals D (n + 1) ρ es s) (fun S vs => VTs D S vs ts) := by
  cases h with
  | nil => simp only [evals]; exact Safe.pure o .nil
  | cons h f hs =>
    simp only [evals]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.args hs (e.mono l₁) o₁) fun S₂ vs s₂ l₂ o₂ t₂ => ?_
    exact Safe.pure o₂ (.cons ((t₁.mono l₂).fits f) t₂)

theorem all_step (h : HasAll D Γ es t) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (evals D (n + 1) ρ es s) (fun S vs => ∀ v ∈ vs, VT D S v t) := by
  cases h with
  | nil => simp only [evals]; exact Safe.pure o (by simp)
  | cons h f hs =>
    simp only [evals]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.all hs (e.mono l₁) o₁) fun S₂ vs s₂ l₂ o₂ t₂ => ?_
    refine Safe.pure o₂ fun w m => ?_
    rcases List.mem_cons.mp m with rfl | m
    · exact (t₁.mono l₂).fits f
    · exact t₂ w m

theorem shown_step (h : HasShown D Γ es) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (evals D (n + 1) ρ es s) (fun S vs => ∀ v ∈ vs, Plain D S v) := by
  cases h with
  | nil => simp only [evals]; exact Safe.pure o (by simp)
  | cons h p hs =>
    simp only [evals]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.shown hs (e.mono l₁) o₁) fun S₂ vs s₂ l₂ o₂ t₂ => ?_
    refine Safe.pure o₂ fun w m => ?_
    rcases List.mem_cons.mp m with rfl | m
    · exact ⟨_, t₁.mono l₂, p⟩
    · exact t₂ w m

theorem apply_step (h : VT D S f (.fn ts r)) (hv : VTs D S vs ts) (o : StOK D S s) :
    Safe D S (ZenoCore.apply D (n + 1) f vs s) (Is D r) := by
  cases h with
  | clos e hb k =>
    simp only [ZenoCore.apply]
    refine Safe.bind (newVars_safe o e hv) fun S₁ ρ s₁ l₁ o₁ e₁ => ?_
    refine Safe.bind (ih.execs hb e₁ o₁) fun S₂ g s₂ l₂ o₂ hg => ?_
    cases g with
    | ret v => exact Safe.pure o₂ hg
    | next =>
      simp only [endOk, hg.1, Bool.false_or] at k
      exact Safe.pure o₂ (VT.fits .none k)
    | brk => cases hg
    | cont => cases hg

omit ih in
/-- After a case that did not take the value, a case below does. -/
theorem left_rest {ps qs : List Pat} {test : Exp}
    (h : Left ((if test.isTrue then ps else []) ++ qs) v)
    (k : test.isTrue = true → ∀ p ∈ ps, ¬ Fits p v) : Left qs v := by
  obtain ⟨p, m, f⟩ := h
  rcases List.mem_append.mp m with m | m
  · split at m
    · next e => exact absurd f (k e p m)
    · cases m
  · exact ⟨p, m, f⟩

omit ih in
theorem isTrue_eq (h : Exp.isTrue e = true) : e = .bool true := by
  unfold Exp.isTrue at h
  split at h
  · rfl
  · cases h

omit ih in
theorem eval_true (o : StOK D S s) :
    Safe D S (ZenoCore.eval D n ρ (.bool true) s) (fun _ v => v = .bool true) := by
  cases n with
  | zero => unfold ZenoCore.eval; exact True.intro
  | succ n => simp only [ZenoCore.eval]; exact Safe.pure o rfl

theorem arms_step (h : HasEArms D Γ u t arms) (hv : VT D S v u) (lf : Left arms.pats v)
    (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (evalArms D (n + 1) ρ v arms s) (Is D t) := by
  cases h with
  | nil => obtain ⟨p, m, _⟩ := lf; simp [EArms.pats] at m
  | cons ha ht he f hr =>
    rename_i test _ _ _
    simp only [evalArms]
    cases hm : matchAny _ v with
    | none =>
      exact ih.arms hr hv (left_rest lf fun _ => matchAny_none hm) e o
    | some bs =>
      refine Safe.bind (bindAll_safe o e (matchAny_ok ha hv hm)) fun S₁ ρ' s₁ l₁ o₁ e₁ => ?_
      refine Safe.bind (Q := fun S w => VT D S w .bool ∧ (test.isTrue = true → w = .bool true))
        ?_ fun S₂ w s₂ l₂ o₂ t₂ => ?_
      · by_cases c : test.isTrue = true
        · rw [isTrue_eq c]
          exact (eval_true o₁).weaken fun _ _ _ h => ⟨h ▸ .bool, fun _ => h⟩
        · exact (ih.eval ht e₁ o₁).weaken fun _ _ _ h => ⟨h, fun k => absurd k c⟩
      · refine Safe.bool t₂.1 fun b hb => ?_
        cases b
        · refine ih.arms hr ((hv.mono l₁).mono l₂) (left_rest lf fun c => ?_)
            ((e.mono l₁).mono l₂) o₂
          have := t₂.2 c
          rw [hb] at this; cases this
        · exact (ih.eval he (e₁.mono l₂) o₂).weaken fun _ _ _ h => VT.fits h f

theorem sarms_step (h : HasSArms D r loop Γ u arms out) (hv : VT D S v u)
    (lf : Left arms.pats v) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (execArms D (n + 1) ρ v arms s) (SigT D r loop Γ out) := by
  cases h with
  | nil => obtain ⟨p, m, _⟩ := lf; simp [SArms.pats] at m
  | cons ha ht hb hr =>
    rename_i test _ _ _ _ _
    simp only [execArms]
    cases hm : matchAny _ v with
    | none =>
      exact (ih.sarms hr hv (left_rest lf fun _ => matchAny_none hm) e o).weaken
        fun _ g _ hg => hg.weaken fun k => by simp [k]
    | some bs =>
      refine Safe.bind (bindAll_safe o e (matchAny_ok ha hv hm)) fun S₁ ρ' s₁ l₁ o₁ e₁ => ?_
      refine Safe.bind (Q := fun S w => VT D S w .bool ∧ (test.isTrue = true → w = .bool true))
        ?_ fun S₂ w s₂ l₂ o₂ t₂ => ?_
      · by_cases c : test.isTrue = true
        · rw [isTrue_eq c]
          exact (eval_true o₁).weaken fun _ _ _ h => ⟨h ▸ .bool, fun _ => h⟩
        · exact (ih.eval ht e₁ o₁).weaken fun _ _ _ h => ⟨h, fun k => absurd k c⟩
      · have e₂ := (e.mono l₁).mono l₂
        refine Safe.bool t₂.1 fun b hb' => ?_
        cases b
        · refine (ih.sarms hr ((hv.mono l₁).mono l₂) (left_rest lf fun c => ?_) e₂ o₂).weaken
            fun _ g _ hg => hg.weaken fun k => by simp [k]
          have := t₂.2 c
          rw [hb'] at this; cases this
        · refine Safe.bind (ih.execs hb (e₁.mono l₂) o₂) fun S₃ g s₃ l₃ o₃ hg => ?_
          exact Safe.pure o₃ (hg.leave (e₂.mono l₃) fun k => by simp [k])

theorem handle_step (h : HasHs D r loop Γ hs out) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (ZenoCore.handle D (n + 1) ρ k m hs s) (SigT D r loop Γ out) := by
  cases h with
  | nil => simp only [ZenoCore.handle]; exact Safe.fail o
  | cons hb hr =>
    simp only [ZenoCore.handle]
    split
    · refine Safe.bind (newVar_safe (m := false) o e .err) fun S₁ ρ' s₁ l₁ o₁ e₁ => ?_
      refine Safe.bind (ih.execs hb e₁ o₁) fun S₂ g s₂ l₂ o₂ hg => ?_
      exact Safe.pure o₂ (hg.leave ((e.mono l₁).mono l₂) fun k => by simp [k])
    · exact (ih.handle hr e o).weaken fun _ g _ hg => hg.weaken fun k => by simp [k]

theorem execs_step (h : HasB D r loop Γ b Γ' out) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (ZenoCore.execs D (n + 1) ρ b s) (SigT D r loop Γ' out) := by
  cases h with
  | nil => simp only [ZenoCore.execs]; exact Safe.pure o ⟨rfl, e⟩
  | cons h hs =>
    simp only [ZenoCore.execs]
    refine Safe.bind (ih.exec h e o) fun S₁ g s₁ l₁ o₁ hg => ?_
    cases g with
    | next ρ' =>
      exact (ih.execs hs hg.2 o₁).weaken fun _ g _ h => h.weaken fun k => by simp [k, hg.1]
    | brk => exact Safe.pure o₁ hg
    | cont => exact Safe.pure o₁ hg
    | ret v => exact Safe.pure o₁ hg

omit ih in
/-- What a loop does after its body. -/
theorem loop_goes {g : Sig} {again : M Sig} (hg : SigT D r true Γ' o' S g) (e : EnvT S Γ ρ)
    (o : StOK D S s) (k : Safe D S (again s) (SigT D r loop Γ false)) :
    Safe D S ((match (generalizing := false) g with
      | .brk => pure (.next ρ)
      | .ret v => pure (.ret v)
      | _ => again : M Sig) s) (SigT D r loop Γ false) := by
  cases g with
  | next => exact k
  | brk => exact Safe.pure o ⟨rfl, e⟩
  | cont => exact k
  | ret v => exact Safe.pure o hg

theorem loop_step (hc : HasE D Γ c .bool) (hb : HasB D r true Γ b Γ' o')
    (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (whileLoop D (n + 1) ρ c b s) (SigT D r loop Γ false) := by
  simp only [whileLoop]
  refine Safe.bind (ih.eval hc e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
  have e₁ := e.mono l₁
  refine Safe.bool t₁ fun b _ => ?_
  cases b
  · exact Safe.pure o₁ ⟨rfl, e₁⟩
  · refine Safe.bind (ih.execs hb e₁ o₁) fun S₂ g s₂ l₂ o₂ hg => ?_
    exact loop_goes hg (e₁.mono l₂) o₂ (ih.loop hc hb (e₁.mono l₂) o₂)

theorem range_step (hb : HasB D r true ((x, false, .int) :: Γ) b Γ' o')
    (hh : inRange hi = true) (hs : step ≠ 0) (lo : 0 < step → minInt ≤ i)
    (up : step < 0 → i ≤ maxInt) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (rangeLoop D (n + 1) ρ x hi step i b s) (SigT D r loop Γ false) := by
  simp only [rangeLoop]
  simp only [inRange, Bool.and_eq_true, decide_eq_true_eq] at hh
  split
  · next g =>
    have hi' : inRange i = true := by
      simp only [inRange, Bool.and_eq_true, decide_eq_true_eq]
      unfold rangeGoes at g
      split at g <;> simp only [decide_eq_true_eq] at g <;> omega
    refine Safe.bind (newVar_safe (m := false) o e (.int hi')) fun S₁ ρ' s₁ l₁ o₁ e₁ => ?_
    refine Safe.bind (ih.execs hb e₁ o₁) fun S₂ g s₂ l₂ o₂ hg => ?_
    have e₂ := (e.mono l₁).mono l₂
    refine loop_goes hg e₂ o₂ (ih.range hb ?_ hs ?_ ?_ e₂ o₂)
    · simp only [inRange, Bool.and_eq_true, decide_eq_true_eq]; exact hh
    · intro p; have := lo p; omega
    · intro p; have := up p; omega
  · exact Safe.pure o ⟨rfl, e⟩

theorem items_step (hb : HasB D r true ((x, false, t) :: Γ) b Γ' o')
    (hv : ∀ v ∈ vs, VT D S v t) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (listLoop D (n + 1) ρ x vs b s) (SigT D r loop Γ false) := by
  cases vs with
  | nil => simp only [listLoop]; exact Safe.pure o ⟨rfl, e⟩
  | cons v vs =>
    simp only [listLoop]
    refine Safe.bind (newVar_safe (m := false) o e (hv v List.mem_cons_self))
      fun S₁ ρ' s₁ l₁ o₁ e₁ => ?_
    refine Safe.bind (ih.execs hb e₁ o₁) fun S₂ g s₂ l₂ o₂ hg => ?_
    have e₂ := (e.mono l₁).mono l₂
    exact loop_goes hg e₂ o₂ (ih.items hb
      (fun v m => ((hv v (List.mem_cons_of_mem _ m)).mono l₁).mono l₂) e₂ o₂)

omit ih in
theorem VTs.get : ∀ {vs : List Val} {ts : List Ty} {i : Nat}, VTs D S vs ts → ts[i]? = some t →
    ∃ v, vs[i]? = some v ∧ VT D S v t
  | _, _, _, .nil, k => by simp at k
  | _, _, 0, .cons h _, k => by simp at k; subst k; exact ⟨_, by simp, h⟩
  | _, _, i + 1, .cons _ h, k => by
    simp only [List.getElem?_cons_succ] at k ⊢; exact h.get k

omit ih in
theorem VTs.length : ∀ {vs : List Val} {ts : List Ty}, VTs D S vs ts → vs.length = ts.length
  | _, _, .nil => rfl
  | _, _, .cons _ h => by simp [h.length]

omit ih in
theorem funsEnv_ok : ∀ {fs : Funs} {Γ : Ctx} {ρ : Env} {l : Nat} {S : STy}, EnvT S Γ ρ →
    (∀ i t, (fs.tys.map (·.2))[i]? = some t → S.cells[l + i]? = some t) →
    EnvT S (funsCtx Γ fs) (funsEnv ρ fs l)
  | .nil, _, _, _, _, e, _ => e
  | .cons f ps r _ fs, _, _, l, _, e, h => by
    refine funsEnv_ok (fs := fs) (.cons (h 0 _ (by simp [Funs.tys])) e) fun i t k => ?_
    have := h (i + 1) t (by simpa [Funs.tys] using k)
    rwa [show l + 1 + i = l + (i + 1) by omega]

omit ih in
theorem funsVals_ok : ∀ {fs : Funs}, HasFuns D Γ fs → EnvT S Γ ρ →
    VTs D S (funsVals ρ fs) (fs.tys.map (·.2))
  | .nil, _, _ => .nil
  | .cons _ _ _ _ _, .cons hb k hs, e => .cons (.clos e hb k) (funsVals_ok hs e)

omit ih in
theorem newFuns_safe (h : HasFuns D (funsCtx Γ fs) fs) (e : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (newFuns ρ fs s) (fun S ρ => EnvT S (funsCtx Γ fs) ρ) := by
  have l := STy.leCell S (fs.tys.map (·.2))
  have e' : EnvT { S with cells := S.cells ++ fs.tys.map (·.2) } (funsCtx Γ fs)
      (funsEnv ρ fs s.cells.size) := by
    refine funsEnv_ok (e.mono l) fun i t k => ?_
    show (S.cells ++ fs.tys.map (·.2))[s.cells.size + i]? = some t
    rw [← o.ncells, List.getElem?_append_right (by omega)]
    simpa using k
  have hv := funsVals_ok h e'
  refine ⟨_, l, ⟨?_, o.nheap, ?_, ?_⟩, e'⟩
  · simp [o.ncells, funsVals_length]
  · intro i t k
    rcases Nat.lt_or_ge i S.cells.length with c | c
    · rw [List.getElem?_append_left c] at k
      obtain ⟨w, hw, wt⟩ := o.cells k
      refine ⟨w, ?_, wt.mono l⟩
      rw [Array.getElem?_append_left (by rw [← o.ncells]; exact c)]; exact hw
    · rw [List.getElem?_append_right c] at k
      obtain ⟨w, hw, wt⟩ := hv.get k
      refine ⟨w, ?_, wt⟩
      rw [Array.getElem?_append_right (by rw [← o.ncells]; exact c), ← o.ncells]
      simpa [o.ncells] using hw
  · intro i t k
    obtain ⟨w, hw, wt⟩ := o.heap k
    exact ⟨w, hw, wt.mono l⟩

omit ih in
theorem pick_mem {ps qs : List Pat} {b : Bool} (h : p ∈ (if b then ps else []) ++ qs) :
    p ∈ ps ∨ p ∈ qs := by
  rcases List.mem_append.mp h with h | h
  · split at h
    · exact .inl h
    · cases h
  · exact .inr h

omit ih in
theorem sarms_pats : ∀ {arms : SArms} {o}, HasSArms D r loop Γ u arms o →
    ∀ p ∈ arms.pats, ∃ B, HasPat D u p B
  | .nil, _, _, _, m => by simp [SArms.pats] at m
  | .cons _ _ _ arms, _, .cons ha _ _ hr, p, m => by
    rcases pick_mem m with m | m
    · exact ⟨_, ha.each p m⟩
    · exact sarms_pats hr p m

omit ih in
theorem earms_pats : ∀ {arms : EArms}, HasEArms D Γ u t arms →
    ∀ p ∈ arms.pats, ∃ B, HasPat D u p B
  | .nil, _, _, m => by simp [EArms.pats] at m
  | .cons _ _ _ arms, .cons ha _ _ _ hr, p, m => by
    rcases pick_mem m with m | m
    · exact ⟨_, ha.each p m⟩
    · exact earms_pats hr p m

theorem exec_step (d : D.ok = true) (h : HasS D r loop Γ st Γ' out) (e : EnvT S Γ ρ)
    (o : StOK D S s) : Safe D S (ZenoCore.exec D (n + 1) ρ st s) (SigT D r loop Γ' out) := by
  cases h with
  | decl h f =>
    rename_i mu _
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (newVar_safe (m := mu) o₁ (e.mono l₁) (VT.fits t₁ f)) fun S₂ ρ' s₂ l₂ o₂ e₂ => ?_
    exact Safe.pure o₂ ⟨rfl, e₂⟩
  | assign hx h f =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (writeVar_safe o₁ (e.mono l₁) hx (VT.fits t₁ f)) fun S₂ _ s₂ l₂ o₂ _ => ?_
    exact Safe.pure o₂ ⟨rfl, (e.mono l₁).mono l₂⟩
  | setIndex ha hi h f =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.eval ha (e.mono l₁) o₁) fun S₂ a s₂ l₂ o₂ t₂ => ?_
    refine Safe.bind (ih.eval hi ((e.mono l₁).mono l₂) o₂) fun S₃ i s₃ l₃ o₃ t₃ => ?_
    refine Safe.int t₃ fun i _ => ?_
    refine Safe.list o₃ (t₂.mono l₃) fun l vs hl hv => ?_
    refine Safe.bind (setItem_safe o₃ hl hv (VT.fits ((t₁.mono l₂).mono l₃) f))
      fun S₄ _ s₄ l₄ o₄ _ => ?_
    exact Safe.pure o₄ ⟨rfl, (((e.mono l₁).mono l₂).mono l₃).mono l₄⟩
  | setField ha hc hf h f =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.eval ha (e.mono l₁) o₁) fun S₂ a s₂ l₂ o₂ t₂ => ?_
    refine Safe.obj o₂ t₂ fun l fs vs hl hc' hv => ?_
    rw [hc] at hc'; cases hc'
    dsimp only; rw [hc]
    refine Safe.bind (store_safe o₂ hl (.obj hc (setAt_ok hv hf (VT.fits (t₁.mono l₂) f))))
      fun S₃ _ s₃ l₃ o₃ _ => ?_
    exact Safe.pure o₃ ⟨rfl, ((e.mono l₁).mono l₂).mono l₃⟩
  | expr h =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.pure o₁ ⟨rfl, e.mono l₁⟩
  | print h =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.shown h e o) fun S₁ vs s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (showTops_safe d o₁ t₁) fun S₂ ts s₂ l₂ o₂ _ => ?_
    refine Safe.bind (Q := Any) ⟨S₂, STy.le.refl _, ⟨o₂.ncells, o₂.nheap, o₂.cells, o₂.heap⟩, trivial⟩
      fun S₃ _ s₃ l₃ o₃ _ => ?_
    exact Safe.pure o₃ ⟨rfl, ((e.mono l₁).mono l₂).mono l₃⟩
  | ite hc ha hb =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval hc e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    have e₁ := e.mono l₁
    refine Safe.bool t₁ fun b _ => ?_
    cases b
    · refine Safe.bind (ih.execs hb e₁ o₁) fun S₂ g s₂ l₂ o₂ hg => ?_
      exact Safe.pure o₂ (hg.leave (e₁.mono l₂) fun k => by simp [k])
    · refine Safe.bind (ih.execs ha e₁ o₁) fun S₂ g s₂ l₂ o₂ hg => ?_
      exact Safe.pure o₂ (hg.leave (e₁.mono l₂) fun k => by simp [k])
  | «while» hc hb => simp only [ZenoCore.exec]; exact ih.loop hc hb e o
  | forRange h₁ h₂ h₃ hb =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h₁ e o) fun S₁ v₁ s₁ l₁ o₁ t₁ => ?_
    refine Safe.int t₁ fun lo hlo => ?_
    refine Safe.bind (ih.eval h₂ (e.mono l₁) o₁) fun S₂ v₂ s₂ l₂ o₂ t₂ => ?_
    refine Safe.int t₂ fun hi hhi => ?_
    refine Safe.bind (ih.eval h₃ ((e.mono l₁).mono l₂) o₂) fun S₃ v₃ s₃ l₃ o₃ t₃ => ?_
    refine Safe.int t₃ fun step _ => ?_
    split
    · exact Safe.fail o₃
    · next ne =>
      simp only [inRange, Bool.and_eq_true, decide_eq_true_eq] at hlo
      exact (ih.range hb hhi ne (fun _ => hlo.1) (fun _ => hlo.2)
        (((e.mono l₁).mono l₂).mono l₃) o₃)
  | forIn h hb =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.list o₁ t₁ fun l vs hl hv => ?_
    exact ih.items hb hv (e.mono l₁) o₁
  | brk => simp only [ZenoCore.exec]; exact Safe.pure o rfl
  | cont => simp only [ZenoCore.exec]; exact Safe.pure o rfl
  | ret h f =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.pure o₁ (VT.fits t₁ f)
  | raise h =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.err t₁ fun p => ?_
    exact Safe.fail o₁
  | «try» hb hh =>
    simp only [ZenoCore.exec]
    refine Safe.catch ?_ fun S₁ k m s₁ l₁ o₁ => ?_
    · refine Safe.bind (ih.execs hb e o) fun S₁ g s₁ l₁ o₁ hg => ?_
      exact Safe.pure o₁ (hg.leave (e.mono l₁) fun k => by simp [k])
    · exact (ih.handle hh (e.mono l₁) o₁).weaken fun _ g _ hg => hg.weaken fun k => by simp [k]
  | funs h =>
    simp only [ZenoCore.exec]
    refine Safe.bind (newFuns_safe h e o) fun S₁ ρ' s₁ l₁ o₁ e₁ => ?_
    exact Safe.pure o₁ ⟨rfl, e₁⟩
  | mtch h ha hc =>
    simp only [ZenoCore.exec]
    refine Safe.bind (ih.eval h e o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact ih.sarms ha t₁ (covers_ok hc t₁ (sarms_pats ha)) (e.mono l₁) o₁

theorem eval_step (d : D.ok = true) (h : HasE D Γ e t) (en : EnvT S Γ ρ) (o : StOK D S s) :
    Safe D S (ZenoCore.eval D (n + 1) ρ e s) (Is D t) := by
  cases h with
  | int h => simp only [ZenoCore.eval]; exact Safe.pure o (.int h)
  | bool => simp only [ZenoCore.eval]; exact Safe.pure o .bool
  | str => simp only [ZenoCore.eval]; exact Safe.pure o .str
  | none => simp only [ZenoCore.eval]; exact Safe.pure o .none
  | var h => simp only [ZenoCore.eval]; exact readVar_safe o en h
  | known h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (readVar_safe o en h) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    unfold present; split
    · trivial
    · next ne =>
      cases t₁ with
      | optNone => exact absurd rfl ne
      | optSome t₁ => exact Safe.pure o₁ t₁
  | neg h | bnot h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.int t₁ fun a _ => chk_safe o₁
  | not h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.bool t₁ fun a _ => Safe.pure o₁ .bool
  | bin ha hb =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.int t₁ fun a _ => ?_
    refine Safe.bind (ih.eval hb (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    exact Safe.int t₂ fun b _ => binOp_safe o₂
  | cmp ha hb =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.int t₁ fun a _ => ?_
    refine Safe.bind (ih.eval hb (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    exact Safe.int t₂ fun b _ => Safe.pure o₂ .bool
  | scmp ha hb =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.str t₁ fun a => ?_
    refine Safe.bind (ih.eval hb (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    exact Safe.str t₂ fun b => Safe.pure o₂ .bool
  | scat ha hb =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.str t₁ fun a => ?_
    refine Safe.bind (ih.eval hb (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    exact Safe.str t₂ fun b => Safe.pure o₂ .str
  | eq ha hb c =>
    simp only [ZenoCore.eval]
    simp only [canEq, Bool.and_eq_true] at c
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.eval hb (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    refine Safe.bind ((eqv_safe d n).1 o₂ ⟨_, t₁.mono l₂, c.1.1⟩ ⟨_, t₂, c.1.2⟩)
      fun S₃ b s₃ l₃ o₃ _ => ?_
    exact Safe.pure o₃ .bool
  | and ha hb =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bool t₁ fun a _ => ?_
    cases a
    · exact Safe.pure o₁ .bool
    · exact ih.eval hb (en.mono l₁) o₁
  | or ha hb =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bool t₁ fun a _ => ?_
    cases a
    · exact ih.eval hb (en.mono l₁) o₁
    · exact Safe.pure o₁ .bool
  | isNone h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    split <;> exact Safe.pure o₁ .bool
  | cond hc ha fa hb fb =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval hc en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bool t₁ fun a _ => ?_
    cases a
    · exact (ih.eval hb (en.mono l₁) o₁).weaken fun _ _ _ h => VT.fits h fb
    · exact (ih.eval ha (en.mono l₁) o₁).weaken fun _ _ _ h => VT.fits h fa
  | call hf ha =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval hf en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.args ha (en.mono l₁) o₁) fun S₂ vs s₂ l₂ o₂ t₂ => ?_
    exact ih.apply (t₁.mono l₂) t₂ o₂
  | lam hb k => simp only [ZenoCore.eval]; exact Safe.pure o (.clos en hb k)
  | list h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.all h en o) fun S₁ vs s₁ l₁ o₁ t₁ => ?_
    refine (alloc_safe o₁ (.list (by simpa using t₁))).weaken ?_
    rintro _ _ _ ⟨l, rfl, h⟩; exact .list h
  | lenL h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    obtain ⟨l, rfl, hl⟩ := t₁.listInv
    exact Safe.list o₁ t₁ fun l vs _ _ => lengthOf_safe o₁
  | lenS h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    obtain ⟨t, rfl⟩ := t₁.strInv
    exact lengthOf_safe o₁
  | index ha hi =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.eval hi (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    refine Safe.int t₂ fun i _ => ?_
    exact Safe.list o₂ (t₁.mono l₂) fun l vs _ hv => getItem_safe o₂ hv
  | append ha h f =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.eval h (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    refine Safe.list o₂ (t₁.mono l₂) fun l vs hl hv => ?_
    refine Safe.bind (store_safe o₂ hl (.list ?_)) fun S₃ _ s₃ l₃ o₃ _ => Safe.pure o₃ .none
    intro x m
    rw [Array.toList_push] at m
    rcases List.mem_append.mp m with m | m
    · exact hv x m
    · rw [List.mem_singleton.mp m]; exact VT.fits t₂ f
  | pop ha =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.list o₁ t₁ fun l vs hl hv => popItem_safe o₁ hl hv
  | lcat ha hb =>
    rename_i t _
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval ha en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.bind (ih.eval hb (en.mono l₁) o₁) fun S₂ w s₂ l₂ o₂ t₂ => ?_
    refine Safe.list o₂ (t₁.mono l₂) fun l vs _ hv => ?_
    refine Safe.list o₂ t₂ fun l' ws _ hw => ?_
    refine (alloc_safe o₂ (.list (t := t) ?_)).weaken ?_
    · intro x m
      rw [Array.toList_append] at m
      rcases List.mem_append.mp m with m | m
      · exact hv x m
      · exact hw x m
    · rintro _ _ _ ⟨l, rfl, h⟩; exact .list h
  | «show» h p =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.bind (showTop_safe d o₁ ⟨_, t₁, p⟩) fun _ _ _ _ o₂ _ => Safe.pure o₂ .str
  | new hc ha =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.args ha en o) fun S₁ vs s₁ l₁ o₁ t₁ => ?_
    refine (alloc_safe o₁ (.obj hc t₁)).weaken ?_
    rintro _ _ _ ⟨l, rfl, h⟩; exact .obj h
  | field h hc hf =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    refine Safe.obj o₁ t₁ fun l fs vs _ hc' hv => ?_
    rw [hc] at hc'; cases hc'
    obtain ⟨w, hw, tw⟩ := fieldAt_ok hv hf
    dsimp only; rw [hc]; dsimp only; rw [hw]
    exact Safe.pure o₁ tw
  | case hc ht ha =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.args ha en o) fun S₁ vs s₁ l₁ o₁ t₁ => ?_
    exact Safe.pure o₁ (.enum hc ht t₁)
  | mtch h ha hc =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact ih.arms ha t₁ (covers_ok hc t₁ (earms_pats ha)) (en.mono l₁) o₁
  | error h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.str t₁ fun _ => Safe.pure o₁ .err
  | kindOf h | msgOf h =>
    simp only [ZenoCore.eval]
    refine Safe.bind (ih.eval h en o) fun S₁ v s₁ l₁ o₁ t₁ => ?_
    exact Safe.err t₁ fun _ => Safe.pure o₁ .str

theorem Main.succ (d : D.ok = true) : Main D (n + 1) where
  eval := eval_step ih d
  args := args_step ih
  all := all_step ih
  shown := shown_step ih
  apply := apply_step ih
  arms := arms_step ih
  exec := exec_step ih d
  execs := execs_step ih
  loop := loop_step ih
  range := range_step ih
  items := items_step ih
  handle := handle_step ih
  sarms := sarms_step ih

end

theorem Main.any (d : D.ok = true) : ∀ n, Main D n
  | 0 => Main.zero
  | n + 1 => (Main.any d n).succ d

/-! ### What it comes to -/

/-- How a run of a whole program may end. -/
inductive R.Fine : R α → Prop where
  | ok : (R.ok a s).Fine
  | raise : (R.raise k m s).Fine
  | stop : (R.stop w s).Fine
  | timeout : R.timeout.Fine

/-- **Type soundness.** With any fuel, a well-typed program ends well,
with an error of its own or with one of the two stops, or needs more
fuel. It never meets a value of the wrong type, a name that is not
there or a value no case takes. -/
theorem soundness (p : Program) (h : p.Typed) (fuel : Nat) : (p.run fuel).Fine := by
  obtain ⟨d, Γ, o, hb⟩ := h
  have ok : StOK p.decls {} {} :=
    ⟨rfl, rfl, fun h => by simp at h, fun h => by simp at h⟩
  have := (Main.any d fuel).execs hb .nil ok
  unfold Program.run
  cases e : execs p.decls fuel [] p.body {} with
  | ok => exact .ok
  | raise => exact .raise
  | stop => exact .stop
  | timeout => exact .timeout
  | stuck => rw [e] at this; exact this.elim

theorem never_stuck (p : Program) (h : p.Typed) (fuel : Nat) : p.run fuel ≠ .stuck := by
  intro e
  have := soundness p h fuel
  rw [e] at this
  cases this

end ZenoCore

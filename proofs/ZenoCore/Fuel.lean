/-
The answer of a program does not depend on the fuel: once there is
enough for an answer, more gives the same one. So "what the program
does" means something with no number in it.
-/
import ZenoCore.Semantics
namespace ZenoCore

/-- `b` answers as `a` does wherever `a` answers. -/
def M.le (a b : M α) : Prop := ∀ s, a s = .timeout ∨ a s = b s

theorem M.le.refl (a : M α) : a.le a := fun _ => .inr rfl
theorem M.le.at {a b : M α} (h : a.le b) (s : St) : a s = .timeout ∨ a s = b s := h s
theorem M.timeout_le (a : M α) : M.le timeout a := fun _ => .inl rfl

theorem M.bind_le {m m' : M α} {f f' : α → M β} (h : m.le m') (k : ∀ a, (f a).le (f' a)) :
    M.le (m >>= f) (m' >>= f') := by
  intro s
  show M.bind m f s = _ ∨ M.bind m f s = M.bind m' f' s
  unfold M.bind
  rcases h s with h | h
  · rw [h]; exact .inl rfl
  · rw [← h]
    cases m s with
    | ok a s => exact k a s
    | raise => exact .inr rfl
    | stop => exact .inr rfl
    | timeout => exact .inr rfl
    | stuck => exact .inr rfl

theorem M.catch_le {m m' : M α} {f f' : String → String → M α} (h : m.le m')
    (k : ∀ a b, (f a b).le (f' a b)) : M.le (M.catch m f) (M.catch m' f') := by
  intro s
  unfold M.catch
  rcases h s with h | h
  · rw [h]; exact .inl rfl
  · rw [← h]
    cases m s with
    | raise a b s => exact k a b s
    | ok => exact .inr rfl
    | stop => exact .inr rfl
    | timeout => exact .inr rfl
    | stuck => exact .inr rfl

theorem M.le.trans {a b c : M α} (h : a.le b) (k : b.le c) : a.le c := by
  intro s
  rcases h s with h | h
  · exact .inl h
  · rw [h]; exact k s

variable (D : Decls)

/-- With `m` for fuel each part of the evaluator answers as with `n`,
wherever that answers. -/
structure Up (n m : Nat) : Prop where
  eqv : ∀ v w, (eqv n v w).le (eqv m v w)
  eqvs : ∀ v w, (eqvs n v w).le (eqvs m v w)
  showIn : ∀ v, (showIn D n v).le (showIn D m v)
  showAll : ∀ v, (showAll D n v).le (showAll D m v)
  eval : ∀ ρ e, (eval D n ρ e).le (eval D m ρ e)
  evals : ∀ ρ e, (evals D n ρ e).le (evals D m ρ e)
  apply : ∀ f v, (apply D n f v).le (apply D m f v)
  arms : ∀ ρ v a, (evalArms D n ρ v a).le (evalArms D m ρ v a)
  exec : ∀ ρ s, (exec D n ρ s).le (exec D m ρ s)
  execs : ∀ ρ s, (execs D n ρ s).le (execs D m ρ s)
  loop : ∀ ρ c b, (whileLoop D n ρ c b).le (whileLoop D m ρ c b)
  range : ∀ ρ x h s i b, (rangeLoop D n ρ x h s i b).le (rangeLoop D m ρ x h s i b)
  items : ∀ ρ x v b, (listLoop D n ρ x v b).le (listLoop D m ρ x v b)
  handle : ∀ ρ k t h, (handle D n ρ k t h).le (handle D m ρ k t h)
  sarms : ∀ ρ v a, (execArms D n ρ v a).le (execArms D m ρ v a)

theorem Up.zero (m : Nat) : Up D 0 m := by
  constructor <;> intros <;> intro s <;> left
  · unfold ZenoCore.eqv; rfl
  · unfold ZenoCore.eqvs; rfl
  · unfold ZenoCore.showIn; rfl
  · unfold ZenoCore.showAll; rfl
  · unfold ZenoCore.eval; rfl
  · unfold ZenoCore.evals; rfl
  · unfold ZenoCore.apply; rfl
  · unfold evalArms; rfl
  · unfold ZenoCore.exec; rfl
  · unfold ZenoCore.execs; rfl
  · unfold whileLoop; rfl
  · unfold rangeLoop; rfl
  · unfold listLoop; rfl
  · unfold ZenoCore.handle; rfl
  · unfold execArms; rfl

attribute [local irreducible] M.le

variable {D} {n m : Nat} (ih : Up D n m)
include ih

theorem Up.showTop (v : Val) : (showTop D n v).le (showTop D m v) := by
  unfold ZenoCore.showTop; split
  · exact .refl _
  · exact ih.showIn _

theorem Up.showTops : ∀ vs : List Val, (showTops D n vs).le (showTops D m vs)
  | [] => .refl _
  | v :: vs => M.bind_le (ih.showTop v) fun _ => M.bind_le (Up.showTops vs) fun _ => .refl _

/-- Goes through both sides at once. -/
macro "both" : tactic => `(tactic| repeat' first
  | with_reducible first
    | apply M.bind_le
    | exact M.le.refl _
    | exact ih.eval _ _ | exact ih.evals _ _ | exact ih.execs _ _ | exact ih.exec _ _
    | exact ih.eqv _ _ | exact ih.eqvs _ _ | exact ih.showIn _ | exact ih.showAll _
    | exact ih.showTop _ | exact ih.showTops _ | exact ih.apply _ _ | exact ih.arms _ _ _
    | exact ih.loop _ _ _ | exact ih.range _ _ _ _ _ _ | exact ih.items _ _ _ _
    | exact ih.handle _ _ _ _ | exact ih.sarms _ _ _
    | apply M.catch_le
  | intro _
  | split)

theorem eval_up (ρ : Env) (e : Exp) : (eval D (n + 1) ρ e).le (eval D (m + 1) ρ e) := by
  cases e <;> simp only [eval] <;> both

theorem exec_up (ρ : Env) (s : Stmt) : (exec D (n + 1) ρ s).le (exec D (m + 1) ρ s) := by
  cases s <;> simp only [exec] <;> both

theorem eqv_up (v w : Val) : (eqv (n + 1) v w).le (eqv (m + 1) v w) := by
  cases v <;> cases w
  case enum.enum => unfold eqv; dsimp only; both
  case ref.ref =>
    unfold M.le eqv; intro s; dsimp only
    split
    · exact (ih.eqvs _ _).at s
    · split
      · exact (ih.eqvs _ _).at s
      · exact .inr rfl
    · exact .inr rfl
    · exact .inr rfl
  all_goals (unfold eqv; dsimp only; with_reducible exact .refl _)

theorem showIn_up (v : Val) : (showIn D (n + 1) v).le (showIn D (m + 1) v) := by
  cases v <;> simp only [showIn] <;> try both
  unfold M.le; intro s; dsimp only
  split
  · exact M.bind_le (ih.showAll _) (fun _ => .refl _) |>.at s
  · split
    · exact M.bind_le (ih.showAll _) (fun _ => .refl _) |>.at s
    · exact .inr rfl
  · exact .inr rfl

theorem Up.succ : Up D (n + 1) (m + 1) where
  eqv := eqv_up ih
  eqvs v w := by cases v <;> cases w <;> simp only [ZenoCore.eqvs] <;> both
  showIn := showIn_up ih
  showAll v := by cases v <;> simp only [ZenoCore.showAll] <;> both
  eval := eval_up ih
  evals ρ e := by cases e <;> simp only [ZenoCore.evals] <;> both
  apply f v := by cases f <;> simp only [ZenoCore.apply] <;> both
  arms ρ v a := by cases a <;> simp only [evalArms] <;> both
  exec := exec_up ih
  execs ρ b := by cases b <;> simp only [ZenoCore.execs] <;> both
  loop ρ c b := by simp only [whileLoop]; both
  range ρ x h s i b := by simp only [rangeLoop]; both
  items ρ x v b := by cases v <;> simp only [listLoop] <;> both
  handle ρ k t h := by cases h <;> simp only [ZenoCore.handle] <;> both
  sarms ρ v a := by cases a <;> simp only [execArms] <;> both

omit ih in
theorem Up.any (D : Decls) (k : Nat) : ∀ n, Up D n (n + k)
  | 0 => Up.zero D _
  | n + 1 => by rw [show n + 1 + k = n + k + 1 by omega]; exact (Up.any D k n).succ

omit ih in
/-- **More fuel, same answer.** -/
theorem fuel_enough (p : Program) {n : Nat} (h : p.run n ≠ .timeout) (k : Nat) :
    p.run (n + k) = p.run n := by
  rcases ((Up.any p.decls k n).execs [] p.body).at {} with e | e
  · exact absurd e h
  · exact e.symm

omit ih in
/-- Two runs that both answer give the same answer, whatever their
fuel: what a program does is one thing. -/
theorem one_answer (p : Program) (m n : Nat) (h : p.run m ≠ .timeout) (k : p.run n ≠ .timeout) :
    p.run m = p.run n := by
  rcases Nat.le_total m n with l | l
  · obtain ⟨j, rfl⟩ := Nat.le.dest l; exact (fuel_enough p h j).symm
  · obtain ⟨j, rfl⟩ := Nat.le.dest l; exact fuel_enough p k j

end ZenoCore

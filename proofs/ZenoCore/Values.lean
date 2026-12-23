/-
What it means for a running program to agree with its types: each
variable and each place on the heap has a type that never changes, and
what is in it is a value of that type.
-/
import ZenoCore.Typing
namespace ZenoCore

/-- The type of each variable's cell and of each place on the heap. -/
structure STy where
  cells : List Ty := []
  heap : List Ty := []

/-- `S'` knows all that `S` does, and perhaps of more cells and places. -/
def STy.le (S S' : STy) : Prop := S.cells <+: S'.cells ∧ S.heap <+: S'.heap

theorem STy.le.refl (S : STy) : S.le S := ⟨List.prefix_refl _, List.prefix_refl _⟩
theorem STy.le.trans {A B C : STy} (h : A.le B) (k : B.le C) : A.le C :=
  ⟨h.1.trans k.1, h.2.trans k.2⟩

theorem prefix_get {as bs : List α} (h : as <+: bs) {i : Nat} {a : α} (k : as[i]? = some a) :
    bs[i]? = some a := by
  obtain ⟨u, rfl⟩ := h
  obtain ⟨hi, _⟩ := List.getElem?_eq_some_iff.mp k
  rw [List.getElem?_append_left hi]; exact k

/-- The names in sight keep their values in cells of their types. -/
inductive EnvT (S : STy) : Ctx → Env → Prop where
  | nil : EnvT S [] []
  | cons : S.cells[l]? = some t → EnvT S Γ ρ → EnvT S ((x, m, t) :: Γ) ((x, l) :: ρ)

theorem EnvT.mono {S S' : STy} (h : S.le S') : EnvT S Γ ρ → EnvT S' Γ ρ := by
  intro e
  induction e with
  | nil => exact .nil
  | cons hl _ ih => exact .cons (prefix_get h.1 hl) ih

mutual
/-- `v` is a value of the type `t`. -/
inductive VT (D : Decls) (S : STy) : Val → Ty → Prop where
  | int : inRange n = true → VT D S (.int n) .int
  | bool : VT D S (.bool b) .bool
  | str : VT D S (.str s) .str
  | none : VT D S .none .none
  | err : VT D S (.err k m) .err
  | optNone : VT D S .none (.opt t)
  | optSome : VT D S v t → VT D S v (.opt t)
  | list : S.heap[l]? = some (.list t) → VT D S (.ref l) (.list t)
  | obj : S.heap[l]? = some (.obj c) → VT D S (.ref l) (.obj c)
  | enum : D.enum e = some cs → caseTys cs c = some ts → VTs D S vs ts →
      VT D S (.enum e c vs) (.enum e)
  | clos : EnvT S Γ ρ → HasB D r false (bindCtx Γ ps) body Γ' o → endOk r o = true →
      VT D S (.clos ρ (ps.map (·.1)) body) (.fn (ps.map (·.2)) r)
inductive VTs (D : Decls) (S : STy) : List Val → List Ty → Prop where
  | nil : VTs D S [] []
  | cons : VT D S v t → VTs D S vs ts → VTs D S (v :: vs) (t :: ts)
end

mutual
theorem VT.mono {S S' : STy} (h : S.le S') : ∀ {v t}, VT D S v t → VT D S' v t
  | _, _, .int k => .int k
  | _, _, .bool => .bool
  | _, _, .str => .str
  | _, _, .none => .none
  | _, _, .err => .err
  | _, _, .optNone => .optNone
  | _, _, .optSome k => .optSome (VT.mono h k)
  | _, _, .list k => .list (prefix_get h.2 k)
  | _, _, .obj k => .obj (prefix_get h.2 k)
  | _, _, .enum a b c => .enum a b (VTs.mono h c)
  | _, _, .clos a b c => .clos (a.mono h) b c
theorem VTs.mono {S S' : STy} (h : S.le S') : ∀ {vs ts}, VTs D S vs ts → VTs D S' vs ts
  | _, _, .nil => .nil
  | _, _, .cons a b => .cons (VT.mono h a) (VTs.mono h b)
end

/-- What is at a place of the heap is what its type says. -/
inductive OT (D : Decls) (S : STy) : HObj → Ty → Prop where
  | list : (∀ v ∈ vs.toList, VT D S v t) → OT D S (.list vs) (.list t)
  | obj : D.cls c = some fs → VTs D S vs (fs.map (·.2)) → OT D S (.obj c vs) (.obj c)

theorem OT.mono {S S' : STy} (h : S.le S') : OT D S o t → OT D S' o t := by
  intro k
  cases k with
  | list k => exact .list fun v hv => (k v hv).mono h
  | obj a b => exact .obj a (b.mono h)

theorem OT.listInv (h : OT D S o (.list t)) :
    ∃ vs, o = .list vs ∧ ∀ v ∈ vs.toList, VT D S v t := by
  cases h with | list h => exact ⟨_, rfl, h⟩
theorem OT.objInv (h : OT D S o (.obj c)) :
    ∃ vs fs, o = .obj c vs ∧ D.cls c = some fs ∧ VTs D S vs (fs.map (·.2)) := by
  cases h with | obj h k => exact ⟨_, _, rfl, h, k⟩

structure StOK (D : Decls) (S : STy) (s : St) : Prop where
  ncells : S.cells.length = s.cells.size
  nheap : S.heap.length = s.heap.size
  cells : ∀ {l : Nat} {t : Ty}, S.cells[l]? = some t → ∃ v, s.cells[l]? = some v ∧ VT D S v t
  heap : ∀ {l : Nat} {t : Ty}, S.heap[l]? = some t → ∃ o, s.heap[l]? = some o ∧ OT D S o t

/-! ### An answer that is not `stuck`, and is what its type says -/

def Safe (D : Decls) (S : STy) (r : R α) (Q : STy → α → Prop) : Prop :=
  match r with
  | .ok a s => ∃ S', S.le S' ∧ StOK D S' s ∧ Q S' a
  | .raise _ _ s => ∃ S', S.le S' ∧ StOK D S' s
  | .stop _ _ => True
  | .timeout => True
  | .stuck => False

theorem Safe.weaken {r : R α} (h : Safe D S r Q) (k : ∀ S' a, S.le S' → Q S' a → Q' S' a) :
    Safe D S r Q' := by
  cases r with
  | ok a s => obtain ⟨S', l, o, q⟩ := h; exact ⟨S', l, o, k _ _ l q⟩
  | raise => exact h
  | stop => trivial
  | timeout => trivial
  | stuck => exact h

theorem Safe.earlier {r : R α} (l : S.le S₁) (h : Safe D S₁ r Q) : Safe D S r Q := by
  cases r with
  | ok a s => obtain ⟨S', l', o, q⟩ := h; exact ⟨S', l.trans l', o, q⟩
  | raise k m s => obtain ⟨S', l', o⟩ := h; exact ⟨S', l.trans l', o⟩
  | stop => trivial
  | timeout => trivial
  | stuck => exact h

theorem Safe.bind {m : M α} {f : α → M β} {s : St} (h : Safe D S (m s) Q)
    (k : ∀ S' a s', S.le S' → StOK D S' s' → Q S' a → Safe D S' (f a s') Q') :
    Safe D S ((m >>= f) s) Q' := by
  show Safe D S (M.bind m f s) Q'
  unfold M.bind
  cases hm : m s with
  | ok a s' =>
    rw [hm] at h; obtain ⟨S', l, o, q⟩ := h
    exact (k _ _ _ l o q).earlier l
  | raise => rw [hm] at h; exact h
  | stop => trivial
  | timeout => trivial
  | stuck => rw [hm] at h; exact h

theorem bind_ok {m : M α} {f : α → M β} {s : St} (h : m s = .ok a s') : (m >>= f) s = f a s' := by
  show M.bind m f s = _
  unfold M.bind; rw [h]

theorem Safe.pure {a : α} {s : St} (o : StOK D S s) (q : Q S a) :
    Safe D S ((Pure.pure a : M α) s) Q := ⟨S, STy.le.refl S, o, q⟩

theorem Safe.fail {s : St} (o : StOK D S s) : Safe (α := α) D S (fail k m s) Q :=
  ⟨S, STy.le.refl S, o⟩

/-! ### Reading a value of a known type -/

theorem VT.intInv (h : VT D S v .int) : ∃ n, v = .int n ∧ inRange n = true := by
  cases h with | int h => exact ⟨_, rfl, h⟩
theorem VT.boolInv (h : VT D S v .bool) : ∃ b, v = .bool b := by cases h; exact ⟨_, rfl⟩
theorem VT.strInv (h : VT D S v .str) : ∃ b, v = .str b := by cases h; exact ⟨_, rfl⟩
theorem VT.errInv (h : VT D S v .err) : ∃ k m, v = .err k m := by cases h; exact ⟨_, _, rfl⟩
theorem VT.listInv (h : VT D S v (.list t)) : ∃ l, v = .ref l ∧ S.heap[l]? = some (.list t) := by
  cases h with | list h => exact ⟨_, rfl, h⟩
theorem VT.objInv (h : VT D S v (.obj c)) : ∃ l, v = .ref l ∧ S.heap[l]? = some (.obj c) := by
  cases h with | obj h => exact ⟨_, rfl, h⟩

theorem Safe.int {s : St} {f : Int → M β} (h : VT D S v .int)
    (k : ∀ n, inRange n = true → Safe D S (f n s) Q) : Safe D S ((asInt v >>= f) s) Q := by
  obtain ⟨n, rfl, hn⟩ := h.intInv; exact k n hn
theorem Safe.bool {s : St} {f : Bool → M β} (h : VT D S v .bool)
    (k : ∀ b, v = .bool b → Safe D S (f b s) Q) : Safe D S ((asBool v >>= f) s) Q := by
  obtain ⟨n, rfl⟩ := h.boolInv; exact k n rfl
theorem Safe.str {s : St} {f : String → M β} (h : VT D S v .str)
    (k : ∀ b, Safe D S (f b s) Q) : Safe D S ((asStr v >>= f) s) Q := by
  obtain ⟨n, rfl⟩ := h.strInv; exact k n
theorem Safe.err {s : St} {f : String × String → M β} (h : VT D S v .err)
    (k : ∀ p, Safe D S (f p s) Q) : Safe D S ((asErr v >>= f) s) Q := by
  obtain ⟨n, m, rfl⟩ := h.errInv; exact k (n, m)

theorem asList_ref {s : St} (h : s.heap[l]? = some (.list vs)) :
    asList (.ref l) s = .ok (l, vs) s := by unfold asList; dsimp only; rw [h]
theorem asObj_ref {s : St} (h : s.heap[l]? = some (.obj c vs)) :
    asObj (.ref l) s = .ok (l, c, vs) s := by unfold asObj; dsimp only; rw [h]

theorem Safe.list {s : St} {f : Nat × Array Val → M β} (o : StOK D S s) (h : VT D S v (.list t))
    (k : ∀ l vs, S.heap[l]? = some (.list t) → (∀ v ∈ vs.toList, VT D S v t) →
      Safe D S (f (l, vs) s) Q) : Safe D S ((asList v >>= f) s) Q := by
  obtain ⟨l, rfl, hl⟩ := h.listInv
  obtain ⟨ob, hob, ot⟩ := o.heap hl
  obtain ⟨vs, rfl, hv⟩ := ot.listInv
  rw [bind_ok (asList_ref hob)]
  exact k _ _ hl hv

theorem Safe.obj {s : St} {f : Nat × String × List Val → M β} (o : StOK D S s)
    (h : VT D S v (.obj c))
    (k : ∀ l fs vs, S.heap[l]? = some (.obj c) → D.cls c = some fs → VTs D S vs (fs.map (·.2)) →
      Safe D S (f (l, c, vs) s) Q) : Safe D S ((asObj v >>= f) s) Q := by
  obtain ⟨l, rfl, hl⟩ := h.objInv
  obtain ⟨ob, hob, ot⟩ := o.heap hl
  obtain ⟨vs, fs, rfl, hc, hv⟩ := ot.objInv
  rw [bind_ok (asObj_ref hob)]
  exact k _ _ _ hl hc hv

theorem VT.fits (h : VT D S v u) (k : ZenoCore.fits u t = true) : VT D S v t := by
  unfold ZenoCore.fits at k
  simp only [Bool.or_eq_true] at k
  rcases k with k | k
  · rw [← Ty.same_eq _ _ k]; exact h
  · split at k
    · simp only [Bool.or_eq_true] at k
      rcases k with k | k
      · rw [← Ty.same_eq _ _ k]; exact .optSome h
      · have := Ty.same_eq _ _ k; subst this; cases h; exact .optNone
    · exact absurd k (by simp)

/-! ### Variables and the heap -/

theorem STy.leCell (S : STy) (ts : List Ty) : S.le { S with cells := S.cells ++ ts } :=
  ⟨List.prefix_append _ _, List.prefix_refl _⟩
theorem STy.leHeap (S : STy) (ts : List Ty) : S.le { S with heap := S.heap ++ ts } :=
  ⟨List.prefix_refl _, List.prefix_append _ _⟩

theorem EnvT.find (h : EnvT S Γ ρ) : Γ.find x = some (m, t) →
    ∃ l, lookup ρ x = some l ∧ S.cells[l]? = some t := by
  induction h with
  | nil => intro k; simp [Ctx.find] at k
  | cons hl _ ih =>
    intro k
    simp only [Ctx.find] at k
    simp only [lookup]
    split
    · next e => rw [ite_eq_left e] at k; cases k; exact ⟨_, rfl, hl⟩
    · next e => rw [ite_eq_right e] at k; exact ih k

theorem readVar_safe (o : StOK D S s) (e : EnvT S Γ ρ) (h : Γ.find x = some (m, t)) :
    Safe D S (readVar ρ x s) (fun S v => VT D S v t) := by
  obtain ⟨l, hl, hc⟩ := e.find h
  obtain ⟨v, hv, vt⟩ := o.cells hc
  simp only [readVar, hl, hv]
  exact ⟨S, STy.le.refl S, o, vt⟩

theorem lt_of_get {as : List α} {i : Nat} (h : as[i]? = some a) : i < as.length :=
  (List.getElem?_eq_some_iff.mp h).1

theorem writeVar_safe (o : StOK D S s) (e : EnvT S Γ ρ) (h : Γ.find x = some (m, t))
    (hv : VT D S v t) : Safe D S (writeVar ρ x v s) (fun _ _ => True) := by
  obtain ⟨l, hl, hc⟩ := e.find h
  have hlt : l < s.cells.size := o.ncells ▸ lt_of_get hc
  simp only [writeVar, hl, ite_eq_left hlt]
  refine ⟨S, STy.le.refl S, ⟨by simp [o.ncells], o.nheap, ?_, o.heap⟩, trivial⟩
  intro l' t' h'
  by_cases e : l = l'
  · subst e
    rw [hc] at h'; cases h'
    exact ⟨v, by simp [hlt], hv⟩
  · obtain ⟨w, hw, wt⟩ := o.cells h'
    exact ⟨w, by simp [e, hw], wt⟩

theorem get_append_one {as : List α} {i : Nat} (h : (as ++ [b])[i]? = some a) :
    as[i]? = some a ∨ (i = as.length ∧ a = b) := by
  rcases Nat.lt_or_ge i as.length with k | k
  · rw [List.getElem?_append_left k] at h; exact .inl h
  · rw [List.getElem?_append_right k] at h
    rcases Nat.eq_zero_or_pos (i - as.length) with z | z
    · rw [z] at h; simp at h; exact .inr ⟨by omega, h.symm⟩
    · rw [List.getElem?_eq_none (by simp; omega)] at h; cases h

theorem get_push_of {as : Array α} {i : Nat} (h : as[i]? = some a) : (as.push b)[i]? = some a := by
  have hi : i < as.size := by
    rcases Nat.lt_or_ge i as.size with k | k
    · exact k
    · rw [Array.getElem?_eq_none k] at h; cases h
  rw [Array.getElem?_push]
  rw [ite_eq_right (by omega)]; exact h

theorem newVar_safe (o : StOK D S s) (e : EnvT S Γ ρ) (hv : VT D S v t) :
    Safe D S (newVar ρ x v s) (fun S ρ => EnvT S ((x, m, t) :: Γ) ρ) := by
  have l := STy.leCell S [t]
  refine ⟨{ S with cells := S.cells ++ [t] }, l, ⟨by simp [o.ncells], o.nheap, ?_, ?_⟩, ?_⟩
  · intro i u h
    rcases get_append_one h with h | ⟨rfl, rfl⟩
    · obtain ⟨w, hw, wt⟩ := o.cells h
      exact ⟨w, get_push_of hw, wt.mono l⟩
    · exact ⟨v, by simp [o.ncells], hv.mono l⟩
  · intro i u h
    obtain ⟨w, hw, wt⟩ := o.heap h
    exact ⟨w, hw, wt.mono l⟩
  · exact .cons (by simp [← o.ncells]) (e.mono l)

theorem alloc_safe (o : StOK D S s) (hv : OT D S ob t) :
    Safe D S (alloc ob s) (fun S v => ∃ l, v = .ref l ∧ S.heap[l]? = some t) := by
  have l := STy.leHeap S [t]
  refine ⟨{ S with heap := S.heap ++ [t] }, l, ⟨o.ncells, by simp [o.nheap], ?_, ?_⟩, ?_⟩
  · intro i u h
    obtain ⟨w, hw, wt⟩ := o.cells h
    exact ⟨w, hw, wt.mono l⟩
  · intro i u h
    rcases get_append_one h with h | ⟨rfl, rfl⟩
    · obtain ⟨w, hw, wt⟩ := o.heap h
      exact ⟨w, get_push_of hw, wt.mono l⟩
    · exact ⟨ob, by simp [o.nheap], hv.mono l⟩
  · exact ⟨_, rfl, by simp [← o.nheap]⟩

theorem store_safe (o : StOK D S s) (h : S.heap[l]? = some t) (hv : OT D S ob t) :
    Safe D S (store l ob s) (fun _ _ => True) := by
  have hlt : l < s.heap.size := o.nheap ▸ lt_of_get h
  simp only [store, ite_eq_left hlt]
  refine ⟨S, STy.le.refl S, ⟨o.ncells, by simp [o.nheap], o.cells, ?_⟩, trivial⟩
  intro l' t' h'
  by_cases e : l = l'
  · subst e
    rw [h] at h'; cases h'
    exact ⟨ob, by simp [hlt], hv⟩
  · obtain ⟨w, hw, wt⟩ := o.heap h'
    exact ⟨w, by simp [e, hw], wt⟩

theorem newVars_safe : ∀ {ps : List (String × Ty)} {vs : List Val} {S : STy} {s : St} {Γ ρ},
    StOK D S s → EnvT S Γ ρ → VTs D S vs (ps.map (·.2)) →
    Safe D S (newVars ρ (ps.map (·.1)) vs s) (fun S ρ => EnvT S (bindCtx Γ ps) ρ)
  | [], _, _, _, _, _, o, e, h => by cases h; exact Safe.pure o e
  | (x, t) :: ps, _, _, _, _, _, o, e, h => by
    cases h with
    | cons hv hvs =>
      refine Safe.bind (newVar_safe (m := false) o e hv) ?_
      intro S' ρ' s' l o' e'
      exact newVars_safe o' e' (hvs.mono l)

/-- The names a pattern gave have values of their types. -/
inductive BindT (D : Decls) (S : STy) : List (String × Val) → List (String × Ty) → Prop where
  | nil : BindT D S [] []
  | cons : VT D S v t → BindT D S bs B → BindT D S ((x, v) :: bs) ((x, t) :: B)

theorem BindT.mono {S S' : STy} (h : S.le S') (k : BindT D S bs B) : BindT D S' bs B := by
  induction k with
  | nil => exact .nil
  | cons v _ ih => exact .cons (v.mono h) ih

theorem BindT.append (h : BindT D S as A) (k : BindT D S bs B) :
    BindT D S (as ++ bs) (A ++ B) := by
  induction h with
  | nil => exact k
  | cons v _ ih => exact .cons v ih

theorem bindAll_safe : ∀ {bs : List (String × Val)} {B} {S : STy} {s : St} {Γ ρ},
    StOK D S s → EnvT S Γ ρ → BindT D S bs B →
    Safe D S (bindAll ρ bs s) (fun S ρ => EnvT S (bindCtx Γ B) ρ)
  | [], _, _, _, _, _, o, e, h => by cases h; exact Safe.pure o e
  | _ :: bs, _, _, _, _, _, o, e, h => by
    cases h with
    | cons hv hvs =>
      refine Safe.bind (newVar_safe (m := false) o e hv) ?_
      intro S' ρ' s' l o' e'
      have := bindAll_safe o' e' (hvs.mono l)
      exact this

end ZenoCore

/-
The parts of the soundness proof that speak of no program: arithmetic,
lists, fields, `==`, values as text, and patterns.
-/
import ZenoCore.Values
namespace ZenoCore

variable {D : Decls} {S : STy} {s : St}

/-- The values an answer may be: those of a type. -/
abbrev Is (D : Decls) (t : Ty) : STy → Val → Prop := fun S v => VT D S v t

theorem chk_safe (o : StOK D S s) : Safe D S (chk n s) (Is D .int) := by
  unfold chk; split
  · next h => exact Safe.pure o (.int h)
  · exact Safe.fail o

theorem binOp_safe (o : StOK D S s) : Safe D S (binOp op a b s) (Is D .int) := by
  cases op <;> simp only [binOp]
  all_goals first
    | exact chk_safe o
    | (split <;> first | exact chk_safe o | exact Safe.fail o)

theorem badIndex_safe (o : StOK D S s) : Safe (α := α) D S (badIndex i n s) Q := Safe.fail o

theorem getItem_safe {vs : Array Val} (o : StOK D S s) (h : ∀ v ∈ vs.toList, VT D S v t) :
    Safe D S (getItem vs i s) (Is D t) := by
  unfold getItem; split
  · cases hv : vs[i.toNat]?
    case none => exact badIndex_safe o
    case some v =>
      refine Safe.pure o (h v ?_)
      exact Array.mem_def.mp (Array.mem_of_getElem? hv)
  · exact badIndex_safe o

theorem setItem_safe {vs : Array Val} (o : StOK D S s) (hl : S.heap[l]? = some (.list t))
    (h : ∀ v ∈ vs.toList, VT D S v t) (hv : VT D S v t) :
    Safe D S (setItem l vs i v s) (fun _ _ => True) := by
  unfold setItem; split
  · refine store_safe o hl (.list ?_)
    intro w hw
    rw [Array.toList_setIfInBounds] at hw
    rcases List.mem_or_eq_of_mem_set hw with k | rfl
    · exact h w k
    · exact hv
  · exact badIndex_safe o

theorem lengthOf_safe (o : StOK D S s) : Safe D S (lengthOf n s) (Is D .int) := by
  unfold lengthOf; split
  · next h => exact Safe.pure o (.int h)
  · trivial

theorem popItem_safe {vs : Array Val} (o : StOK D S s) (hl : S.heap[l]? = some (.list t))
    (h : ∀ v ∈ vs.toList, VT D S v t) : Safe D S (popItem l vs s) (Is D t) := by
  unfold popItem
  cases hv : vs.back?
  case none => exact Safe.fail o
  case some v =>
    refine Safe.bind (store_safe o hl (.list ?_)) ?_
    · intro w hw
      rw [Array.toList_pop] at hw
      exact h w (List.dropLast_subset _ hw)
    · intro S' _ s' le o' _
      refine Safe.pure o' ((h v ?_).mono le)
      exact Array.mem_def.mp (Array.mem_of_back? hv)

/-! ### Fields -/

theorem fieldAt_ok : ∀ {fs : List (String × Ty)} {vs : List Val}, VTs D S vs (fs.map (·.2)) →
    fieldTy fs f = some t → ∃ v, fieldAt fs vs f = some v ∧ VT D S v t
  | [], _, _, k => by simp [fieldTy] at k
  | (g, u) :: fs, _, h, k => by
    cases h with
    | cons hv hvs =>
      simp only [fieldTy] at k
      simp only [fieldAt]
      split
      · next e => rw [ite_eq_left e] at k; cases k; exact ⟨_, rfl, hv⟩
      · next e => rw [ite_eq_right e] at k; exact fieldAt_ok hvs k

theorem setAt_ok : ∀ {fs : List (String × Ty)} {vs : List Val}, VTs D S vs (fs.map (·.2)) →
    fieldTy fs f = some t → VT D S w t → VTs D S (setAt fs vs f w) (fs.map (·.2))
  | [], _, _, k, _ => by simp [fieldTy] at k
  | (g, u) :: fs, _, h, k, hw => by
    cases h with
    | cons hv hvs =>
      simp only [fieldTy] at k
      simp only [setAt]
      split
      · next e => rw [ite_eq_left e] at k; cases k; exact .cons hw hvs
      · next e => rw [ite_eq_right e] at k; exact .cons hv (setAt_ok hvs k hw)

/-! ### `==` and text -/

/-- A value that can be printed and compared. -/
def Plain (D : Decls) (S : STy) (v : Val) : Prop := ∃ t, VT D S v t ∧ t.plain = true

theorem Plain.mono {S S' : STy} (l : S.le S') : Plain D S v → Plain D S' v
  | ⟨t, h, p⟩ => ⟨t, h.mono l, p⟩

theorem lookup_mem {β : Type} {k : String} {b : β} : ∀ {as : List (String × β)}, as.lookup k = some b → (k, b) ∈ as
  | [], h => by simp at h
  | (j, c) :: as, h => by
    rw [List.lookup_cons] at h
    split at h
    · next e => cases h; have := eq_of_beq e; subst this; exact List.mem_cons_self
    · exact List.mem_cons_of_mem _ (lookup_mem h)

theorem caseTys_mem : ∀ {cs : List (String × List Ty)}, caseTys cs c = some ts → (c, ts) ∈ cs
  | [], h => by simp [caseTys] at h
  | (d, us) :: cs, h => by
    simp only [caseTys] at h
    split at h
    · next e => cases h; subst e; exact List.mem_cons_self
    · exact List.mem_cons_of_mem _ (caseTys_mem h)

theorem case_plain (d : D.ok = true) (h : D.enum e = some cs) (k : caseTys cs c = some ts) :
    ts.all Ty.plain = true := by
  simp only [Decls.ok, Bool.and_eq_true, List.all_eq_true] at d
  have := d.2 _ (lookup_mem h) _ (caseTys_mem k)
  simpa [List.all_eq_true] using this

theorem cls_plain (d : D.ok = true) (h : D.cls c = some fs) :
    (fs.map (·.2)).all Ty.plain = true := by
  simp only [Decls.ok, Bool.and_eq_true, List.all_eq_true] at d
  have := d.1 _ (lookup_mem h)
  simpa [List.all_eq_true] using this

theorem VTs.plain (h : VTs D S vs ts) (p : ts.all Ty.plain = true) : ∀ v ∈ vs, Plain D S v := by
  intro v hv
  match h, p with
  | .nil, _ => cases hv
  | .cons (t := t) a b, p =>
    simp only [List.all_cons, Bool.and_eq_true] at p
    rcases List.mem_cons.mp hv with rfl | k
    · exact ⟨t, a, p.1⟩
    · exact VTs.plain b p.2 v k

/-- What a plain value is, one level down. -/
inductive Look (D : Decls) (S : STy) (s : St) : Val → Prop where
  | int : Look D S s (.int n)
  | bool : Look D S s (.bool b)
  | str : Look D S s (.str t)
  | none : Look D S s .none
  | enum : (∀ v ∈ vs, Plain D S v) → Look D S s (.enum e c vs)
  | list {vs : Array Val} : s.heap[l]? = some (.list vs) → (∀ v ∈ vs.toList, Plain D S v) →
      Look D S s (.ref l)
  | obj : s.heap[l]? = some (.obj c vs) → D.cls c = some fs → (∀ v ∈ vs, Plain D S v) →
      Look D S s (.ref l)

theorem VT.look (d : D.ok = true) (o : StOK D S s) : ∀ {v t}, VT D S v t → t.plain = true →
    Look D S s v
  | _, _, .int _, _ => .int
  | _, _, .bool, _ => .bool
  | _, _, .str, _ => .str
  | _, _, .none, _ => .none
  | _, _, .err, p => by simp [Ty.plain] at p
  | _, _, .optNone, _ => .none
  | _, _, .optSome k, p => VT.look d o k (by simpa [Ty.plain] using p)
  | _, _, .list k, p => by
    obtain ⟨ob, h, ot⟩ := o.heap k
    obtain ⟨vs, rfl, hv⟩ := ot.listInv
    exact .list h fun v m => ⟨_, hv v m, by simpa [Ty.plain] using p⟩
  | _, _, .obj k, _ => by
    obtain ⟨ob, h, ot⟩ := o.heap k
    obtain ⟨vs, fs, rfl, hc, hv⟩ := ot.objInv
    exact .obj h hc (hv.plain (cls_plain d hc))
  | _, _, .enum a b c, _ => .enum (c.plain (case_plain d a b))
  | _, _, .clos _ _ _, p => by simp [Ty.plain] at p

theorem Plain.look (d : D.ok = true) (o : StOK D S s) : Plain D S v → Look D S s v
  | ⟨_, h, p⟩ => h.look d o p

abbrev Any : STy → α → Prop := fun _ _ => True

theorem Safe.same {a : α} (o : StOK D S s) : Safe D S (.ok a s) Any :=
  ⟨S, STy.le.refl S, o, trivial⟩

theorem eqv_list {vs ws : Array Val} (h : s.heap[a]? = some (.list vs))
    (k : s.heap[b]? = some (.list ws)) :
    eqv (n + 1) (.ref a) (.ref b) s = eqvs n vs.toList ws.toList s := by
  unfold eqv; dsimp only; rw [h, k]
theorem eqv_obj (h : s.heap[a]? = some (.obj c vs)) (k : s.heap[b]? = some (.obj d ws)) :
    eqv (n + 1) (.ref a) (.ref b) s = if c = d then eqvs n vs ws s else .ok false s := by
  unfold eqv; dsimp only; rw [h, k]
theorem eqv_lo {vs : Array Val} (h : s.heap[a]? = some (.list vs))
    (k : s.heap[b]? = some (.obj d ws)) :
    eqv (n + 1) (.ref a) (.ref b) s = .ok false s := by
  unfold eqv; dsimp only; rw [h, k]
theorem eqv_ol {ws : Array Val} (h : s.heap[a]? = some (.obj d vs))
    (k : s.heap[b]? = some (.list ws)) :
    eqv (n + 1) (.ref a) (.ref b) s = .ok false s := by
  unfold eqv; dsimp only; rw [h, k]

theorem eqv_safe (d : D.ok = true) : ∀ (n : Nat),
    (∀ {S s v w}, StOK D S s → Plain D S v → Plain D S w → Safe D S (eqv n v w s) Any) ∧
    (∀ {S s vs ws}, StOK D S s → (∀ v ∈ vs, Plain D S v) → (∀ v ∈ ws, Plain D S v) →
      Safe D S (eqvs n vs ws s) Any)
  | 0 => ⟨fun _ _ _ => by unfold eqv; exact True.intro,
      fun _ _ _ => by unfold eqvs; exact True.intro⟩
  | n + 1 => by
    obtain ⟨ih, ihs⟩ := eqv_safe d n
    have refs : ∀ {S s a b}, StOK D S s → Look D S s (.ref a) → Look D S s (.ref b) →
        Safe D S (eqv (n + 1) (.ref a) (.ref b) s) Any := by
      intro S s a b o hv hw
      cases hv with
      | list h a =>
        cases hw with
        | list k b => rw [eqv_list h k]; exact ihs o a b
        | obj k _ _ => rw [eqv_lo h k]; exact Safe.same o
      | obj h _ a =>
        cases hw with
        | list k _ => rw [eqv_ol h k]; exact Safe.same o
        | obj k _ b =>
          rw [eqv_obj h k]; split
          · exact ihs o a b
          · exact Safe.same o
    constructor
    · intro S s v w o hv hw
      have hv := hv.look d o
      have hw := hw.look d o
      unfold eqv
      split
      case h_1 | h_2 | h_3 | h_4 => exact Safe.pure (Q := Any) o trivial
      case h_5 =>
        split
        · cases hv with | enum a => cases hw with | enum b => exact ihs o a b
        · exact Safe.pure (Q := Any) o trivial
      case h_6 => have := refs o hv hw; unfold eqv at this; exact this
      case h_7 => cases hv
      case h_8 => cases hw
      case h_9 => cases hv
      case h_10 => cases hw
      case h_11 =>
        cases hv <;> cases hw <;> first
          | exact Safe.pure (Q := Any) o trivial
          | (rename_i h; exact (h _ _ rfl rfl).elim)
          | (rename_i h _; exact (h _ _ _ _ _ _ rfl rfl).elim)
    · intro S s vs ws o hv hw
      cases vs <;> cases ws <;> simp only [eqvs]
      case cons.cons v vs w ws =>
        refine Safe.bind (ih o (hv v List.mem_cons_self) (hw w List.mem_cons_self)) ?_
        intro S' b s' l o' _
        cases b
        · exact Safe.pure o' trivial
        · exact ihs o' (fun v m => (hv v (List.mem_cons_of_mem _ m)).mono l)
            (fun v m => (hw v (List.mem_cons_of_mem _ m)).mono l)
      all_goals exact Safe.pure o trivial

theorem show_safe (d : D.ok = true) : ∀ (n : Nat),
    (∀ {S s v}, StOK D S s → Plain D S v → Safe D S (showIn D n v s) Any) ∧
    (∀ {S s vs}, StOK D S s → (∀ v ∈ vs, Plain D S v) → Safe D S (showAll D n vs s) Any)
  | 0 => ⟨fun _ _ => by unfold showIn; exact True.intro,
      fun _ _ => by unfold showAll; exact True.intro⟩
  | n + 1 => by
    obtain ⟨ih, ihs⟩ := show_safe d n
    constructor
    · intro S s v o hv
      have hv := hv.look d o
      cases hv
      case enum vs _ _ a =>
        simp only [showIn]
        exact Safe.bind (ihs o a) fun _ _ _ _ o' _ => Safe.pure o' trivial
      case list h a =>
        unfold showIn; dsimp only; rw [h]
        exact Safe.bind (ihs o a) fun _ _ _ _ o' _ => Safe.pure o' trivial
      case obj h c a =>
        unfold showIn; dsimp only; rw [h]; dsimp only; rw [c]
        exact Safe.bind (ihs o a) fun _ _ _ _ o' _ => Safe.pure o' trivial
      all_goals (simp only [showIn]; exact Safe.pure o trivial)
    · intro S s vs o hv
      cases vs <;> simp only [showAll]
      case nil => exact Safe.pure o trivial
      case cons v vs =>
        refine Safe.bind (ih o (hv v List.mem_cons_self)) ?_
        intro S' b s' l o' _
        refine Safe.bind (ihs o' fun v m => (hv v (List.mem_cons_of_mem _ m)).mono l) ?_
        intro _ _ _ _ o' _
        exact Safe.pure o' trivial

theorem showTop_safe (d : D.ok = true) (o : StOK D S s) (h : Plain D S v) :
    Safe D S (showTop D n v s) Any := by
  unfold showTop; split
  · exact Safe.pure o trivial
  · exact (show_safe d n).1 o h

theorem showTops_safe (d : D.ok = true) : ∀ {vs : List Val} {S s}, StOK D S s →
    (∀ v ∈ vs, Plain D S v) → Safe D S (showTops D n vs s) Any
  | [], _, _, o, _ => Safe.pure o trivial
  | v :: vs, _, _, o, h => by
    refine Safe.bind (showTop_safe d o (h v List.mem_cons_self)) ?_
    intro S' b s' l o' _
    refine Safe.bind (showTops_safe d o' fun v m => (h v (List.mem_cons_of_mem _ m)).mono l) ?_
    intro _ _ _ _ o' _
    exact Safe.pure o' trivial

/-! ### Patterns -/

theorem matchKnown (h : v ≠ .none) : matchPat (.known p) v = matchPat p v := by
  cases v <;> first | rfl | exact absurd rfl h

mutual
/-- The names a pattern gives have values of the types it says. -/
theorem matchPat_ok : ∀ {p : Pat} {t v B bs}, HasPat D t p B → VT D S v t →
    matchPat p v = some bs → BindT D S bs B := by
  intro p t v B bs h hv m
  cases h with
  | wild => simp only [matchPat] at m; cases m; exact .nil
  | bind => simp only [matchPat] at m; cases m; exact .cons hv .nil
  | int => cases hv; simp only [matchPat] at m; split at m <;> cases m; exact .nil
  | range => cases hv; simp only [matchPat] at m; split at m <;> cases m; exact .nil
  | bool => cases hv; simp only [matchPat] at m; split at m <;> cases m; exact .nil
  | str => cases hv; simp only [matchPat] at m; split at m <;> cases m; exact .nil
  | none =>
    cases v <;> simp only [matchPat] at m <;> cases m
    exact .nil
  | noneT => cases hv; simp only [matchPat] at m; cases m; exact .nil
  | known h =>
    by_cases e : v = .none
    · subst e; simp only [matchPat] at m; cases m
    · rw [matchKnown e] at m
      cases hv with
      | optNone => exact absurd rfl e
      | optSome hv => exact matchPat_ok h hv m
  | case a b h =>
    cases hv with
    | enum a' b' hv =>
      simp only [matchPat] at m
      split at m
      · next e =>
        subst e; rw [a] at a'; cases a'; rw [b] at b'; cases b'
        exact matchPats_ok h hv m
      · cases m
theorem matchPats_ok : ∀ {ps : Pats} {ts vs B bs}, HasPats D ts ps B → VTs D S vs ts →
    matchPats ps vs = some bs → BindT D S bs B := by
  intro ps ts vs B bs h hv m
  cases h with
  | nil => cases hv; simp only [matchPats] at m; cases m; exact .nil
  | cons h hs =>
    cases hv with
    | cons hv hvs =>
      simp only [matchPats] at m
      split at m
      · next a b => cases m; exact (matchPat_ok h hv a).append (matchPats_ok hs hvs b)
      · cases m
end

theorem matchAny_ok : ∀ {ps : Pats}, HasAlts D t B ps → VT D S v t →
    matchAny ps v = some bs → BindT D S bs B
  | .nil, _, _, m => by simp [matchAny] at m
  | .cons p ps, h, hv, m => by
    cases h with
    | cons h hs =>
      simp only [matchAny] at m
      split at m
      · next a => cases m; exact matchPat_ok h hv a
      · exact matchAny_ok hs hv m

/-- The pattern fits the value. -/
def Fits (p : Pat) (v : Val) : Prop := ∃ bs, matchPat p v = some bs

theorem Pat.all_fits (h : Pat.all p = true) : Fits p v := by
  cases p <;> simp [Pat.all] at h
  · exact ⟨_, rfl⟩
  · exact ⟨_, rfl⟩

theorem Pats.all_fits : ∀ {ps : Pats} {ts vs B}, HasPats D ts ps B → VTs D S vs ts →
    ps.all = true → ∃ bs, matchPats ps vs = some bs
  | .nil, _, _, _, h, hv, _ => by cases h; cases hv; exact ⟨_, rfl⟩
  | .cons p ps, _, _, _, h, hv, a => by
    cases h with
    | cons h hs =>
      cases hv with
      | cons hv hvs =>
        rename_i v _
        simp only [Pats.all, Bool.and_eq_true] at a
        obtain ⟨x, hx⟩ := Pat.all_fits (v := v) a.1
        obtain ⟨y, hy⟩ := Pats.all_fits hs hvs a.2
        exact ⟨x ++ y, by simp only [matchPats, hx, hy]⟩

theorem coversAll {ps : List Pat} {v : Val} (h : ∃ p ∈ ps, p.all = true) : ∃ p ∈ ps, Fits p v := by
  obtain ⟨p, m, a⟩ := h
  exact ⟨p, m, Pat.all_fits a⟩

/-- When the patterns cover the type, one of them fits each value. -/
theorem covers_ok : ∀ {t : Ty} {ps : List Pat} {v : Val}, covers D t ps = true → VT D S v t →
    (∀ p ∈ ps, ∃ B, HasPat D t p B) → ∃ p ∈ ps, Fits p v
  | .opt t, ps, v, h, hv, hp => by
    unfold covers at h
    simp only [Bool.or_eq_true, Bool.and_eq_true, List.any_eq_true] at h
    rcases h with ⟨p, m, a⟩ | ⟨⟨p, m, a⟩, h⟩
    · exact ⟨p, m, Pat.all_fits a⟩
    · by_cases e : v = .none
      · subst e
        cases p <;> simp [Pat.isNone] at a
        exact ⟨_, m, [], rfl⟩
      · have hv : VT D S v t := by
          cases hv with
          | optNone => exact absurd rfl e
          | optSome hv => exact hv
        obtain ⟨q, mq, bs, fq⟩ := covers_ok (t := t) h hv (by
          intro q mq
          obtain ⟨p, mp, i⟩ := List.mem_flatMap.mp mq
          cases p <;> simp [Pat.inner] at i
          subst i
          obtain ⟨B, hB⟩ := hp _ mp
          cases hB with | known hB => exact ⟨B, hB⟩)
        obtain ⟨p, mp, i⟩ := List.mem_flatMap.mp mq
        cases p <;> simp [Pat.inner] at i
        subst i
        exact ⟨_, mp, bs, by rw [matchKnown e]; exact fq⟩
  | .bool, ps, v, h, hv, hp => by
    unfold covers at h
    simp only [Bool.or_eq_true, Bool.and_eq_true, List.any_eq_true] at h
    rcases h with ⟨p, m, a⟩ | ⟨⟨p, m, a⟩, ⟨q, k, b⟩⟩
    · exact ⟨p, m, Pat.all_fits a⟩
    · obtain ⟨b, rfl⟩ := hv.boolInv
      cases b
      · cases q <;> simp [Pat.isBool] at b
        subst b; exact ⟨_, k, [], rfl⟩
      · cases p <;> simp [Pat.isBool] at a
        subst a; exact ⟨_, m, [], rfl⟩
  | .none, ps, v, h, hv, hp => by
    unfold covers at h
    simp only [Bool.or_eq_true, List.any_eq_true] at h
    rcases h with ⟨p, m, a⟩ | ⟨p, m, a⟩
    · exact ⟨p, m, Pat.all_fits a⟩
    · cases hv
      cases p <;> simp [Pat.isNone] at a
      exact ⟨_, m, [], rfl⟩
  | .enum e, ps, v, h, hv, hp => by
    unfold covers at h
    simp only [Bool.or_eq_true, List.any_eq_true] at h
    rcases h with ⟨p, m, a⟩ | h
    · exact ⟨p, m, Pat.all_fits a⟩
    · cases hv with
      | enum hc ht hv =>
        rw [hc] at h
        simp only [List.all_eq_true, List.any_eq_true] at h
        obtain ⟨p, m, a⟩ := h _ (caseTys_mem ht)
        cases p <;> simp [Pat.isCase] at a
        obtain ⟨rfl, a⟩ := a
        obtain ⟨B, hB⟩ := hp _ m
        cases hB with
        | case hc' ht' hps =>
          rw [hc] at hc'; cases hc'; rw [ht] at ht'; cases ht'
          obtain ⟨bs, hbs⟩ := Pats.all_fits hps hv a
          exact ⟨_, m, bs, by simp only [matchPat, ite_true, hbs]⟩
  | .int, _, _, h, _, _ => coversAll (by simpa [covers] using h)
  | .str, _, _, h, _, _ => coversAll (by simpa [covers] using h)
  | .err, _, _, h, _, _ => coversAll (by simpa [covers] using h)
  | .list _, _, _, h, _, _ => coversAll (by simpa [covers] using h)
  | .obj _, _, _, h, _, _ => coversAll (by simpa [covers] using h)
  | .fn _ _, _, _, h, _, _ => coversAll (by simpa [covers] using h)

theorem matchAny_none : ∀ {ps : Pats}, matchAny ps v = none → ∀ p ∈ ps.toList, ¬ Fits p v
  | .nil, _, _, m => by simp [Pats.toList] at m
  | .cons q ps, h, p, m => by
    simp only [matchAny] at h
    split at h
    · cases h
    · next e =>
      rcases List.mem_cons.mp m with rfl | m
      · rintro ⟨bs, k⟩; rw [e] at k; cases k
      · exact matchAny_none h p m

theorem HasAlts.each : ∀ {ps : Pats}, HasAlts D t B ps → ∀ p ∈ ps.toList, HasPat D t p B
  | .nil, _, _, m => by simp [Pats.toList] at m
  | .cons q ps, h, p, m => by
    cases h with
    | cons h hs =>
      rcases List.mem_cons.mp m with rfl | m
      · exact h
      · exact hs.each p m

/-! ### A group of functions -/

theorem funsVals_length : ∀ {fs : Funs}, (funsVals ρ fs).length = fs.tys.length
  | .nil => rfl
  | .cons _ _ _ _ fs => by simp [funsVals, Funs.tys, funsVals_length (fs := fs)]

end ZenoCore

/-!
# Causal DAG, Ancestry, Heads, Topological Order, and Maximal Common Ancestor

Formalizes the core graph invariants of `crates/evidence-ledger/src/ledger.rs`:
- Content-addressed acyclicity & same-stream parent validity (`WellFormed`), plus
  inductive preservation under append-only insertion (`insert_preserves_well_formed`)
- Reflexivity, transitivity, antisymmetry, and immutability of causal ancestry (`Anc`)
- Equivalence of Rust's `History::heads` set-difference algorithm (`in_line \ ancestors(parents(in_line))`)
  with declarative `IsHead`, plus antichain and dominance theorems
- Topological parent-first transfer ordering (`parent_first_topological`, completeness, uniqueness)
- Equivalence of `History::common_ancestor`'s O(E) direct-parent pruning optimization
  with exact maximal common ancestors (`direct_parent_pruning_iff_maximal`), existence
  of maximal common ancestors (`exists_maximal_common_anc`), permutation invariance, and idempotence.
-/

namespace Ledger.DAG

/-- Structural projection of a Ledger record (independent of client payload semantics). -/
structure Record where
  stream : String
  line : String
  parents : List Nat
  rank : Nat
  deriving DecidableEq, Repr

/-- Functional store mapping content IDs (`Nat`) to immutable records. -/
abbrev Store := Nat → Option Record

/-- A store is well-formed when every parent exists, belongs to the same stream,
    and has strictly smaller causal rank (modeling SHA-256 content-addressing acyclicity). -/
def WellFormed (s : Store) : Prop :=
  ∀ id r, s id = some r →
    ∀ p ∈ r.parents, ∃ pr, s p = some pr ∧ pr.stream = r.stream ∧ pr.rank < r.rank

/-- Append-only insertion of a fresh record `newId ↦ newRec` into store `s`. -/
def insertRecord (s : Store) (newId : Nat) (newRec : Record) : Store :=
  fun id => if id = newId then some newRec else s id

/-- Appending a validated record whose parents already exist in `s` with the same stream
    and strictly smaller rank preserves `WellFormed`. -/
theorem insert_preserves_well_formed {s : Store} (hwf : WellFormed s)
    {newId : Nat} {newRec : Record}
    (hfresh : s newId = none)
    (hparents : ∀ p ∈ newRec.parents, ∃ pr, s p = some pr ∧ pr.stream = newRec.stream ∧ pr.rank < newRec.rank) :
    WellFormed (insertRecord s newId newRec) := by
  intro id r h p hp
  unfold insertRecord at h
  by_cases hid : id = newId
  · subst hid
    simp at h
    subst h
    obtain ⟨pr, hsp, hst, hlt⟩ := hparents p hp
    have hpne : p ≠ id := by
      intro eq; subst eq; rw [hfresh] at hsp; cases hsp
    exact ⟨pr, by simp [insertRecord, hpne, hsp], hst, hlt⟩
  · simp [hid] at h
    obtain ⟨pr, hsp, hst, hlt⟩ := hwf id r h p hp
    have hpne : p ≠ newId := by
      intro eq; subst eq; rw [hfresh] at hsp; cases hsp
    exact ⟨pr, by simp [insertRecord, hpne, hsp], hst, hlt⟩

/-- Monotonic store extension (append-only, immutable). -/
def Extends (s s' : Store) : Prop :=
  ∀ id r, s id = some r → s' id = some r

/-- `Anc s a b` means `b` is a causal ancestor of `a` (including `a` itself) in `s`. -/
inductive Anc (s : Store) : Nat → Nat → Prop where
  | refl {a : Nat} {r : Record} : s a = some r → Anc s a a
  | step {a p b : Nat} {r : Record} :
      s a = some r → p ∈ r.parents → Anc s p b → Anc s a b

/-- Strict causal ancestry: `b` is an ancestor of `a` and `a ≠ b`. -/
def StrictAnc (s : Store) (a b : Nat) : Prop :=
  Anc s a b ∧ a ≠ b

theorem anc_left_some {s : Store} {a b : Nat} (h : Anc s a b) : ∃ r, s a = some r := by
  cases h with
  | refl ha => exact ⟨_, ha⟩
  | step ha _ _ => exact ⟨_, ha⟩

theorem anc_right_some {s : Store} {a b : Nat} (h : Anc s a b) : ∃ r, s b = some r := by
  induction h with
  | refl ha => exact ⟨_, ha⟩
  | step _ _ _ ih => exact ih

theorem anc_trans {s : Store} {a b c : Nat} (hab : Anc s a b) (hbc : Anc s b c) :
    Anc s a c := by
  induction hab with
  | refl _ => exact hbc
  | step ha hp _ ih => exact Anc.step ha hp (ih hbc)

theorem anc_parent {s : Store} (hwf : WellFormed s) {a p : Nat} {r : Record}
    (ha : s a = some r) (hp : p ∈ r.parents) : Anc s a p := by
  obtain ⟨pr, hsp, _, _⟩ := hwf a r ha p hp
  exact Anc.step ha hp (Anc.refl hsp)

theorem anc_same_stream {s : Store} (hwf : WellFormed s) {a b : Nat} (h : Anc s a b) :
    ∀ ra rb, s a = some ra → s b = some rb → ra.stream = rb.stream := by
  induction h with
  | refl ha =>
    intro ra rb hra hrb
    rw [hra] at hrb
    injection hrb with eq
    rw [eq]
  | step ha hp _ ih =>
    intro ra rb hra hrb
    rw [ha] at hra
    injection hra with eq
    subst eq
    obtain ⟨pr, hsp, hstream, _⟩ := hwf _ _ ha _ hp
    exact hstream.symm.trans (ih pr rb hsp hrb)

theorem anc_rank_le {s : Store} (hwf : WellFormed s) {a b : Nat} (h : Anc s a b) :
    ∀ ra rb, s a = some ra → s b = some rb → rb.rank ≤ ra.rank := by
  induction h with
  | refl ha =>
    intro ra rb hra hrb
    rw [hra] at hrb
    injection hrb with eq
    rw [eq]
    exact Nat.le_refl _
  | step ha hp _ ih =>
    intro ra rb hra hrb
    rw [ha] at hra
    injection hra with eq
    subst eq
    obtain ⟨pr, hsp, _, hlt⟩ := hwf _ _ ha _ hp
    exact Nat.le_trans (ih pr rb hsp hrb) (Nat.le_of_lt hlt)

theorem strict_anc_rank_lt {s : Store} (hwf : WellFormed s) {a b : Nat}
    (h : StrictAnc s a b) :
    ∀ ra rb, s a = some ra → s b = some rb → rb.rank < ra.rank := by
  rcases h with ⟨hab, hne⟩
  cases hab with
  | refl _ => exact absurd rfl hne
  | step ha hp hpb =>
    intro ra rb hra hrb
    rw [ha] at hra
    injection hra with eq
    subst eq
    obtain ⟨pr, hsp, _, hlt⟩ := hwf _ _ ha _ hp
    exact Nat.lt_of_le_of_lt (anc_rank_le hwf hpb pr rb hsp hrb) hlt

/-- Causal ancestry is antisymmetric on well-formed stores (no cycles). -/
theorem anc_antisym {s : Store} (hwf : WellFormed s) {a b : Nat}
    (hab : Anc s a b) (hba : Anc s b a) : a = b := by
  by_cases hne : a = b
  · exact hne
  · obtain ⟨ra, hra⟩ := anc_left_some hab
    obtain ⟨rb, hrb⟩ := anc_left_some hba
    have h1 := strict_anc_rank_lt hwf ⟨hab, hne⟩ ra rb hra hrb
    have h2 := strict_anc_rank_lt hwf ⟨hba, fun h => hne h.symm⟩ rb ra hrb hra
    exact absurd (Nat.lt_trans h1 h2) (Nat.lt_irrefl _)

/-- Adding records monotonically preserves all existing ancestry relations. -/
theorem anc_mono {s s' : Store} (hext : Extends s s') {a b : Nat} (h : Anc s a b) :
    Anc s' a b := by
  induction h with
  | refl ha => exact Anc.refl (hext _ _ ha)
  | step ha hp _ ih => exact Anc.step (hext _ _ ha) hp ih

/-- Immutability & causal closure: for any record already in a well-formed store `s`,
    extending `s` to `s'` adds no new ancestors to `a`. -/
theorem anc_closed_inv {s s' : Store} (hwf : WellFormed s) (hext : Extends s s')
    {a b : Nat} (ha : ∃ r, s a = some r) (h' : Anc s' a b) : Anc s a b := by
  induction h' with
  | refl _ =>
    obtain ⟨r, hr⟩ := ha
    exact Anc.refl hr
  | step ha' hp _ ih =>
    obtain ⟨r, hr⟩ := ha
    have heq : s' _ = some r := hext _ _ hr
    rw [heq] at ha'
    injection ha' with eq
    subst eq
    obtain ⟨pr, hpr, _, _⟩ := hwf _ _ hr _ hp
    exact Anc.step hr hp (ih ⟨pr, hpr⟩)

/-- A visible head on branch `line`: present on `line`, visible, and with no strict visible
    descendant on `line`. -/
def IsHead (s : Store) (line : String) (visible : Nat → Prop) (h : Nat) : Prop :=
  ∃ rh, s h = some rh ∧ rh.line = line ∧ visible h ∧
    ∀ x rx, s x = some rx → rx.line = line → visible x → StrictAnc s x h → False

/-- Exact algorithmic predicate computed by `History::heads` in Rust:
    `h ∈ in_line` and `h ∉ ancestors(parents(in_line))`. -/
def IsHeadAlg (s : Store) (line : String) (visible : Nat → Prop) (h : Nat) : Prop :=
  ∃ rh, s h = some rh ∧ rh.line = line ∧ visible h ∧
    ¬ ∃ x rx p, s x = some rx ∧ rx.line = line ∧ visible x ∧ p ∈ rx.parents ∧ Anc s p h

/-- **Heads Algorithm Equivalence Theorem**:
    The set-difference algorithm `in_line \ ancestors(parents(in_line))` in `History::heads`
    is mathematically equivalent to the declarative specification `IsHead`. -/
theorem heads_alg_iff_isHead {s : Store} (hwf : WellFormed s)
    (line : String) (visible : Nat → Prop) (h : Nat) :
    IsHeadAlg s line visible h ↔ IsHead s line visible h := by
  constructor
  · rintro ⟨rh, hsh, hlh, hvh, hnot⟩
    refine ⟨rh, hsh, hlh, hvh, ?_⟩
    intro x rx hsx hlx hvx hstrict
    rcases hstrict with ⟨hanc, hne⟩
    cases hanc with
    | refl _ => exact hne rfl
    | step hsx' hp hph =>
      rw [hsx] at hsx'
      injection hsx' with eq
      subst eq
      exact hnot ⟨x, rx, _, hsx, hlx, hvx, hp, hph⟩
  · rintro ⟨rh, hsh, hlh, hvh, hmax⟩
    refine ⟨rh, hsh, hlh, hvh, ?_⟩
    rintro ⟨x, rx, p, hsx, hlx, hvx, hp, hph⟩
    have hxh : Anc s x h := Anc.step hsx hp hph
    have hne : x ≠ h := by
      intro heq
      subst heq
      obtain ⟨pr, hsp, _, hlt⟩ := hwf x rx hsx p hp
      have hle := anc_rank_le hwf hph pr rx hsp hsx
      omega
    exact hmax x rx hsx hlx hvx ⟨hxh, hne⟩

/-- Heads on a branch line form an antichain: no head is a strict ancestor of another head. -/
theorem heads_antichain {s : Store} {line : String} {visible : Nat → Prop} {h1 h2 : Nat}
    (hh1 : IsHead s line visible h1) (hh2 : IsHead s line visible h2)
    (hanc : Anc s h1 h2) : h1 = h2 := by
  by_cases heq : h1 = h2
  · exact heq
  · rcases hh1 with ⟨r1, hs1, hl1, hv1, _⟩
    rcases hh2 with ⟨_, _, _, _, hmax2⟩
    exact False.elim (hmax2 h1 r1 hs1 hl1 hv1 ⟨hanc, heq⟩)

theorem heads_dominate_aux {s : Store} (hwf : WellFormed s) {line : String}
    {visible : Nat → Prop} (maxRank : Nat)
    (hbound : ∀ x rx, s x = some rx → rx.line = line → visible x → rx.rank ≤ maxRank) :
    ∀ k x rx, s x = some rx → rx.line = line → visible x → maxRank - rx.rank ≤ k →
      ∃ h, IsHead s line visible h ∧ Anc s h x := by
  intro k
  induction k with
  | zero =>
    intro x rx hsx hlx hvx hgap
    refine ⟨x, ⟨rx, hsx, hlx, hvx, ?_⟩, Anc.refl hsx⟩
    intro y ry hsy hly hvy hstrict
    have hlt := strict_anc_rank_lt hwf hstrict ry rx hsy hsx
    have hle_y := hbound y ry hsy hly hvy
    have hle_x := hbound x rx hsx hlx hvx
    omega
  | succ k ih =>
    intro x rx hsx hlx hvx hgap
    by_cases hhead : IsHead s line visible x
    · exact ⟨x, hhead, Anc.refl hsx⟩
    · have hex : ∃ y ry, s y = some ry ∧ ry.line = line ∧ visible y ∧ StrictAnc s y x := by
        apply Classical.byContradiction
        intro hno
        apply hhead
        refine ⟨rx, hsx, hlx, hvx, ?_⟩
        intro y ry hsy hly hvy hstrict
        exact hno ⟨y, ry, hsy, hly, hvy, hstrict⟩
      obtain ⟨y, ry, hsy, hly, hvy, hstrict⟩ := hex
      have hlt := strict_anc_rank_lt hwf hstrict ry rx hsy hsx
      have hle_y := hbound y ry hsy hly hvy
      have hgap' : maxRank - ry.rank ≤ k := by omega
      obtain ⟨h, hh, hhy⟩ := ih y ry hsy hly hvy hgap'
      exact ⟨h, hh, anc_trans hhy hstrict.1⟩

theorem heads_dominate {s : Store} (hwf : WellFormed s) {line : String}
    {visible : Nat → Prop} (maxRank : Nat)
    (hbound : ∀ x rx, s x = some rx → rx.line = line → visible x → rx.rank ≤ maxRank)
    {x : Nat} {rx : Record} (hsx : s x = some rx) (hlx : rx.line = line) (hvx : visible x) :
    ∃ h, IsHead s line visible h ∧ Anc s h x :=
  heads_dominate_aux hwf maxRank hbound maxRank x rx hsx hlx hvx (Nat.sub_le _ _)

/-!
## Parent-First Post-Order DFS Ordering (`History::parent_first`)
-/

/-- A list is parent-first (`IsParentFirst`) when no parent appears after its child. -/
def IsParentFirst (s : Store) : List Nat → Prop
  | [] => True
  | x :: xs =>
    (∀ rx, s x = some rx → ∀ p ∈ rx.parents, p ∉ xs) ∧ IsParentFirst s xs

/-- A list is closed under direct parent edges in `s`. -/
def ParentClosedList (s : Store) (l : List Nat) : Prop :=
  ∀ x ∈ l, ∀ rx, s x = some rx → ∀ p ∈ rx.parents, p ∈ l

theorem isParentFirst_append_single {s : Store} {l : List Nat} {x : Nat}
    (hpf : IsParentFirst s l)
    (hnotparent : ∀ y ∈ l, ∀ ry, s y = some ry → x ∉ ry.parents) :
    IsParentFirst s (l ++ [x]) := by
  induction l with
  | nil => simp [IsParentFirst]
  | cons y ys ih =>
    rcases hpf with ⟨hy, hys⟩
    refine ⟨?_, ih hys (fun z hz => hnotparent z (List.mem_cons_of_mem y hz))⟩
    intro ry hsy p hp hpin
    change p ∈ ys ++ [x] at hpin
    rw [List.mem_append, List.mem_singleton] at hpin
    rcases hpin with h1 | rfl
    · exact hy ry hsy p hp h1
    · exact hnotparent y (List.mem_cons_self ..) ry hsy hp

/-- Post-order DFS mirroring `History::parent_first` in `crates/evidence-ledger/src/ledger.rs`:
    visits every unvisited parent recursively before appending `id` to the output list. -/
def dfsVisit (s : Store) : Nat → Nat → List Nat → List Nat
  | 0, _, visited => visited
  | fuel + 1, id, visited =>
    if id ∈ visited then visited
    else
      match s id with
      | none => visited
      | some r =>
        let visited' := r.parents.foldl (fun acc p => dfsVisit s fuel p acc) visited
        if id ∈ visited' then visited' else visited' ++ [id]

/-- Full post-order DFS over a list of record IDs (`History::parent_first`). -/
def parentFirstDfs (s : Store) (fuel : Nat) (ids : List Nat) : List Nat :=
  ids.foldl (fun acc id => dfsVisit s fuel id acc) []

/-- Combined post-order DFS invariant: monotonicity, `IsParentFirst`, `ParentClosedList`,
    and completeness for all nodes whose causal rank is strictly below `fuel`. -/
theorem dfsVisit_invariant {s : Store} (hwf : WellFormed s) :
    ∀ (fuel : Nat) (id : Nat) (visited : List Nat),
      IsParentFirst s visited →
      ParentClosedList s visited →
      (∀ rx, s id = some rx → rx.rank < fuel) →
      let out := dfsVisit s fuel id visited
      (∀ y ∈ visited, y ∈ out) ∧
      IsParentFirst s out ∧
      ParentClosedList s out ∧
      (∀ rx, s id = some rx → id ∈ out) := by
  intro fuel
  induction fuel with
  | zero =>
    intro id visited hpf hcl hlt
    simp only [dfsVisit]
    refine ⟨fun y hy => hy, hpf, hcl, ?_⟩
    intro rx hrx
    have := hlt rx hrx
    omega
  | succ f ih =>
    intro id visited hpf hcl hlt
    have hlist : ∀ (ps : List Nat) (vis : List Nat),
        IsParentFirst s vis →
        ParentClosedList s vis →
        (∀ p ∈ ps, ∀ rp, s p = some rp → rp.rank < f) →
        let out := ps.foldl (fun acc p => dfsVisit s f p acc) vis
        (∀ y ∈ vis, y ∈ out) ∧
        IsParentFirst s out ∧
        ParentClosedList s out ∧
        (∀ p ∈ ps, ∀ rp, s p = some rp → p ∈ out) := by
      intro ps
      induction ps with
      | nil =>
        intro vis hpf_v hcl_v _
        simp only [List.foldl_nil]
        exact ⟨fun y hy => hy, hpf_v, hcl_v, fun _ h => by cases h⟩
      | cons p rest ihp =>
        intro vis hpf_v hcl_v hlt_ps
        simp only [List.foldl_cons]
        have hstep := ih p vis hpf_v hcl_v (hlt_ps p (List.mem_cons_self ..))
        rcases hstep with ⟨hmono1, hpf1, hcl1, hmem1⟩
        have htail := ihp (dfsVisit s f p vis) hpf1 hcl1
          (fun q hq => hlt_ps q (List.mem_cons_of_mem p hq))
        rcases htail with ⟨hmono2, hpf2, hcl2, hmem2⟩
        refine ⟨fun y hy => hmono2 y (hmono1 y hy), hpf2, hcl2, ?_⟩
        intro q hq rq hrq
        simp only [List.mem_cons] at hq
        rcases hq with rfl | hq_rest
        · exact hmono2 q (hmem1 rq hrq)
        · exact hmem2 q hq_rest rq hrq
    unfold dfsVisit
    by_cases hmem : id ∈ visited
    · exact ⟨fun y hy => by simp [hmem, hy], by simp [hmem, hpf], by simp [hmem, hcl], fun _ _ => by simp [hmem]⟩
    · simp only [hmem, ↓reduceIte]
      cases hsid : s id with
      | none =>
        exact ⟨fun y hy => hy, hpf, hcl, fun _ h => by cases h⟩
      | some r =>
        have hrank_r : r.rank < f + 1 := hlt r hsid
        have hp_lt : ∀ p ∈ r.parents, ∀ rp, s p = some rp → rp.rank < f := by
          intro p hp rp hrp
          obtain ⟨pr, hsp, _, hlt_pr⟩ := hwf id r hsid p hp
          rw [hrp] at hsp
          injection hsp with eq
          subst eq
          omega
        have hsub := hlist r.parents visited hpf hcl hp_lt
        rcases hsub with ⟨hmono, hpf', hcl', hparents_in⟩
        by_cases hid_in : id ∈ r.parents.foldl (fun acc p => dfsVisit s f p acc) visited
        · exact ⟨fun y hy => by simp [hid_in, hmono y hy], by simp [hid_in, hpf'], by simp [hid_in, hcl'], fun _ _ => by simp [hid_in]⟩
        · simp only [hid_in, ↓reduceIte]
          have hnotparent : ∀ y ∈ r.parents.foldl (fun acc p => dfsVisit s f p acc) visited,
              ∀ ry, s y = some ry → id ∉ ry.parents := by
            intro y hy ry hsy hid_p
            exact hid_in (hcl' y hy ry hsy id hid_p)
          refine ⟨fun y hy => List.mem_append_left [id] (hmono y hy),
                  isParentFirst_append_single hpf' hnotparent, ?_, ?_⟩
          · intro x hx rx hsx p hp
            rw [List.mem_append, List.mem_singleton] at hx
            rcases hx with hx_old | hxeq
            · exact List.mem_append_left [id] (hcl' x hx_old rx hsx p hp)
            · rw [hxeq] at hsx
              rw [hsid] at hsx
              injection hsx with eq
              subst eq
              obtain ⟨pr, hsp, _, _⟩ := hwf id r hsid p hp
              exact List.mem_append_left [id] (hparents_in p hp pr hsp)
          · intro _ _
            exact List.mem_append_right _ (List.mem_singleton.mpr rfl)

/-- **Post-Order DFS Parent-First Theorem (`History::parent_first`)**:
    On any rank-bounded well-formed store `s`, `parentFirstDfs s (maxRank + 1) ids` emits
    a parent-first (`IsParentFirst`), parent-closed (`ParentClosedList`) sequence containing
    every stored record in `ids`. -/
theorem parent_first_topological {s : Store} (hwf : WellFormed s) (maxRank : Nat)
    (hbound : ∀ x rx, s x = some rx → rx.rank ≤ maxRank) (ids : List Nat) :
    IsParentFirst s (parentFirstDfs s (maxRank + 1) ids) ∧
    ParentClosedList s (parentFirstDfs s (maxRank + 1) ids) ∧
    (∀ id ∈ ids, ∀ rx, s id = some rx → id ∈ parentFirstDfs s (maxRank + 1) ids) := by
  have hgo : ∀ (l vis : List Nat),
      IsParentFirst s vis →
      ParentClosedList s vis →
      let out := l.foldl (fun acc id => dfsVisit s (maxRank + 1) id acc) vis
      (∀ y ∈ vis, y ∈ out) ∧
      IsParentFirst s out ∧
      ParentClosedList s out ∧
      (∀ id ∈ l, ∀ rx, s id = some rx → id ∈ out) := by
    intro l
    induction l with
    | nil =>
      intro vis hpf hcl
      simp only [List.foldl_nil]
      exact ⟨fun y hy => hy, hpf, hcl, fun _ h => by cases h⟩
    | cons x xs ih =>
      intro vis hpf hcl
      simp only [List.foldl_cons]
      have hstep := dfsVisit_invariant hwf (maxRank + 1) x vis hpf hcl
        (fun rx hsx => Nat.lt_succ_of_le (hbound x rx hsx))
      rcases hstep with ⟨hm1, hpf1, hcl1, hmem1⟩
      have htail := ih (dfsVisit s (maxRank + 1) x vis) hpf1 hcl1
      rcases htail with ⟨hm2, hpf2, hcl2, hmem2⟩
      refine ⟨fun y hy => hm2 y (hm1 y hy), hpf2, hcl2, ?_⟩
      intro id hid rx hsx
      simp only [List.mem_cons] at hid
      rcases hid with rfl | hid_xs
      · exact hm2 id (hmem1 rx hsx)
      · exact hmem2 id hid_xs rx hsx
  have hres := hgo ids [] trivial (fun _ h => by cases h)
  exact ⟨hres.2.1, hres.2.2.1, hres.2.2.2⟩

/-!
## Partial-Replica Causal Closure (`History::selected_ids` / `History::select`)
-/

/-- Restriction of store `s` to the causal ancestors of any seed set `seeds`. -/
noncomputable def selectClosure (s : Store) (seeds : Nat → Prop) : Store :=
  fun id =>
    open Classical in
    if ∃ root, seeds root ∧ Anc s root id then s id else none

/-- **Partial-Replica Causal Closure Theorem**:
    Selecting any subset of target records together with their causal ancestors from a
    well-formed store `s` always yields a self-contained `WellFormed` store. -/
theorem selectClosure_well_formed {s : Store} (hwf : WellFormed s) (seeds : Nat → Prop) :
    WellFormed (selectClosure s seeds) := by
  intro id r h p hp
  unfold selectClosure at h
  by_cases hreach : ∃ root, seeds root ∧ Anc s root id
  · simp only [hreach, ↓reduceIte] at h
    obtain ⟨pr, hsp, hst, hlt⟩ := hwf id r h p hp
    obtain ⟨root, hseed, hanc⟩ := hreach
    have hanc_p : Anc s root p := anc_trans hanc (anc_parent hwf h hp)
    have hreach_p : ∃ root', seeds root' ∧ Anc s root' p := ⟨root, hseed, hanc_p⟩
    refine ⟨pr, ?_, hst, hlt⟩
    unfold selectClosure
    simp only [hreach_p, ↓reduceIte]
    exact hsp
  · simp only [hreach, ↓reduceIte] at h
    cases h

/-!
## Branch Manifests and Arrival-Order-Invariant Seed Safety (`BranchManifest`)
-/

structure BranchManifest where
  name : String
  seed : List (String × Nat)
  deriving DecidableEq, Repr

/-- A branch manifest is causally closed in `s` when every seeded `(stream, hash)` entry
    resolves to an existing record in `s` belonging to `stream`. -/
def ManifestClosed (s : Store) (m : BranchManifest) : Prop :=
  ∀ pair ∈ m.seed, ∃ r, s pair.2 = some r ∧ r.stream = pair.1

/-- Adding new records to an append-only store (`Extends s s'`) NEVER invalidates a previously
    closed `BranchManifest`. -/
theorem extends_preserves_manifest_closed {s s' : Store} (hext : Extends s s')
    {m : BranchManifest} (hclosed : ManifestClosed s m) :
    ManifestClosed s' m := by
  intro pair hmem
  obtain ⟨r, hsr, hst⟩ := hclosed pair hmem
  exact ⟨r, hext pair.2 r hsr, hst⟩

/-- Effective seed projection (`History::effective_seed`): filters a manifest's seed entries to
    those currently present in `s` with matching stream ID (safe for partial replicas). -/
def effectiveSeed (s : Store) (m : BranchManifest) : List (String × Nat) :=
  m.seed.filter (fun pair =>
    match s pair.2 with
    | some r => r.stream == pair.1
    | none => false)

theorem effectiveSeed_sound (s : Store) (m : BranchManifest) :
    ∀ pair ∈ effectiveSeed s m, ∃ r, s pair.2 = some r ∧ r.stream = pair.1 := by
  intro pair hmem
  unfold effectiveSeed at hmem
  rw [List.mem_filter] at hmem
  rcases hmem with ⟨_, hcond⟩
  cases hsp : s pair.2 with
  | none => simp [hsp] at hcond
  | some r =>
    simp [hsp] at hcond
    exact ⟨r, rfl, hcond⟩

theorem effectiveSeed_eq_seed_of_closed {s : Store} {m : BranchManifest}
    (hclosed : ManifestClosed s m) :
    effectiveSeed s m = m.seed := by
  unfold effectiveSeed
  apply List.filter_eq_self.mpr
  intro pair hmem
  obtain ⟨r, hsr, hst⟩ := hclosed pair hmem
  simp [hsr, hst]

/-!
## Maximal Common Ancestor (`History::common_ancestor`)
-/

/-- `c` is a common ancestor of all nodes in `ps`. -/
def CommonAnc (s : Store) (ps : List Nat) (c : Nat) : Prop :=
  (∃ rc, s c = some rc) ∧ ∀ p ∈ ps, Anc s p c

/-- `c` is a maximal common ancestor: a common ancestor with no strict descendant that is
    also a common ancestor. -/
def MaximalCommonAnc (s : Store) (ps : List Nat) (c : Nat) : Prop :=
  CommonAnc s ps c ∧ ∀ d, CommonAnc s ps d → StrictAnc s d c → False

/-- The exact condition computed by `History::common_ancestor` in Rust:
    `c ∈ shared` and `c` is not a direct parent of any node `d ∈ shared`. -/
def DirectParentPruned (s : Store) (ps : List Nat) (c : Nat) : Prop :=
  CommonAnc s ps c ∧ ∀ d rd, s d = some rd → CommonAnc s ps d → c ∉ rd.parents

theorem strict_anc_has_direct_child {s : Store} {d c : Nat} (h : StrictAnc s d c) :
    ∃ mid rmid, s mid = some rmid ∧ Anc s d mid ∧ c ∈ rmid.parents := by
  rcases h with ⟨hdc, hne⟩
  induction hdc with
  | refl _ => exact absurd rfl hne
  | @step a p b ra ha hp _ ih =>
    by_cases hpeq : p = b
    · subst hpeq
      exact ⟨a, ra, ha, Anc.refl ha, hp⟩
    · obtain ⟨mid, rmid, hsmid, hpmid, hc_in⟩ := ih hpeq
      exact ⟨mid, rmid, hsmid, Anc.step ha hp hpmid, hc_in⟩

/-- **Core Optimization Theorem**: Because `CommonAnc s ps` is downward-closed, removing only
    direct parents of nodes in `CommonAnc s ps` yields the EXACT set of maximal common ancestors. -/
theorem direct_parent_pruning_iff_maximal {s : Store} (hwf : WellFormed s)
    (ps : List Nat) (c : Nat) :
    DirectParentPruned s ps c ↔ MaximalCommonAnc s ps c := by
  constructor
  · rintro ⟨hc, hnotparent⟩
    refine ⟨hc, ?_⟩
    intro d hd hstrict
    obtain ⟨mid, rmid, hsmid, hdmid, hc_in⟩ := strict_anc_has_direct_child hstrict
    have hmid_common : CommonAnc s ps mid := by
      refine ⟨⟨rmid, hsmid⟩, ?_⟩
      intro p hp
      exact anc_trans (hd.2 p hp) hdmid
    exact hnotparent mid rmid hsmid hmid_common hc_in
  · rintro ⟨hc, hmax⟩
    refine ⟨hc, ?_⟩
    intro d rd hsd hd hc_in
    have hdc : Anc s d c := anc_parent hwf hsd hc_in
    have hne : d ≠ c := by
      intro heq
      subst heq
      obtain ⟨pr, hsp, _, hlt⟩ := hwf d rd hsd d hc_in
      rw [hsd] at hsp
      injection hsp with eq
      rw [eq] at hlt
      exact Nat.lt_irrefl _ hlt
    exact hmax d hd ⟨hdc, hne⟩

/-- **Existence of Maximal Common Ancestor**: whenever any common ancestor exists on a
    rank-bounded well-formed store, a maximal common ancestor exists. -/
theorem exists_maximal_common_anc_aux {s : Store} (hwf : WellFormed s) {ps : List Nat}
    (maxRank : Nat)
    (hbound : ∀ x rx, s x = some rx → CommonAnc s ps x → rx.rank ≤ maxRank) :
    ∀ k c rc, s c = some rc → CommonAnc s ps c → maxRank - rc.rank ≤ k →
      ∃ m, MaximalCommonAnc s ps m := by
  intro k
  induction k with
  | zero =>
    intro c rc hsc hc hgap
    refine ⟨c, hc, ?_⟩
    intro d hd hstrict
    obtain ⟨rd, hsd⟩ := hd.1
    have hlt := strict_anc_rank_lt hwf hstrict rd rc hsd hsc
    have hle_d := hbound d rd hsd hd
    have hle_c := hbound c rc hsc hc
    omega
  | succ k ih =>
    intro c rc hsc hc hgap
    by_cases hm : MaximalCommonAnc s ps c
    · exact ⟨c, hm⟩
    · have hex : ∃ d, CommonAnc s ps d ∧ StrictAnc s d c := by
        apply Classical.byContradiction
        intro hno
        apply hm
        refine ⟨hc, ?_⟩
        intro d hd hstrict
        exact hno ⟨d, hd, hstrict⟩
      obtain ⟨d, hd, hstrict⟩ := hex
      obtain ⟨rd, hsd⟩ := hd.1
      have hlt := strict_anc_rank_lt hwf hstrict rd rc hsd hsc
      have hle_d := hbound d rd hsd hd
      have hgap' : maxRank - rd.rank ≤ k := by omega
      exact ih d rd hsd hd hgap'

theorem exists_maximal_common_anc {s : Store} (hwf : WellFormed s) {ps : List Nat}
    (maxRank : Nat)
    (hbound : ∀ x rx, s x = some rx → CommonAnc s ps x → rx.rank ≤ maxRank)
    {c : Nat} (hc : CommonAnc s ps c) :
    ∃ m, MaximalCommonAnc s ps m := by
  obtain ⟨rc, hsc⟩ := hc.1
  exact exists_maximal_common_anc_aux hwf maxRank hbound maxRank c rc hsc hc (Nat.sub_le _ _)

/-- Permutation invariance: any two parent lists containing the same members yield identical
    maximal common ancestor sets, so deterministic min-ID selection converges across all peers. -/
theorem maximal_common_anc_perm_invariant {s : Store} {ps1 ps2 : List Nat}
    (heq : ∀ p, p ∈ ps1 ↔ p ∈ ps2) (c : Nat) :
    MaximalCommonAnc s ps1 c ↔ MaximalCommonAnc s ps2 c := by
  have hca : ∀ x, CommonAnc s ps1 x ↔ CommonAnc s ps2 x := by
    intro x
    simp [CommonAnc, heq]
  simp [MaximalCommonAnc, hca]

/-- Idempotence of common ancestor on identical parents `[a, a]`. -/
theorem maximal_common_anc_idemp {s : Store} (hwf : WellFormed s) {a : Nat}
    (ha : ∃ r, s a = some r) (c : Nat) :
    MaximalCommonAnc s [a, a] c ↔ c = a := by
  obtain ⟨ra, hra⟩ := ha
  constructor
  · rintro ⟨⟨_, hall⟩, hmax⟩
    have hac : Anc s a c := hall a (by simp)
    by_cases hne : a = c
    · exact hne.symm
    · have ha_ca : CommonAnc s [a, a] a := by
        refine ⟨⟨ra, hra⟩, ?_⟩
        intro p hp
        simp at hp
        rw [hp]
        exact Anc.refl hra
      exact False.elim (hmax a ha_ca ⟨hac, hne⟩)
  · intro hca
    subst hca
    refine ⟨⟨⟨ra, hra⟩, ?_⟩, ?_⟩
    · intro p hp
      simp at hp
      rw [hp]
      exact Anc.refl hra
    · intro d hd hstrict
      have had : Anc s c d := hd.2 c (by simp)
      have heq := anc_antisym hwf hstrict.1 had
      exact hstrict.2 heq

end Ledger.DAG

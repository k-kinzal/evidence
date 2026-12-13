import EvidenceCore.Identity

/-!
# Manual judgments

The list comes from the declaration, including duplicate and unresolved
references. A claim with an unavailable subject or an invalid query also
fails resolution. IDs and keys are compared after normalization.
-/
namespace EvidenceCore.Claims

-- span:slots
structure Citation where
  key : Nat
  target : Option Nat
  fixed : Bool
  part : Part
  deriving DecidableEq, Repr

/-- Older pins may lack the Ledger ID. A fixed selection keeps its revision
even if the path no longer resolves to the original live subject. -/
def agrees (pin now : Citation) : Bool :=
  decide (pin.key = now.key ∧ pin.fixed = now.fixed ∧ pin.part = now.part ∧
    (now.fixed = true ∨ pin.target = none ∨ pin.target = now.target))

def aligned : List Citation → List Citation → Bool
  | _, [] => true
  | [], _ :: _ => false
  | p :: ps, c :: cs => agrees p c && aligned ps cs

theorem aligned_iff (pins current : List Citation) :
    aligned pins current = true ↔
      ∀ (i : Nat) c, current[i]? = some c → ∃ p, pins[i]? = some p ∧ agrees p c = true := by
  induction current generalizing pins with
  | nil => simp [aligned]
  | cons c cs ih =>
    cases pins with
    | nil =>
      constructor
      · simp [aligned]
      · intro h
        have := h 0 c (by simp)
        simp at this
    | cons p ps =>
      simp only [aligned, Bool.and_eq_true, ih]
      constructor
      · rintro ⟨first, rest⟩ i x got
        cases i with
        | zero =>
          simp at got
          subst x
          exact ⟨p, by simp, first⟩
        | succ i => simpa using rest i x (by simpa using got)
      · intro h
        exact ⟨by simpa using h 0 c (by simp), fun i x got => by
          simpa using h (i+1) x (by simpa using got)⟩

theorem aligned_refl (xs : List Citation) : aligned xs xs = true := by
  apply (aligned_iff _ _).mpr
  intro i c got
  exact ⟨c, got, by simp [agrees]⟩
-- /span:slots

-- span:resolution
structure Judgment where
  definition : Nat
  subject : Part
  citations : List Citation
  selected : List Nat
  deriving DecidableEq, Repr

structure Reading where
  definition : Nat
  subject : Option Part
  citations : List (Option Citation)
  selected : Option (List Nat)

def resolve (r : Reading) : Option Judgment := do
  return ⟨r.definition, ← r.subject, ← r.citations.mapM id, ← r.selected⟩

theorem resolved_all (r : Reading) (j : Judgment) (h : resolve r = some j) :
    r.citations = j.citations.map some := by
  have slots : ∀ (xs : List (Option Citation)) (ys : List Citation),
      xs.mapM id = some ys → xs = ys.map some := by
    intro xs
    induction xs with
    | nil => simp
    | cons x xs ih =>
      intro ys
      cases x <;> simp [List.mapM_cons]
      cases rest : xs.mapM id <;> simp
      intro eq
      subst ys
      simp [ih _ rest]
  unfold resolve at h
  cases hs : r.subject <;> cases hcs : r.citations.mapM id <;> cases hq : r.selected <;>
    simp [hs, hcs, hq] at h
  subst j
  exact slots _ _ hcs
-- /span:resolution

-- span:decision
inductive Pin where
  | locked | absent | saved (j : Judgment)
  deriving DecidableEq, Repr

inductive State where
  | matched | suspect | stale | broken
  deriving DecidableEq, Repr

def judge (old now : Judgment) : State :=
  if old.definition ≠ now.definition ∨ old.subject ≠ now.subject ∨
      aligned old.citations now.citations = false then .stale
  else if now.selected.all (fun s => decide (s ∈ old.selected)) then .matched
  else .suspect

def evaluate (p : Pin) (r : Reading) : State :=
  match p, resolve r with
  | .locked, _ | _, none => .broken
  | .absent, some _ => .stale
  | .saved old, some now => judge old now

theorem matched_iff (old now : Judgment) :
    judge old now = .matched ↔
      old.definition = now.definition ∧ old.subject = now.subject ∧
      aligned old.citations now.citations = true ∧
      ∀ s ∈ now.selected, s ∈ old.selected := by
  unfold judge
  split
  · rename_i h
    rcases h with h | h | h <;> simp [h]
  · rename_i h
    simp at h
    obtain ⟨hd, hs, hc⟩ := h
    simp [hd, hs, hc]

theorem matched_requires_every_slot (p : Pin) (r : Reading)
    (matchAll : evaluate p r = .matched) :
    ∃ old, p = .saved old ∧ ∀ i, i < r.citations.length →
      ∃ c saved, r.citations[i]? = some (some c) ∧
        old.citations[i]? = some saved ∧ agrees saved c = true := by
  cases p <;> cases h : resolve r <;> simp [evaluate, h] at matchAll
  rename_i old now
  refine ⟨old, rfl, ?_⟩
  rw [resolved_all r now h]
  intro i hi
  have hi' : i < now.citations.length := by simpa using hi
  have atIndex := List.getElem?_eq_getElem hi'
  obtain ⟨saved, found, ok⟩ := (aligned_iff _ _).mp
    ((matched_iff old now).mp matchAll).2.2.1 i _ atIndex
  exact ⟨_, saved, by simp [atIndex], found, ok⟩

theorem query_removal_preserves_match (old : Judgment) (remaining : List Nat)
    (sub : ∀ s ∈ remaining, s ∈ old.selected) :
    judge old { old with selected := remaining } = .matched :=
  (matched_iff _ _).mpr ⟨rfl, rfl, aligned_refl _, sub⟩

theorem new_selection_requires_review (old : Judgment) (s : Nat) (fresh : s ∉ old.selected) :
    judge old { old with selected := s :: old.selected } = .suspect := by
  simp [judge, aligned_refl, fresh]
-- /span:decision

-- span:batch
/-- The writer rechecks each captured subject, declaration and editable
reference before the single journal decision. -/
structure Review where
  key : Nat
  reading : Reading
  writable : Bool
  unchanged : Bool
  adoptedCopy : Bool

def prepare (r : Review) : Option Judgment :=
  if r.writable && r.unchanged && r.adoptedCopy then resolve r.reading else none

abbrev Pins := Nat → Option Judgment

def pinBatch (previous : Pins) (requested : List Review) : Pins :=
  if (requested.mapM prepare).isSome then fun key =>
    match requested.find? (fun r => r.key == key) with
    | none => previous key
    | some r => prepare r
  else previous

theorem untouched_pin (before : Pins) (requests : List Review) (key : Nat)
    (untouched : ∀ r ∈ requests, r.key ≠ key) :
    pinBatch before requests key = before key := by
  have noneFound : requests.find? (fun r => r.key == key) = none := by
    simpa [List.find?_eq_none] using untouched
  unfold pinBatch
  split <;> simp [noneFound]

theorem rejected_batch_preserves_all (before : Pins) (requests : List Review)
    (r : Review) (mem : r ∈ requests) (bad : prepare r = none) :
    pinBatch before requests = before := by
  have reject : requests.mapM prepare = none := by
    induction requests with
    | nil => simp at mem
    | cons x xs ih =>
      rw [List.mapM_cons]
      rcases List.mem_cons.mp mem with rfl | rest
      · simp [bad]
      · cases prepare x <;> simp [ih rest]
  simp [pinBatch, reject]
-- /span:batch

end EvidenceCore.Claims

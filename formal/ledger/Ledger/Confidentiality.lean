/-!
# Ledger Confidentiality Lattice

Formalizes `crates/evidence-ledger/src/confidentiality.rs` (`propagate_with_policy` and `propagate`)
and proves information-flow non-interference properties required by `AGENTS.md`:
- No confidential dependency can ever yield a `Public` result.
- No unknown dependency can ever yield a `Public` result.
- `Public` is produced only when every dependency is confirmed `Public` and
  confidentiality was not requested.
- When encryption is unavailable, `Confidential` can never be returned.
- When encryption is available and default visibility is `Public`, any confidential/unknown
  dependency automatically upgrades unrequested visibility to `Confidential`, while all-public
  dependencies remain `Public`.
- Total output-lattice monotonicity (`Ok Public ≤ Ok Confidential ≤ Error`):
  tightening any dependency (`Public → Unknown/Confidential`) never lowers security.
- Transitive graph confidentiality propagation: any node transitively depending on
  a confidential or unknown node cannot be labeled `Public`.
-/

namespace Ledger.Confidentiality

inductive Visibility where
  | visPublic
  | visConfidential
  deriving DecidableEq, Repr

inductive DependencyVisibility where
  | depPublic
  | depConfidential
  | depUnknown
  deriving DecidableEq, Repr

structure PropagationConflict where
  blocker : String
  confidential : Bool
  deriving DecidableEq, Repr

def findBlocker : List (String × DependencyVisibility) → Option PropagationConflict
  | [] => none
  | (id, vis) :: rest =>
    if vis != .depPublic then
      some { blocker := id, confidential := (vis == .depConfidential) }
    else
      findBlocker rest

/-- Exact 1-to-1 functional model of `evidence_ledger::confidentiality::propagate_with_policy`. -/
def propagateWithPolicy
    (requested : Option Visibility)
    (encryptionAvailable : Bool)
    (defaultVisibility : Visibility)
    (deps : List (String × DependencyVisibility))
    : Except PropagationConflict Visibility :=
  let blocker := findBlocker deps
  if !encryptionAvailable then
    if requested == some .visConfidential then
      .error { blocker := "the definition requires encryption", confidential := true }
    else
      match blocker with
      | some c => .error c
      | none => .ok .visPublic
  else
    match requested with
    | some .visPublic =>
      match blocker with
      | none => .ok .visPublic
      | some c => .error c
    | some .visConfidential => .ok .visConfidential
    | none =>
      match defaultVisibility, blocker with
      | .visPublic, none => .ok .visPublic
      | _, _ => .ok .visConfidential

/-- Exact wrapper matching `evidence_ledger::confidentiality::propagate`. -/
def propagate
    (requested : Option Visibility)
    (defaultEncrypted : Bool)
    (deps : List (String × DependencyVisibility))
    : Except PropagationConflict Visibility :=
  let defaultVis := if defaultEncrypted then .visConfidential else .visPublic
  propagateWithPolicy requested defaultEncrypted defaultVis deps

/-- Information-flow ordering on dependency visibility (`depPublic ≤ depUnknown ≤ depConfidential`). -/
def DepLe (a b : DependencyVisibility) : Prop :=
  a = .depPublic ∨ a = b ∨ b = .depConfidential

/-- Output security lattice ordering: `Ok visPublic ≤ Ok visConfidential ≤ Error`. -/
def ResultLe (r1 r2 : Except PropagationConflict Visibility) : Prop :=
  match r1, r2 with
  | .ok .visPublic, _ => True
  | .ok .visConfidential, .ok .visConfidential => True
  | .ok .visConfidential, .error _ => True
  | .error _, .error _ => True
  | _, _ => False

theorem findBlocker_none_iff (deps : List (String × DependencyVisibility)) :
    findBlocker deps = none ↔ ∀ entry ∈ deps, entry.2 = .depPublic := by
  induction deps with
  | nil =>
    simp [findBlocker]
  | cons hd tl ih =>
    rcases hd with ⟨id, vis⟩
    cases vis <;> simp [findBlocker, ih]

theorem findBlocker_some_of_mem_nonpublic
    {deps : List (String × DependencyVisibility)} {id : String} {vis : DependencyVisibility}
    (hmem : (id, vis) ∈ deps) (hne : vis ≠ .depPublic) :
    ∃ c, findBlocker deps = some c := by
  cases h : findBlocker deps with
  | some c => exact ⟨c, rfl⟩
  | none =>
    have hall := (findBlocker_none_iff deps).mp h
    exact absurd (hall (id, vis) hmem) hne

/-- Any `Confidential` dependency forbids `propagateWithPolicy` from returning `Ok .visPublic`. -/
theorem no_confidential_leak
    (req : Option Visibility) (encAvail : Bool) (defVis : Visibility)
    (deps : List (String × DependencyVisibility))
    (id : String) (hmem : (id, .depConfidential) ∈ deps) :
    propagateWithPolicy req encAvail defVis deps ≠ .ok .visPublic := by
  obtain ⟨c, hc⟩ := findBlocker_some_of_mem_nonpublic hmem (by decide)
  cases encAvail <;> cases defVis <;> cases req <;> simp [propagateWithPolicy, hc]
  all_goals rename_i v; cases v <;> simp

/-- Any `Unknown` dependency forbids `propagateWithPolicy` from returning `Ok .visPublic`. -/
theorem no_unknown_leak
    (req : Option Visibility) (encAvail : Bool) (defVis : Visibility)
    (deps : List (String × DependencyVisibility))
    (id : String) (hmem : (id, .depUnknown) ∈ deps) :
    propagateWithPolicy req encAvail defVis deps ≠ .ok .visPublic := by
  obtain ⟨c, hc⟩ := findBlocker_some_of_mem_nonpublic hmem (by decide)
  cases encAvail <;> cases defVis <;> cases req <;> simp [propagateWithPolicy, hc]
  all_goals rename_i v; cases v <;> simp

/-- `propagateWithPolicy` returns `Ok .visPublic` only when every dependency is `depPublic`. -/
theorem public_implies_all_public
    (req : Option Visibility) (encAvail : Bool) (defVis : Visibility)
    (deps : List (String × DependencyVisibility))
    (hok : propagateWithPolicy req encAvail defVis deps = .ok .visPublic) :
    ∀ entry ∈ deps, entry.2 = .depPublic := by
  have hnone : findBlocker deps = none := by
    cases h : findBlocker deps with
    | none => rfl
    | some c =>
      cases encAvail <;> cases defVis <;> cases req <;> simp [propagateWithPolicy, h] at hok
      all_goals rename_i v; cases v <;> simp at hok
  exact (findBlocker_none_iff deps).mp hnone

/-- `propagateWithPolicy` never returns `Ok .visPublic` when `visConfidential` was requested. -/
theorem public_implies_not_requested_confidential
    (req : Option Visibility) (encAvail : Bool) (defVis : Visibility)
    (deps : List (String × DependencyVisibility))
    (hok : propagateWithPolicy req encAvail defVis deps = .ok .visPublic) :
    req ≠ some .visConfidential := by
  intro hreq
  subst hreq
  cases encAvail <;> cases defVis <;> simp [propagateWithPolicy] at hok

/-- When encryption is unavailable, `propagateWithPolicy` can never return `Ok .visConfidential`. -/
theorem no_encryption_never_confidential
    (req : Option Visibility) (defVis : Visibility)
    (deps : List (String × DependencyVisibility)) :
    propagateWithPolicy req false defVis deps ≠ .ok .visConfidential := by
  cases req with
  | none => cases h : findBlocker deps <;> simp [propagateWithPolicy, h]
  | some v => cases v <;> cases h : findBlocker deps <;> simp [propagateWithPolicy, h]

/-- When encryption is available with default `Public` visibility, any non-public dependency
    automatically upgrades an unrequested node to `Ok .visConfidential`. -/
theorem default_public_auto_upgrades_on_nonpublic
    (deps : List (String × DependencyVisibility))
    (id : String) (vis : DependencyVisibility)
    (hmem : (id, vis) ∈ deps) (hne : vis ≠ .depPublic) :
    propagateWithPolicy none true .visPublic deps = .ok .visConfidential := by
  obtain ⟨c, hc⟩ := findBlocker_some_of_mem_nonpublic hmem hne
  simp [propagateWithPolicy, hc]

/-- When encryption is available with default `Public` visibility and all dependencies are `Public`,
    an unrequested node remains `Ok .visPublic`. -/
theorem default_public_allows_public_when_all_public
    (deps : List (String × DependencyVisibility))
    (hall : ∀ entry ∈ deps, entry.2 = .depPublic) :
    propagateWithPolicy none true .visPublic deps = .ok .visPublic := by
  have hnone : findBlocker deps = none := (findBlocker_none_iff deps).mpr hall
  simp [propagateWithPolicy, hnone]

/-- When encryption is enabled by default and no explicit override is given, the result is `visConfidential`. -/
theorem default_encrypted_yields_confidential
    (deps : List (String × DependencyVisibility)) :
    propagate none true deps = .ok .visConfidential := by
  simp [propagate, propagateWithPolicy]

/-- When all dependencies are `depPublic`, requesting `visPublic` always succeeds. -/
theorem all_public_allows_public
    (encAvail : Bool) (defVis : Visibility) (deps : List (String × DependencyVisibility))
    (hall : ∀ entry ∈ deps, entry.2 = .depPublic) :
    propagateWithPolicy (some .visPublic) encAvail defVis deps = .ok .visPublic := by
  have hnone : findBlocker deps = none := (findBlocker_none_iff deps).mpr hall
  cases encAvail <;> cases defVis <;> simp [propagateWithPolicy, hnone]

/-- **Non-Degenerate Total Monotonicity Theorem (Full Policy)**:
    Tightening dependencies from `deps` to `deps'` is monotone over the full security lattice
    `Ok Public ≤ Ok Confidential ≤ Error` for every `(req, encAvail, defVis)` combination. -/
theorem propagateWithPolicy_monotone_total
    (req : Option Visibility) (encAvail : Bool) (defVis : Visibility)
    (deps deps' : List (String × DependencyVisibility))
    (hdom : ∀ e ∈ deps, ∃ e' ∈ deps', DepLe e.2 e'.2) :
    ResultLe (propagateWithPolicy req encAvail defVis deps)
             (propagateWithPolicy req encAvail defVis deps') := by
  have hblock : findBlocker deps' = none → findBlocker deps = none := by
    intro hnone'
    have hall' := (findBlocker_none_iff deps').mp hnone'
    apply (findBlocker_none_iff deps).mpr
    intro e he
    obtain ⟨e', he', hle⟩ := hdom e he
    have he'_pub : e'.2 = .depPublic := hall' e' he'
    rw [he'_pub] at hle
    rcases hle with h1 | h2 | h3
    · exact h1
    · exact h2
    · cases h3
  cases hb1 : findBlocker deps <;> cases hb2 : findBlocker deps'
  · cases encAvail <;> cases defVis <;> cases req <;> simp [propagateWithPolicy, hb1, hb2, ResultLe]
    all_goals rename_i v; cases v <;> simp
  · cases encAvail <;> cases defVis <;> cases req <;> simp [propagateWithPolicy, hb1, hb2, ResultLe]
    all_goals rename_i v; cases v <;> simp
  · have hcontra := hblock hb2
    rw [hb1] at hcontra
    cases hcontra
  · cases encAvail <;> cases defVis <;> cases req <;> simp [propagateWithPolicy, hb1, hb2, ResultLe]
    all_goals rename_i v; cases v <;> simp

theorem propagate_monotone_total
    (req : Option Visibility) (defEnc : Bool)
    (deps deps' : List (String × DependencyVisibility))
    (hdom : ∀ e ∈ deps, ∃ e' ∈ deps', DepLe e.2 e'.2) :
    ResultLe (propagate req defEnc deps) (propagate req defEnc deps') :=
  propagateWithPolicy_monotone_total req defEnc
    (if defEnc then .visConfidential else .visPublic) deps deps' hdom

/-!
## Transitive Dependency-Graph Confidentiality Propagation
-/

/-- Reachability along directed dependency edges `edges a b` ("`a` depends on `b`"). -/
inductive DepReach (edges : String → String → Prop) : String → String → Prop where
  | refl (a : String) : DepReach edges a a
  | step {a b c : String} : edges a b → DepReach edges b c → DepReach edges a c

/-- A visibility assignment `label` is valid on graph `edges` if every node labeled
    `depPublic` has every direct dependency labeled `depPublic`. -/
def ValidGraphLabeling
    (edges : String → String → Prop)
    (label : String → DependencyVisibility) : Prop :=
  ∀ a b, edges a b → label a = .depPublic → label b = .depPublic

/-- **Transitive Graph Confidentiality Non-Interference**:
    If `a` transitively depends on any node `c` that is `Confidential` or `Unknown`,
    then no valid graph labeling can assign `Public` to `a`. -/
theorem graph_confidentiality_transitive
    {edges : String → String → Prop}
    {label : String → DependencyVisibility}
    (hvalid : ValidGraphLabeling edges label)
    {a c : String} (hreach : DepReach edges a c)
    (hnonpub : label c ≠ .depPublic) :
    label a ≠ .depPublic := by
  induction hreach with
  | refl _ => exact hnonpub
  | step hab _ ih =>
    intro hpub
    exact ih hnonpub (hvalid _ _ hab hpub)

end Ledger.Confidentiality

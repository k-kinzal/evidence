import EvidenceCore.Production

/-!
# Independent execution

The store and process supply observations. The choice of method, the complete
input vector and the typed comparison are Core decisions. An execution may
fail or yield different output even with the prescribed inputs.
-/
namespace EvidenceCore.Reproduction
open Production

-- span:association
/-- Local run identities are optional in both the result and the observation.
All facts present on both sides have to agree. -/
def compatible {α : Type} [DecidableEq α] : Option α → Option α → Bool
  | some x, some y => decide (x = y)
  | _, _ => true

structure Writer where
  command : Option Nat
  run : Option Nat
  output : Snapshot
  storage : Storage

structure Success where
  command : Nat
  run : Option Nat
  digest : Option Nat
  kind : Option Kind
  storage : Option Storage

def belongs (w : Writer) (s : Success) : Bool :=
  compatible w.command (some s.command) && compatible w.run s.run &&
    compatible (some w.output.digest) s.digest &&
    compatible (some w.output.kind) s.kind && compatible (some w.storage) s.storage

theorem agrees_when_present {α : Type} [DecidableEq α] (x y : Option α)
    (ok : compatible x y = true) (a b : α) (hx : x = some a) (hy : y = some b) :
    a = b := by simp [compatible, hx, hy] at ok; exact ok

theorem writer_agreement (w : Writer) (s : Success) (ok : belongs w s = true) :
    (∀ c, w.command = some c → c = s.command) ∧
    (∀ a b, w.run = some a → s.run = some b → a = b) ∧
    (∀ d, s.digest = some d → w.output.digest = d) ∧
    (∀ k, s.kind = some k → w.output.kind = k) ∧
    (∀ t, s.storage = some t → w.storage = t) := by
  simp only [belongs, Bool.and_eq_true] at ok
  obtain ⟨⟨⟨⟨cmd, run⟩, digest⟩, kind⟩, storage⟩ := ok
  exact ⟨fun c hc => agrees_when_present _ _ cmd c _ hc rfl,
    agrees_when_present _ _ run,
    fun d hd => agrees_when_present _ _ digest _ d rfl hd,
    fun k hk => agrees_when_present _ _ kind _ k rfl hk,
    fun t ht => agrees_when_present _ _ storage _ t rfl ht⟩
-- /span:association

-- span:reconstruction
structure Attempt where
  source : Definition
  inputs : List Input
  previous : Option Snapshot
  locatorMatches : Bool
  result : Option Snapshot
  deriving DecidableEq, Repr

def available (method : Method) (locatorMatches : Bool) : Bool :=
  match method.lifecycle with
  | .ordinary => true
  | .acquisition permits => permits && locatorMatches

def ready (e : Execution) (a : Attempt) : Bool :=
  available e.plan.definition.method a.locatorMatches &&
    decide (a.source = e.plan.definition) && decide (a.inputs = e.plan.inputs) &&
    decide (a.previous = e.plan.previous)

def check (v : Version) (a : Attempt) : Verdict :=
  match v.adopted, a.result with
  | some ⟨snapshot, some e⟩, some result =>
    if e.output = snapshot ∧ ready e a then compareOutput snapshot result
    else .unavailable
  | _, _ => .unavailable

theorem reproduced_iff (v : Version) (a : Attempt) :
    check v a = .reproduced ↔ ∃ e,
      v.adopted = some ⟨e.output, some e⟩ ∧
      available e.plan.definition.method a.locatorMatches = true ∧
      a.source = e.plan.definition ∧ a.inputs = e.plan.inputs ∧
      a.previous = e.plan.previous ∧ a.result = some e.output := by
  constructor
  · intro ok
    unfold check at ok
    split at ok
    · rename_i snapshot e result adopted actual
      split at ok
      · rename_i h
        obtain ⟨eq, valid⟩ := h
        simp [ready] at valid
        simp [compareOutput] at ok
        exact ⟨e, by rw [adopted, eq], valid.1.1.1, valid.1.1.2, valid.1.2, valid.2,
          by rw [actual, eq, ok]⟩
      · contradiction
    · contradiction
  · rintro ⟨e, adopted, permitted, source, inputs, previous, result⟩
    simp [check, adopted, result, ready, permitted, source, inputs, previous, compareOutput]

theorem reproduced_input_at (v : Version) (a : Attempt) (ok : check v a = .reproduced)
    (e : Execution) (found : v.adopted.bind Adoption.execution = some e)
    (i : Nat) (inRange : i < e.plan.inputs.length) :
    a.inputs[i]? = some e.plan.inputs[i] := by
  obtain ⟨actual, eq, _, _, inputs, _, _⟩ := (reproduced_iff v a).mp ok
  simp [eq] at found
  subst actual
  rw [inputs, List.getElem?_eq_getElem inRange]
-- /span:reconstruction

-- span:inspection
theorem no_current_substitution (s : State) (a : Attempt) (d : Definition)
    (batch : List Claims.Review) :
    check (step s (.edit d)).version a = check s.version a ∧
    check (step s (.pin batch)).version a = check s.version a ∧
    step s .examine = s := by
  simp [check, step]

theorem restore_selects_version (s : State) (v : Version) (a : Attempt) :
    check (step s (.restore v)).version a = check v a := by rfl

theorem unavailable_when_merged_method_changes (s : State) (v : Version) (a : Attempt) :
    check (step s (.merge v true)).version a = .unavailable := by rfl
-- /span:inspection

end EvidenceCore.Reproduction

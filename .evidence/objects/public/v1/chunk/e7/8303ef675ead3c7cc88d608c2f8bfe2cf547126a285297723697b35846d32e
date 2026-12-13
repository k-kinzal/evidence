import EvidenceCore.Claims

/-!
# Production and adoption

A method identifies the normalized command including verification, lifecycle,
format and storage policy. A declaration additionally identifies the exact
source revision and path. Schema identities include local reference targets.
-/
namespace EvidenceCore.Production

-- span:preparation
inductive Lifecycle where
  | ordinary | acquisition (canReacquire : Bool)
  deriving DecidableEq, Repr

structure Method where
  command : Nat
  fingerprint : Nat
  schema : Option Nat
  lifecycle : Lifecycle
  deriving DecidableEq, Repr

structure Definition where
  source : Nat
  path : Nat
  method : Method
  deriving DecidableEq, Repr

structure Prepared where
  definition : Definition
  inputs : List Input
  previous : Option Snapshot
  deriving DecidableEq, Repr

structure Candidate where
  plan : Prepared
  output : Snapshot
  inspected : Snapshot
  stored : Snapshot
  storage : Storage
  succeeded : Bool
  valid : Bool
  verified : Bool
  located : Bool
  deriving DecidableEq, Repr

def accepted (current : Definition) (c : Candidate) : Bool :=
  c.succeeded && c.valid && c.verified && c.located &&
    decide (current = c.plan.definition) &&
    decide (c.output = c.inspected) && decide (c.inspected = c.stored)

theorem accepted_iff (current : Definition) (c : Candidate) :
    accepted current c = true ↔ c.succeeded ∧ c.valid ∧ c.verified ∧ c.located ∧
    current = c.plan.definition ∧ c.output = c.inspected ∧ c.inspected = c.stored := by
  simp [accepted, and_assoc]
-- /span:preparation

-- span:execution
structure Execution where
  plan : Prepared
  output : Snapshot
  storage : Storage
  deriving DecidableEq, Repr

def observe (c : Candidate) : Execution := ⟨c.plan, c.stored, c.storage⟩

inductive Observation where
  | restored | reacquired | executed | rerunMatched | rerunDiffered
  deriving DecidableEq, Repr

def classify (previous : Option Execution) (e : Execution) (reacquired : Bool) : Observation :=
  if reacquired then .reacquired else
  match previous with
  | none => .executed
  | some old =>
    if old.plan.definition.method = e.plan.definition.method ∧
        old.plan.inputs = e.plan.inputs ∧ old.plan.previous = e.plan.previous then
      if old.output = e.output then .rerunMatched else .rerunDiffered
    else .executed

theorem rerun_matched_iff (old new : Execution) :
    classify (some old) new false = .rerunMatched ↔
      old.plan.definition.method = new.plan.definition.method ∧
      old.plan.inputs = new.plan.inputs ∧ old.plan.previous = new.plan.previous ∧
      old.output = new.output := by
  simp [classify]
  split <;> simp_all

/-- A new observation can leave the version seen by consumers unchanged. -/
def propagates (old : Option Execution) (new : Execution) : Bool :=
  match old with
  | none => true
  | some earlier => decide (earlier.output ≠ new.output ∨ earlier.storage ≠ new.storage)

theorem unchanged_iff (old new : Execution) :
    propagates (some old) new = false ↔ old.output = new.output ∧ old.storage = new.storage := by
  simp [propagates]
-- /span:execution

-- span:transitions
/-- The adopted execution is separate from both declared method and local
observation. A bare restored snapshot can lack a producer observation. -/
structure Adoption where
  snapshot : Snapshot
  execution : Option Execution
  deriving DecidableEq, Repr

structure Version where
  declaration : Definition
  adopted : Option Adoption
  pins : Claims.Pins := fun _ => none

structure State where
  version : Version
  observation : Option Observation := none
  failed : Bool := false

inductive Action where
  | edit (d : Definition)
  | run (candidate : Candidate) (reacquired : Bool := false)
  | pin (requests : List Claims.Review)
  | restore (v : Version)
  | merge (v : Version) (methodChanged : Bool)
  | examine

def State.execution (s : State) : Option Execution := s.version.adopted.bind Adoption.execution

def step (s : State) : Action → State
  | .edit d => { s with version := { s.version with declaration := d } }
  | .pin batch =>
    { s with version := { s.version with pins := Claims.pinBatch s.version.pins batch } }
  | .run c reacquire =>
    if accepted s.version.declaration c then
      let e := observe c
      { version := { s.version with adopted := some ⟨e.output, some e⟩ }
        observation := some (classify s.execution e reacquire) }
    else { s with failed := true }
  | .restore v => { version := v, observation := some .restored }
  | .merge v changed =>
    if changed then { version := { v with adopted := none } }
    else { version := v, observation := some .restored }
  | .examine => s

def play (s : State) (ops : List Action) : State := ops.foldl step s

theorem rejection_keeps_version (s : State) (c : Candidate) (reacquire : Bool)
    (h : accepted s.version.declaration c = false) :
    (step s (.run c reacquire)).version = s.version ∧
    (step s (.run c reacquire)).failed = true := by simp [step, h]

theorem changed_schema_rejected (s : State) (c : Candidate) (reacquire : Bool)
    (changed : s.version.declaration.method.schema ≠ c.plan.definition.method.schema) :
    (step s (.run c reacquire)).version = s.version := by
  apply (rejection_keeps_version s c reacquire _).1
  have ne : s.version.declaration ≠ c.plan.definition :=
    fun eq => changed (congrArg (fun d : Definition => d.method.schema) eq)
  simp [accepted, ne]

theorem successful_provenance (s : State) (c : Candidate) (reacquire : Bool)
    (ok : (step s (.run c reacquire)).failed = false) :
    (step s (.run c reacquire)).execution = some ⟨c.plan, c.inspected, c.storage⟩ ∧
    c.plan.definition = s.version.declaration ∧
    (step s (.run c reacquire)).version.pins = s.version.pins := by
  cases h : accepted s.version.declaration c with
  | false => simp [step, h] at ok
  | true =>
    obtain ⟨_, _, _, _, same, _, stored⟩ := (accepted_iff _ _).mp h
    simp [State.execution, step, h, observe, same.symm, stored]
-- /span:transitions

-- span:history
/-- Every selected execution in a valid version produced the accepted bytes. -/
def coherent (v : Version) : Prop :=
  ∀ a e, v.adopted = some a → a.execution = some e → a.snapshot = e.output

def admitted : Action → Prop
  | .restore v | .merge v false => coherent v
  | _ => True

theorem step_coherent (s : State) (op : Action) (h : coherent s.version)
    (legal : admitted op) : coherent (step s op).version := by
  cases op with
  | run c reacquire =>
    cases ok : accepted s.version.declaration c
    · simpa [step, ok] using h
    · simp [step, ok, coherent]
      rintro _ e rfl he
      exact congrArg Execution.output (Option.some.inj he)
  | merge v changed =>
    cases changed
    · exact legal
    · simp [step, coherent]
  | restore => exact legal
  | edit | pin | examine => exact h

theorem history_coherent (s : State) (ops : List Action) (h : coherent s.version)
    (legal : ∀ op ∈ ops, admitted op) : coherent (play s ops).version := by
  induction ops generalizing s with
  | nil => exact h
  | cons op rest ih =>
    exact ih (step s op) (step_coherent s op h (legal op (by simp)))
      (fun a mem => legal a (List.mem_cons_of_mem _ mem))

/-- Local execution comparisons cannot be imported by a restore or merge. -/
theorem restore_cannot_compare (s : State) (v : Version) (changed : Bool) :
    (step s (.restore v)).observation = some .restored ∧
    (step s (.merge v changed)).observation ≠ some .rerunMatched ∧
    (changed = true → (step s (.merge v changed)).execution = none) := by
  cases changed <;> simp [step, State.execution]

theorem edit_restore_differ (s : State) (v : Version)
    (different : s.version.adopted ≠ v.adopted) :
    (step s (.edit v.declaration)).version.declaration =
      (step s (.restore v)).version.declaration ∧
    (step s (.edit v.declaration)).version.adopted ≠
      (step s (.restore v)).version.adopted := ⟨rfl, different⟩
-- /span:history

-- span:judgments
/-- Inspect the judgment of the selected version against today's sources.
Restoration alone neither renews a pin nor proves its current validity. -/
def inspectClaim (s : State) (key : Nat) (reading : Claims.Reading) : Claims.State :=
  let pin := ((s.version.pins key).map Claims.Pin.saved).getD .absent
  Claims.evaluate pin reading

theorem reviewed_version (s : State) (r : Claims.Review) (j : Claims.Judgment)
    (ok : Claims.prepare r = some j) :
    (step s (.pin [r])).version.pins r.key = some j ∧
    (step s (.pin [r])).execution = s.execution := by
  simp [step, Claims.pinBatch, List.mapM_cons, ok, State.execution]

theorem restored_judgment_iff (s : State) (v : Version) (key : Nat) (r : Claims.Reading) :
    inspectClaim (step s (.restore v)) key r = .matched ↔
      ∃ old now, v.pins key = some old ∧ Claims.resolve r = some now ∧
        old.definition = now.definition ∧ old.subject = now.subject ∧
        Claims.aligned old.citations now.citations = true ∧
        ∀ x ∈ now.selected, x ∈ old.selected := by
  cases saved : v.pins key <;> cases read : Claims.resolve r <;>
    simp [inspectClaim, step, saved, Claims.evaluate, read, Claims.matched_iff]
-- /span:judgments

end EvidenceCore.Production

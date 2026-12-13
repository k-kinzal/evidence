import EvidenceCore.Production

/-!
# Currency, propagation and retries

A finite list represents the declared inputs. Each slot includes the recorded
and current selections, even when the current resolution failed. Diagnosing
a command and deciding whether to run it are separate projections.
-/
namespace EvidenceCore.Freshness
open Production

-- span:inputs
inductive Resolution where
  | resolved (value : Input)
  | waiting | unavailable | storageConflict
  deriving DecidableEq, Repr

structure Slot where
  fixed : Bool
  used : Option Input
  current : Resolution
  deriving DecidableEq, Repr

inductive Reason where
  | neverRun | method | input | due | modified | missing | storage | failed
  | waiting | inputMissing
  deriving DecidableEq, Repr

def inputReason (s : Slot) : Option Reason :=
  if s.fixed then none else
  match s.current, s.used with
  | .resolved _, none => some .input
  | .resolved now, some old =>
    if old.changed { now with fixed := false } then some .input else none
  | .storageConflict, _ => some .storage
  | .waiting, none => none
  | _, _ => some .inputMissing

def upstream (dry : Bool) (changed : List Slot) : Bool :=
  changed.any fun s => !s.fixed && (dry || (inputReason s).isSome)

theorem propagation_requires_a_change (xs : List Slot) :
    upstream false xs = true ↔ ∃ s ∈ xs, s.fixed = false ∧ (inputReason s).isSome = true := by
  simp [upstream, List.any_eq_true]

theorem no_unselected_propagation (i : Input) (a b : Snapshot) (f : Nat) :
    upstream false [⟨false, some { i with capture := ⟨a, some f⟩ },
        .resolved { i with capture := ⟨b, some f⟩ }⟩] = false := by
  simp [upstream, inputReason, Input.changed, Capture.part]
-- /span:inputs

-- span:currency
def severity : Reason → Health
  | .due => .due
  | .modified => .modified
  | .missing | .waiting => .missing
  | .failed => .failed
  | .inputMissing => .stale
  | _ => .stale

def actionable : Reason → Bool
  | .failed | .waiting | .inputMissing => false
  | _ => true

def due (last now : Nat) : Option Nat → Bool
  | none => false
  | some interval => decide (last + interval ≤ now)

inductive Basis where
  | absent | pending
  | restored (definitionMatches hasInputs : Bool)
  | displaced
  | observed (method : Method) (inputs : List Slot) (elapsed : Bool)
  deriving DecidableEq, Repr

def reasons (method : Method) : Basis → List Reason
  | .absent => [.neverRun]
  | .pending => [.waiting]
  | .displaced => [.method]
  | .restored same inputs => if !same then [.method] else if inputs then [.input] else []
  | .observed prior slots elapsed =>
    (if prior = method then [] else [.method]) ++
    (if elapsed then [.due] else []) ++ slots.filterMap inputReason

def disk (adopted : Snapshot) : Option Snapshot → List Reason
  | none => [.missing]
  | some current => if current = adopted then [] else [.modified]

def currency (method : Method) (basis : Basis) (other : List Reason) : Health :=
  aggregate ((reasons method basis ++ other).map severity)

theorem current_iff_no_reasons (m : Method) (b : Basis) (other : List Reason) :
    currency m b other = .ok ↔ reasons m b = [] ∧ other = [] := by
  have clean : ∀ rs : List Reason, aggregate (rs.map severity) = .ok ↔ rs = [] := by
    intro rs
    rw [aggregate_ok_iff]
    cases rs with
    | nil => simp
    | cons r rs => cases r <;> simp [severity]
  exact (clean _).trans List.append_eq_nil_iff

theorem current_observed (m prior : Method) (slots : List Slot) (elapsed : Bool) :
    currency m (.observed prior slots elapsed) [] = .ok ↔
      prior = m ∧ elapsed = false ∧ (∀ s ∈ slots, inputReason s = none) := by
  rw [current_iff_no_reasons]
  by_cases same : prior = m <;> cases elapsed <;>
    simp [reasons, same, List.filterMap_eq_nil_iff]

theorem due_boundary (last now interval : Nat) :
    due last now (some interval) = true ↔ last + interval ≤ now := by simp [due]
-- /span:currency

-- span:scheduling
inductive Scope where
  | ordinary | named | rendered | downstream | isolated
  deriving DecidableEq, Repr

structure Request where
  scope : Scope
  force : Bool := false
  sameFailure : Bool := false
  retryDue : Bool := false
  changes : Bool := false
  facts : List Reason := []
  deriving DecidableEq, Repr

def shouldRun (r : Request) : Bool :=
  match r.scope with
  | .named => true
  | .isolated => false
  | .downstream => r.changes
  | .ordinary | .rendered =>
    (r.scope == .ordinary && r.force) ||
      ((!r.sameFailure || r.retryDue) && (r.changes || r.facts.any actionable))

theorem suppressed_retry (r : Request) (scope : r.scope = .ordinary)
    (same : r.sameFailure = true) (force : r.force = false) (early : r.retryDue = false) :
    shouldRun r = false := by simp [shouldRun, scope, same, force, early]

theorem targets_and_isolation (r : Request) :
    shouldRun { r with scope := .named } = true ∧
    shouldRun { r with scope := .isolated } = false ∧
    shouldRun { r with scope := .downstream } = r.changes := by simp [shouldRun]

theorem ordinary_run_iff (rs : List Reason) :
    shouldRun { scope := .ordinary, facts := rs } = true ↔
      ∃ reason ∈ rs, actionable reason = true := by simp [shouldRun, List.any_eq_true]
-- /span:scheduling

end EvidenceCore.Freshness

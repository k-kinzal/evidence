/-!
# Versions and equality

Naturals stand for identities. Equality of two digest values is an observation
at the store interface. The parser, selector implementation and hash function
are outside this model.
-/
namespace EvidenceCore

-- span:snapshots
inductive Kind where
  | blob | tree
  deriving DecidableEq, Repr

structure Snapshot where
  kind : Kind
  digest : Nat
  deriving DecidableEq, Repr

inductive Verdict where
  | reproduced | mismatch | unavailable
  deriving DecidableEq, Repr

def compareOutput (expected actual : Snapshot) : Verdict :=
  if expected = actual then .reproduced else .mismatch

theorem reproduced_iff_typed_equal (x y : Snapshot) :
    compareOutput x y = .reproduced ↔ x.kind = y.kind ∧ x.digest = y.digest := by
  cases x
  cases y
  simp [compareOutput]

theorem kind_change_mismatches (x y : Snapshot) (h : x.kind ≠ y.kind) :
    compareOutput x y = .mismatch := by
  have different : x ≠ y := fun eq => h (congrArg Snapshot.kind eq)
  simp [compareOutput, different]
-- /span:snapshots

-- span:version
inductive Origin where
  | written | generated

structure Versions where
  working : Option Snapshot
  adopted : Option Snapshot

/-- Fixed revisions have already been resolved against the object store.
A failed lookup stays unavailable even if a current version exists. -/
inductive Revision where
  | current
  | fixed (lookup : Option Snapshot)

def present (v : Versions) (origin : Origin) : Revision → Option Snapshot
  | .fixed lookup => lookup
  | .current => match origin with
    | .written => v.working
    | .generated => v.adopted

theorem fixed_is_independent (a b : Versions) (x y : Origin) (s : Option Snapshot) :
    present a x (.fixed s) = present b y (.fixed s) := by rfl

theorem generated_tracks_adoption (a b : Versions) :
    present a .generated .current = present b .generated .current ↔
    a.adopted = b.adopted := by rfl
-- /span:version

-- span:selection
/-- When a path or selector is present, the caller supplies the digest of the
selected file or canonical passage from this capture. Failed selections are
represented by an absent citation or input, never by a whole snapshot. -/
inductive Part where
  | whole (snapshot : Snapshot)
  | selected (digest : Nat)
  deriving DecidableEq, Repr

structure Capture where
  root : Snapshot
  fragment : Option Nat
  deriving DecidableEq, Repr

def Capture.part (c : Capture) : Part :=
  match c.fragment with
  | none => .whole c.root
  | some f => .selected f

theorem same_selection_iff (a b : Capture) :
    a.part = b.part ↔ a.fragment = b.fragment ∧ (a.fragment = none → a.root = b.root) := by
  unfold Capture.part
  cases a.fragment <;> cases b.fragment <;> simp

inductive Storage where
  | plain | encrypted
  deriving DecidableEq, Repr

/-- The name includes the alias. Context also exposes the resolved Ledger ID.
For freshness we project away the unselected bytes. Execution needs all of them. -/
structure Input where
  name : Nat
  target : Nat
  fileName : Option Nat
  capture : Capture
  storage : Option Storage
  fixed : Bool
  deriving DecidableEq, Repr

def Input.changed (old now : Input) : Bool :=
  !now.fixed && (decide (old.target ≠ now.target) ||
    (old.storage.isSome && decide (old.storage ≠ now.storage)) ||
    decide (old.capture.part ≠ now.capture.part))

theorem input_unchanged_iff (old now : Input) (current : now.fixed = false) :
    old.changed now = false ↔
      old.target = now.target ∧
      (old.storage.isSome = true → old.storage = now.storage) ∧
      old.capture.part = now.capture.part := by
  simp [Input.changed, current, and_assoc]

theorem outside_change_irrelevant (i : Input) (a b : Snapshot) (f : Nat) :
    Input.changed { i with capture := ⟨a, some f⟩ }
      { i with capture := ⟨b, some f⟩ } = false := by
  simp [Input.changed, Capture.part]
-- /span:selection

-- span:severity
inductive Health where
  | ok | due | suspect | stale | modified | failed | missing | broken
  deriving DecidableEq, Repr

def Health.rank : Health → Nat
  | .ok => 0 | .due => 1 | .suspect => 2 | .stale => 3
  | .modified => 4 | .failed => 5 | .missing => 6 | .broken => 7

def aggregate : List Health → Health
  | [] => .ok
  | h :: tail =>
    let rest := aggregate tail
    if h.rank > rest.rank then h else rest

theorem aggregate_dominates (hs : List Health) (h : Health) (mem : h ∈ hs) :
    h.rank ≤ (aggregate hs).rank := by
  induction hs with
  | nil => simp at mem
  | cons x xs ih =>
    simp only [List.mem_cons] at mem
    simp only [aggregate]
    rcases mem with rfl | rest
    · split <;> omega
    · have := ih rest
      split <;> omega

theorem aggregate_ok_iff (hs : List Health) :
    aggregate hs = .ok ↔ ∀ h ∈ hs, h = .ok := by
  constructor
  · intro eq h mem
    have bound := aggregate_dominates hs h mem
    rw [eq] at bound
    cases h <;> simp [Health.rank] at bound ⊢
  · induction hs with
    | nil => exact fun _ => rfl
    | cons h hs ih =>
      intro all
      rw [aggregate, ih (fun k mem => all k (List.mem_cons_of_mem _ mem)),
        all h (by simp)]
      simp
-- /span:severity

end EvidenceCore

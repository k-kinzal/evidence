import EvidenceCore.Production
import Ledger.Confidentiality
import Ledger.Journal
import Ledger.DAG

/-!
# Core at the Ledger and Extension boundaries

The inputs here are the results of discovery and resolution. Ledger owns
graph admission, protection and journal recovery. These proofs concern
which facts Core submits, and what a successful result permits it to infer.
-/
namespace EvidenceCore.Boundary
open Ledger.Confidentiality

-- span:dependencies
inductive Role where
  | input | citation | templateInput | previous | selection
  deriving DecidableEq, Repr

structure Ground where
  id : String
  role : Role
  storage : Option Storage
  fixed : Bool := false
  deriving DecidableEq, Repr

/-- Only direct references to the same current subject and query membership
are omitted. A captured previous subject or a fixed self-reference still
influences storage policy. -/
def protects (owner : String) (g : Ground) : Bool :=
  g.role != .selection &&
    !(g.role == .citation && g.id == owner && !g.fixed)

def visibility : Option Storage → DependencyVisibility
  | some .plain => .depPublic
  | some .encrypted => .depConfidential
  | none => .depUnknown

def dependencies (owner : String) (gs : List Ground) :=
  (gs.filter (protects owner)).map fun g => (g.id, visibility g.storage)

theorem dependency_iff (owner : String) (gs : List Ground) (d : String × DependencyVisibility) :
    d ∈ dependencies owner gs ↔
      ∃ g ∈ gs, protects owner g ∧ (g.id, visibility g.storage) = d := by
  simp [dependencies, and_assoc]

theorem public_requires_every_ground (owner : String) (gs : List Ground)
    (request : Option Visibility) (encrypted : Bool)
    (ok : propagate request encrypted (dependencies owner gs) = .ok .visPublic) :
    ∀ g ∈ gs, protects owner g → g.storage = some .plain := by
  intro g mem yes
  have listed := (dependency_iff owner gs (g.id, visibility g.storage)).mpr ⟨g, mem, yes, rfl⟩
  have publicGround : visibility g.storage = .depPublic :=
    public_implies_all_public request encrypted _ _ ok _ listed
  cases h : g.storage with
  | none => simp [h, visibility] at publicGround
  | some s => cases s <;> simp_all [visibility]

theorem unknown_blocks_public (owner : String) (gs : List Ground)
    (request : Option Visibility) (encrypted : Bool) (g : Ground) (mem : g ∈ gs)
    (yes : protects owner g) (unknown : g.storage = none) :
    propagate request encrypted (dependencies owner gs) ≠ .ok .visPublic := by
  intro ok
  have := public_requires_every_ground owner gs request encrypted ok g mem yes
  simp [unknown] at this
-- /span:dependencies

-- span:templates
inductive Policy where
  | inherit | localOnly | confidential | share
  deriving DecidableEq, Repr

structure Member where
  key : Nat
  path : Nat
  alias : Nat
  policy : Policy
  valid : Bool
  deriving DecidableEq, Repr

def memberId (template : Nat) (m : Member) := (template, m.key)

theorem member_continuity (a b : Nat) (x y : Member) :
    memberId a x = memberId b y ↔ a = b ∧ x.key = y.key := by simp [memberId]

def permitted (localInput : Bool) (storage : Storage) (m : Member) : Bool :=
  m.valid && (!localInput || m.policy == .inherit || m.policy == .localOnly) &&
  (storage != .encrypted || m.policy != .share)

def render (localInput : Bool) (storage : Storage) (ms : List Member) : Option (List Member) :=
  if (ms.map Member.key).Nodup ∧ (ms.map Member.path).Nodup ∧
      (ms.map Member.alias).Nodup ∧ ms.all (permitted localInput storage) then
    some (ms.map fun m => if localInput then { m with policy := .localOnly } else m)
  else none

def refresh (prior : List Member) (evaluated : Option (List Member)) :=
  evaluated.getD prior

theorem invalid_member_preserves_batch (old ms : List Member) (localInput : Bool) (s : Storage)
    (m : Member) (mem : m ∈ ms) (bad : permitted localInput s m = false) :
    refresh old (render localInput s ms) = old := by
  have fails : ¬ ∀ x ∈ ms, permitted localInput s x = true :=
    fun h => Bool.false_ne_true (bad.symm.trans (h _ mem))
  simp [refresh, render, fails]

theorem rendered_keys_unique (ms out : List Member) (localInput : Bool) (s : Storage)
    (ok : render localInput s ms = some out) :
    (out.map Member.key).Nodup ∧ out.map Member.key = ms.map Member.key := by
  unfold render at ok
  split at ok
  · rename_i valid
    obtain rfl := Option.some.inj ok
    cases localInput <;> simp [List.map_map, Function.comp_def, valid.1]
  · contradiction
-- /span:templates

-- span:reports
structure Register where
  knowledge : Production.State
  retained : List Snapshot
  published : List Nat

structure Report where
  digest : Nat
  inputs : List (Snapshot × Option Storage)

def recordReport (s : Register) (r : Report) : Register :=
  { s with
    retained := r.inputs.map Prod.fst
    published := if r.inputs.all (fun i => decide (i.2 = some .plain))
                 then r.digest :: s.published else s.published }

theorem report_separation (s : Register) (reports : List Report) :
    (reports.foldl recordReport s).knowledge = s.knowledge := by
  induction reports generalizing s with
  | nil => rfl
  | cons report tail ih => exact ih (recordReport s report)

theorem private_report_stays_local (s : Register) (r : Report) (i : Snapshot × Option Storage)
    (mem : i ∈ r.inputs) (blocked : i.2 ≠ some .plain) :
    (recordReport s r).published = s.published ∧
      i.1 ∈ (recordReport s r).retained := by
  simp [recordReport]
  exact ⟨⟨i.1, i.2, mem, blocked⟩, ⟨i.2, mem⟩⟩
-- /span:reports

-- span:journal
open Ledger.Journal

/-- Keys stand for the published output, observed execution and accepted head.
One journal operation per distinct key commits the corresponding identities. -/
structure Publication where
  output : Nat
  execution : Nat
  head : Nat

def writes (p : Publication) : List Op :=
  [(0, some p.output), (1, some p.execution), (2, some p.head)]

def readPublication (s : FsState) := (s 0, s 1, s 2)

theorem recovery_keeps_publication_together (before : FsState) (p : Publication)
    (m : RedoMachine) (reachable : RedoReachable before (writes p) m) :
    readPublication (redoRecover m).fs = readPublication before ∨
    readPublication (redoRecover m).fs = (some p.output, some p.execution, some p.head) := by
  have distinct : DisjointKeys (writes p) := by simp [writes, DisjointKeys]
  rcases redo_crash_atomicity distinct reachable with old | new
  · exact Or.inl (congrArg readPublication old)
  · exact Or.inr (by rw [new]; rfl)

theorem aborted_update_restores_all (before current : FsState) (stack : List (List Op))
    (execution : OpExecution before current stack) :
    readPublication (rollbackStack current stack) = readPublication before :=
  congrArg readPublication (undo_operation_restores_init execution)
-- /span:journal

-- span:ancestry
/-- A revert advances the current stream, although the restored result can
come from a different branch. Only the displaced head is its causal parent. -/
def revertHeader (old : Ledger.DAG.Record) (parent : Nat) : Ledger.DAG.Record :=
  { old with parents := [parent], rank := old.rank + 1 }

theorem revert_valid (s : Ledger.DAG.Store) (wellFormed : Ledger.DAG.WellFormed s)
    (prior fresh : Nat) (old : Ledger.DAG.Record)
    (found : s prior = some old) (unused : s fresh = none) :
    Ledger.DAG.WellFormed (Ledger.DAG.insertRecord s fresh (revertHeader old prior)) := by
  apply Ledger.DAG.insert_preserves_well_formed wellFormed unused
  intro p parent
  simp [revertHeader] at parent
  subst p
  exact ⟨old, found, rfl, Nat.lt_succ_self _⟩
-- /span:ancestry

end EvidenceCore.Boundary

/-!
# Crash-Recovery Atomicity for Redo and Undo Journals

Formalizes `crates/evidence-ledger/src/journal.rs` and `journal_operation.rs`:
1. Single-transaction redo journal (`RedoJournal`), including **destructive staged-file
   consumption** (modeling `rename` moving each staged file out of the journal directory):
   - Proves **Crash Atomicity**: crashing at ANY point (before commit, at commit, mid-apply,
     or before cleanup) and running `recover` yields EITHER the exact initial state (if
     uncommitted) OR the exact post-transaction state (if committed), NEVER a mixed state.
   - Proves **Recovery Idempotence**: crashing mid-recovery and running `recover` again
     still reaches the exact target state.
2. Multi-unit operation undo journal (`UndoOperation`):
   - Records exact pre-images before each provisional unit becomes visible.
   - Proves **Operation Atomicity**: crashing before the operation commit marker and
     running reverse-order undo recovery restores the exact pre-operation state.
   - Proves **Mid-Rollback Crash Idempotence** (`undo_crash_recovery_idempotent`): even if
     recovery crashes after rolling back any prefix of the undo stack (retiring completed
     entries to `*.done`), resuming rollback still restores the exact pre-operation state.
-/

namespace Ledger.Journal

/-- Abstract filesystem / key-value state modeled as a total map from keys to optional values. -/
abbrev FsState := Nat → Option Nat

/-- A single atomic update: either set `key` to `some val` or delete `key` (`none`). -/
abbrev Op := Nat × Option Nat

/-- Apply a single atomic operation to `FsState`. -/
def applyOp (st : FsState) (op : Op) : FsState :=
  fun k => if k = op.1 then op.2 else st k

/-- Apply a sequence of operations left-to-right. -/
def applyOps (st : FsState) : List Op → FsState
  | [] => st
  | op :: rest => applyOps (applyOp st op) rest

/-- All keys written in an op list are distinct (enforced in `Transaction::commit`). -/
def DisjointKeys : List Op → Prop
  | [] => True
  | op :: rest => (∀ op' ∈ rest, op'.1 ≠ op.1) ∧ DisjointKeys rest

theorem applyOp_comm {st : FsState} {op1 op2 : Op} (hne : op1.1 ≠ op2.1) :
    applyOp (applyOp st op1) op2 = applyOp (applyOp st op2) op1 := by
  funext k
  unfold applyOp
  by_cases h1 : k = op1.1 <;> by_cases h2 : k = op2.1
  · subst h1; exact absurd h2 hne
  · simp [h1, hne]
  · simp [h2, hne.symm]
  · simp [h1, h2]

theorem applyOp_idem (st : FsState) (op : Op) :
    applyOp (applyOp st op) op = applyOp st op := by
  funext k
  unfold applyOp
  by_cases h : k = op.1 <;> simp [h]

theorem applyOps_append (st : FsState) (ops1 ops2 : List Op) :
    applyOps st (ops1 ++ ops2) = applyOps (applyOps st ops1) ops2 := by
  induction ops1 generalizing st with
  | nil => rfl
  | cons op rest ih => exact ih (applyOp st op)

/-- Applying an already-applied prefix of a disjoint batch is completely idempotent! -/
theorem applyOps_replay_idempotent {st : FsState} {prefixOps suffixOps : List Op}
    (hdisj : DisjointKeys (prefixOps ++ suffixOps)) :
    applyOps (applyOps st prefixOps) (prefixOps ++ suffixOps) =
    applyOps st (prefixOps ++ suffixOps) := by
  induction prefixOps generalizing st with
  | nil => rfl
  | cons op rest ih =>
    simp only [List.cons_append, DisjointKeys] at hdisj
    rcases hdisj with ⟨hfresh, hrest_disj⟩
    have hcomm : ∀ (l : List Op) (s : FsState),
        (∀ op' ∈ l, op'.1 ≠ op.1) →
        applyOp (applyOps s l) op = applyOps (applyOp s op) l := by
      intro l
      induction l with
      | nil => intro _ _; rfl
      | cons hd tl ihl =>
        intro s hne
        have hhd : hd.1 ≠ op.1 := hne hd (by simp)
        have htl : ∀ op' ∈ tl, op'.1 ≠ op.1 := fun op' h => hne op' (by simp [h])
        simp only [applyOps]
        rw [ihl (applyOp s hd) htl, applyOp_comm hhd]
    have hfresh_rest : ∀ op' ∈ rest, op'.1 ≠ op.1 :=
      fun op' h => hfresh op' (List.mem_append_left suffixOps h)
    calc
      applyOps (applyOps st (op :: rest)) (op :: (rest ++ suffixOps))
          = applyOps (applyOp (applyOps (applyOp st op) rest) op) (rest ++ suffixOps) := rfl
      _ = applyOps (applyOps (applyOp (applyOp st op) op) rest) (rest ++ suffixOps) := by
            rw [hcomm rest (applyOp st op) hfresh_rest]
      _ = applyOps (applyOps (applyOp st op) rest) (rest ++ suffixOps) := by
            rw [applyOp_idem]
      _ = applyOps (applyOp st op) (rest ++ suffixOps) := ih hrest_disj
      _ = applyOps st (op :: (rest ++ suffixOps)) := rfl

/-!
## Part 1: Single-Transaction Redo Journal with Destructive Staged-File Consumption

Models `journal.rs::apply`: each write moves (`rename`) its staged file out of the journal
directory (consuming it), whereas deletions re-execute idempotently. Under `DisjointKeys`,
skipping already-consumed staged writes and replaying remaining ops reaches exact `applyOps init ops`.
-/

/-- Destructive replay of `ops`: writes whose key is in `consumed` (staged file already moved)
    are skipped, while remaining writes and deletions are applied. -/
def applyWithConsumed (consumed : Nat → Bool) (st : FsState) : List Op → FsState
  | [] => st
  | op :: rest =>
    match op.2 with
    | some _ =>
      if consumed op.1 then applyWithConsumed consumed st rest
      else applyWithConsumed consumed (applyOp st op) rest
    | none =>
      applyWithConsumed consumed (applyOp st op) rest

/-- Indicator of keys already applied in `pref`. -/
def inPrefix (pref : List Op) (k : Nat) : Bool :=
  pref.any (fun op => op.1 == k)

theorem applyWithConsumed_eq_applyOps_of_disjoint
    {st : FsState} {pref suff : List Op}
    (hdisj : DisjointKeys (pref ++ suff)) :
    applyWithConsumed (inPrefix pref) (applyOps st pref) (pref ++ suff) =
    applyOps st (pref ++ suff) := by
  have hpref_skip : ∀ (l : List Op) (s : FsState),
      (∀ op ∈ l, inPrefix pref op.1 = true) →
      (∀ op ∈ l, op.2 = none → s op.1 = none) →
      applyWithConsumed (inPrefix pref) s l = s := by
    intro l
    induction l with
    | nil => intro _ _ _; rfl
    | cons op rest ih =>
      intro s hall hdel
      have hop := hall op (by simp)
      have hrest : ∀ o ∈ rest, inPrefix pref o.1 = true := fun o h => hall o (by simp [h])
      have hdel_rest : ∀ o ∈ rest, o.2 = none → s o.1 = none := fun o h => hdel o (by simp [h])
      cases hv : op.2 with
      | some v =>
        simp only [applyWithConsumed, hv, hop, ↓reduceIte]
        exact ih s hrest hdel_rest
      | none =>
        have hs0 : s op.1 = none := hdel op (by simp) hv
        have hnop : applyOp s op = s := by
          funext k
          unfold applyOp
          by_cases hk : k = op.1
          · subst hk; simp [hv, hs0]
          · simp [hk]
        simp only [applyWithConsumed, hv, hnop]
        exact ih s hrest hdel_rest
  have hsplit_apply : ∀ (l1 l2 : List Op) (s : FsState),
      applyWithConsumed (inPrefix pref) s (l1 ++ l2) =
      applyWithConsumed (inPrefix pref) (applyWithConsumed (inPrefix pref) s l1) l2 := by
    intro l1
    induction l1 with
    | nil => intro _ _; rfl
    | cons op rest ih =>
      intro l2 s
      cases hv : op.2 with
      | some v =>
        simp only [List.cons_append, applyWithConsumed, hv]
        split <;> exact ih l2 _
      | none =>
        simp only [List.cons_append, applyWithConsumed, hv]
        exact ih l2 _
  have hsuff_all : ∀ (l : List Op) (s : FsState),
      (∀ op ∈ l, inPrefix pref op.1 = false) →
      applyWithConsumed (inPrefix pref) s l = applyOps s l := by
    intro l
    induction l with
    | nil => intro _ _; rfl
    | cons op rest ih =>
      intro s hfalse
      have hop := hfalse op (by simp)
      have hrest : ∀ o ∈ rest, inPrefix pref o.1 = false := fun o h => hfalse o (by simp [h])
      cases hv : op.2 with
      | some v =>
        simp only [applyWithConsumed, applyOps, hv, hop, Bool.false_eq_true, ↓reduceIte]
        exact ih (applyOp s op) hrest
      | none =>
        simp only [applyWithConsumed, applyOps, hv]
        exact ih (applyOp s op) hrest
  have hpref_del_none : ∀ (l : List Op) (s : FsState),
      DisjointKeys l →
      ∀ op ∈ l, op.2 = none → applyOps s l op.1 = none := by
    intro l
    induction l with
    | nil => intro _ _ _ h; cases h
    | cons hd tl ih =>
      intro s ⟨hfresh, htl⟩ op hmem hnone
      simp only [List.mem_cons] at hmem
      rcases hmem with rfl | hrest
      · have hpres : ∀ (m : List Op) (s' : FsState),
            (∀ o ∈ m, o.1 ≠ op.1) → applyOps s' m op.1 = s' op.1 := by
          intro m
          induction m with
          | nil => intro _ _; rfl
          | cons o os ihm =>
            intro s' hne
            have ho : o.1 ≠ op.1 := hne o (by simp)
            have hos : ∀ o' ∈ os, o'.1 ≠ op.1 := fun o' h => hne o' (by simp [h])
            simp only [applyOps]
            rw [ihm (applyOp s' o) hos]
            unfold applyOp
            have : op.1 ≠ o.1 := fun h => ho h.symm
            simp [this]
        simp only [applyOps]
        rw [hpres tl (applyOp s op) hfresh]
        simp [applyOp, hnone]
      · exact ih (applyOp s hd) htl op hrest hnone
  have hdisj_left : ∀ (l : List Op), DisjointKeys (l ++ suff) → DisjointKeys l := by
    intro l
    induction l with
    | nil => intro _; trivial
    | cons hd tl ih =>
      intro ⟨hf, hr⟩
      exact ⟨fun o ho => hf o (List.mem_append_left suff ho), ih hr⟩
  have hdisj_pref : DisjointKeys pref := hdisj_left pref hdisj
  have hsuff_disj : ∀ op ∈ suff, inPrefix pref op.1 = false := by
    intro op hop
    unfold inPrefix
    rw [List.any_eq_false]
    intro p hp
    simp only [beq_iff_eq]
    intro heq
    have hneq : ∀ (l : List Op), DisjointKeys (l ++ suff) → ∀ p ∈ l, ∀ o ∈ suff, o.1 ≠ p.1 := by
      intro l
      induction l with
      | nil => intro _ _ h; cases h
      | cons hd tl ihl =>
        intro ⟨hf, hr⟩ p hp o ho
        simp only [List.mem_cons] at hp
        rcases hp with rfl | htl
        · exact hf o (List.mem_append_right tl ho)
        · exact ihl hr p htl o ho
    exact hneq pref hdisj p hp op hop heq.symm
  rw [hsplit_apply pref suff (applyOps st pref)]
  rw [hpref_skip pref (applyOps st pref)
        (fun op hop => by unfold inPrefix; exact List.any_eq_true.mpr ⟨op, hop, by simp⟩)
        (fun op hop hnone => hpref_del_none pref st hdisj_pref op hop hnone)]
  rw [hsuff_all suff (applyOps st pref) hsuff_disj]
  rw [← applyOps_append]

inductive RedoPhase where
  | staging
  | committed
  | cleaned
  deriving DecidableEq, Repr

structure RedoMachine where
  fs : FsState
  consumed : Nat → Bool
  phase : RedoPhase
  manifest : List Op

inductive RedoReachable (init : FsState) (ops : List Op) : RedoMachine → Prop where
  | start :
      RedoReachable init ops { fs := init, consumed := fun _ => false, phase := .staging, manifest := ops }
  | commit :
      RedoReachable init ops { fs := init, consumed := fun _ => false, phase := .committed, manifest := ops }
  | partialApply (pref suff : List Op) (hsplit : pref ++ suff = ops) :
      RedoReachable init ops
        { fs := applyOps init pref, consumed := inPrefix pref, phase := .committed, manifest := ops }
  | finish :
      RedoReachable init ops
        { fs := applyOps init ops, consumed := inPrefix ops, phase := .cleaned, manifest := [] }

def redoRecover (m : RedoMachine) : RedoMachine :=
  match m.phase with
  | .staging => { fs := m.fs, consumed := m.consumed, phase := .cleaned, manifest := [] }
  | .committed =>
    { fs := applyWithConsumed m.consumed m.fs m.manifest
      consumed := fun _ => true
      phase := .cleaned
      manifest := [] }
  | .cleaned => m

/-- **Redo Journal Crash-Atomicity Theorem (with Destructive Staged-File Consumption)**:
    Under `DisjointKeys ops`, recovering from ANY reachable crash state (pre-commit, at-commit,
    mid-apply with consumed staged files, or post-cleanup) yields EITHER exact `init` OR
    exact `applyOps init ops`. -/
theorem redo_crash_atomicity {init : FsState} {ops : List Op}
    (hdisj : DisjointKeys ops) {m : RedoMachine} (hreach : RedoReachable init ops m) :
    (redoRecover m).fs = init ∨ (redoRecover m).fs = applyOps init ops := by
  cases hreach with
  | start => left; rfl
  | commit =>
    right
    unfold redoRecover
    dsimp only
    have h0 := @applyWithConsumed_eq_applyOps_of_disjoint init [] ops hdisj
    exact h0
  | partialApply pref suff hsplit =>
    right
    unfold redoRecover
    dsimp only
    rw [← hsplit]
    rw [← hsplit] at hdisj
    exact applyWithConsumed_eq_applyOps_of_disjoint hdisj
  | finish => right; rfl

/-- **Redo Recovery Multi-Crash Idempotence (Destructive Staged-File Consumption)**:
    Suppose a committed transaction crashes after applying `pref1`, recovery restarts and
    destructively consumes another prefix `pref2` of the remaining suffix (`pref1 ++ pref2 ++ suff2 = ops`),
    and crashes AGAIN before cleanup. Resuming `redoRecover` from that doubly-crashed destructive
    state (`consumed = inPrefix (pref1 ++ pref2)`) STILL produces exact `applyOps init ops`. -/
theorem redo_recovery_crash_idempotent {init : FsState} {ops pref1 pref2 suff2 : List Op}
    (hdisj : DisjointKeys ops)
    (hsplit : pref1 ++ pref2 ++ suff2 = ops) :
    let midFs := applyOps (applyOps init pref1) pref2
    let midConsumed := inPrefix (pref1 ++ pref2)
    (redoRecover { fs := midFs, consumed := midConsumed, phase := .committed, manifest := ops }).fs =
      applyOps init ops := by
  dsimp only [redoRecover]
  rw [← applyOps_append]
  rw [← hsplit]
  rw [← hsplit] at hdisj
  exact applyWithConsumed_eq_applyOps_of_disjoint hdisj

/-!
## Part 2: Multi-Unit Operation Undo Journal (`journal_operation.rs`)
-/

def captureUndo (st : FsState) (ops : List Op) : List Op :=
  ops.map (fun op => (op.1, st op.1))

theorem captureUndo_restores {st : FsState} {ops : List Op} (hdisj : DisjointKeys ops) :
    applyOps (applyOps st ops) (captureUndo st ops) = st := by
  induction ops generalizing st with
  | nil => rfl
  | cons op rest ih =>
    rcases hdisj with ⟨hfresh, hrest⟩
    simp only [captureUndo, List.map_cons, applyOps]
    have hcomm_restore : ∀ (l : List Op) (s : FsState),
        (∀ op' ∈ l, op'.1 ≠ op.1) →
        applyOps (applyOp s (op.1, st op.1)) l = applyOp (applyOps s l) (op.1, st op.1) := by
      intro l
      induction l with
      | nil => intro _ _; rfl
      | cons hd tl ihl =>
        intro s hne
        have hhd : hd.1 ≠ op.1 := hne hd (by simp)
        have htl : ∀ op' ∈ tl, op'.1 ≠ op.1 := fun op' h => hne op' (by simp [h])
        simp only [applyOps]
        have hswap : applyOp (applyOp s (op.1, st op.1)) hd =
            applyOp (applyOp s hd) (op.1, st op.1) :=
          applyOp_comm (op1 := (op.1, st op.1)) (op2 := hd) (fun h => hhd h.symm)
        rw [hswap, ihl (applyOp s hd) htl]
    have hfresh_undo : ∀ op' ∈ captureUndo (applyOp st op) rest, op'.1 ≠ op.1 := by
      intro op' hop'
      simp only [captureUndo, List.mem_map] at hop'
      obtain ⟨orig, horig, rfl⟩ := hop'
      exact hfresh orig horig
    have hundo_eq : captureUndo st rest = captureUndo (applyOp st op) rest := by
      unfold captureUndo
      apply List.map_congr_left
      intro orig horig
      have hne : orig.1 ≠ op.1 := hfresh orig horig
      simp [applyOp, hne]
    change applyOps (applyOp (applyOps (applyOp st op) rest) (op.1, st op.1)) (captureUndo st rest) = st
    rw [hundo_eq, hcomm_restore _ _ hfresh_undo, ih hrest]
    funext k
    unfold applyOp
    by_cases hk : k = op.1
    · subst hk; simp
    · simp [hk]

def rollbackStack (st : FsState) : List (List Op) → FsState
  | [] => st
  | undo :: rest => rollbackStack (applyOps st undo) rest

theorem rollbackStack_append (st : FsState) (retired remaining : List (List Op)) :
    rollbackStack st (retired ++ remaining) = rollbackStack (rollbackStack st retired) remaining := by
  induction retired generalizing st with
  | nil => rfl
  | cons u us ih => exact ih (applyOps st u)

inductive OpExecution (init : FsState) : FsState → List (List Op) → Prop where
  | empty : OpExecution init init []
  | step {cur : FsState} {stack : List (List Op)} (ops : List Op)
      (hexec : OpExecution init cur stack)
      (hdisj : DisjointKeys ops) :
      OpExecution init (applyOps cur ops) (captureUndo cur ops :: stack)

/-- **Multi-Unit Operation Undo Atomicity Theorem**:
    Replaying the undo stack newest-first restores the EXACT pre-operation state `init`. -/
theorem undo_operation_restores_init {init cur : FsState} {stack : List (List Op)}
    (hexec : OpExecution init cur stack) :
    rollbackStack cur stack = init := by
  induction hexec with
  | empty => rfl
  | @step cur stack ops _ hdisj ih =>
    simp only [rollbackStack]
    rw [captureUndo_restores hdisj]
    exact ih

theorem captureUndo_disjoint {st : FsState} {ops : List Op} (hdisj : DisjointKeys ops) :
    DisjointKeys (captureUndo st ops) := by
  induction ops with
  | nil => trivial
  | cons op rest ih =>
    rcases hdisj with ⟨hfresh, hrest⟩
    refine ⟨?_, ih hrest⟩
    intro u hu
    simp only [List.mem_map] at hu
    obtain ⟨orig, horig, rfl⟩ := hu
    exact hfresh orig horig

/-- **Mid-Rollback Crash & `.done` Retirement Theorem**:
    If recovery crashes after rolling back and retiring any prefix `retired` (renamed to `*.done`)
    of the undo stack `retired ++ remaining`, resuming rollback on the remaining unretired entries
    still restores the EXACT pre-operation state `init`. -/
theorem undo_crash_recovery_idempotent {init cur : FsState} {retired remaining : List (List Op)}
    (hexec : OpExecution init cur (retired ++ remaining)) :
    rollbackStack (rollbackStack cur retired) remaining = init := by
  rw [← rollbackStack_append]
  exact undo_operation_restores_init hexec

/-- **Intra-Entry Undo Crash Recovery Theorem (Destructive Consumption Before `.done`)**:
    Even if a crash occurs *midway through rolling back a single undo entry* `u = pref ++ suff`
    (after destructively renaming staged backup files in `pref` back to their targets, BEFORE
    retiring `u` to `.done`), restarting `applyWithConsumed (inPrefix pref)` on `u` and continuing
    through the remaining undo stack restores the EXACT pre-operation state `init`. -/
theorem undo_intra_entry_crash_idempotent
    {init prev : FsState} {ops pref suff : List Op} {rest : List (List Op)}
    (hexec : OpExecution init prev rest)
    (hdisj : DisjointKeys ops)
    (hsplit : pref ++ suff = captureUndo prev ops) :
    let cur := applyOps prev ops
    let partialFs := applyOps cur pref
    let resumedEntry := applyWithConsumed (inPrefix pref) partialFs (captureUndo prev ops)
    rollbackStack resumedEntry rest = init := by
  dsimp only
  have hdisj_u : DisjointKeys (captureUndo prev ops) := captureUndo_disjoint hdisj
  have hstep : applyWithConsumed (inPrefix pref) (applyOps (applyOps prev ops) pref) (captureUndo prev ops) =
      applyOps (applyOps prev ops) (captureUndo prev ops) := by
    rw [← hsplit]
    rw [← hsplit] at hdisj_u
    exact applyWithConsumed_eq_applyOps_of_disjoint hdisj_u
  rw [hstep, captureUndo_restores hdisj]
  exact undo_operation_restores_init hexec

end Ledger.Journal

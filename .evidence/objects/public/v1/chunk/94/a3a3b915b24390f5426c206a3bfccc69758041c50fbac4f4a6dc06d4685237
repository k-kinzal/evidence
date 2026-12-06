import Ledger.DAG

/-!
# Decentralized Synchronization, Strong Eventual Consistency, and Range Reconciliation

Formalizes:
1. Monotonic add-only replication (`sync`) of content-addressed stores:
   - Preserves `WellFormed`
   - Forms a join-semilattice (associative, commutative, idempotent)
   - Guarantees **Strong Eventual Consistency**: any two peers that absorb the same
     set of valid histories (in any order, with arbitrary duplicates/retries) converge
     to the exact same store and identical branch heads.
2. Prefix-tree range-fingerprint set reconciliation (`reconcile`):
   - Models `Client::fetch` / `Request::Range` in `crates/evidence-ledger/src/transport/mod.rs`
   - Proves completeness, soundness, and explicit step-budget termination (`reconcile_steps_le_nodes`).
-/

namespace Ledger.Sync

open Ledger.DAG

/-- Two content-addressed stores are compatible if they agree on every shared ID
    (enforced cryptographically by `ObjectId::of(bytes) == id`). -/
def Compatible (s1 s2 : Store) : Prop :=
  ∀ id r1 r2, s1 id = some r1 → s2 id = some r2 → r1 = r2

/-- Add-only monotonic merge of two stores (`s1 ⊔ s2`). -/
def sync (s1 s2 : Store) : Store :=
  fun id =>
    match s1 id with
    | some r => some r
    | none => s2 id

theorem sync_extends_left (s1 s2 : Store) : Extends s1 (sync s1 s2) := by
  intro id r h
  simp [sync, h]

theorem sync_extends_right {s1 s2 : Store} (hcompat : Compatible s1 s2) :
    Extends s2 (sync s1 s2) := by
  intro id r h2
  unfold sync
  cases h1 : s1 id with
  | none => exact h2
  | some r1 =>
    have heq := hcompat id r1 r h1 h2
    rw [heq]

/-- Merging two well-formed compatible stores yields a well-formed store. -/
theorem sync_well_formed {s1 s2 : Store}
    (hwf1 : WellFormed s1) (hwf2 : WellFormed s2) (hcompat : Compatible s1 s2) :
    WellFormed (sync s1 s2) := by
  intro id r h p hp
  unfold sync at h
  cases h1 : s1 id with
  | some r1 =>
    rw [h1] at h
    injection h with eq
    subst eq
    obtain ⟨pr, hsp, hst, hlt⟩ := hwf1 id r1 h1 p hp
    exact ⟨pr, sync_extends_left s1 s2 p pr hsp, hst, hlt⟩
  | none =>
    rw [h1] at h
    obtain ⟨pr, hsp, hst, hlt⟩ := hwf2 id r h p hp
    exact ⟨pr, sync_extends_right hcompat p pr hsp, hst, hlt⟩

/-- Idempotence: `s ⊔ s = s`. -/
theorem sync_idem (s : Store) : sync s s = s := by
  funext id
  unfold sync
  cases s id <;> rfl

/-- Commutativity: compatible stores synchronize to the exact same state regardless of direction. -/
theorem sync_comm {s1 s2 : Store} (hcompat : Compatible s1 s2) :
    sync s1 s2 = sync s2 s1 := by
  funext id
  unfold sync
  cases h1 : s1 id <;> cases h2 : s2 id
  · rfl
  · rfl
  · rfl
  · rename_i r1 r2
    exact congrArg some (hcompat id r1 r2 h1 h2)

/-- Associativity: `(s1 ⊔ s2) ⊔ s3 = s1 ⊔ (s2 ⊔ s3)`. -/
theorem sync_assoc (s1 s2 s3 : Store) :
    sync (sync s1 s2) s3 = sync s1 (sync s2 s3) := by
  funext id
  unfold sync
  cases s1 id <;> cases s2 id <;> rfl

/-- **Strong Eventual Consistency (SEC)**: If two peers synchronize the same pair of
    compatible histories in opposite orders (or with repeated retries), they reach
    identical stores and therefore identical `IsHead` sets on every branch line. -/
theorem sync_converges_heads {s1 s2 : Store} (hcompat : Compatible s1 s2)
    (line : String) (visible : Nat → Prop) (h : Nat) :
    IsHead (sync s1 s2) line visible h ↔ IsHead (sync s2 s1) line visible h := by
  rw [sync_comm hcompat]

/-!
## Full Ledger State Synchronization (`records` + `BranchManifest`s)
-/

abbrev ManifestStore := Nat → Option BranchManifest

structure LedgerState where
  records : Store
  manifests : ManifestStore

def CompatibleManifests (m1 m2 : ManifestStore) : Prop :=
  ∀ id a b, m1 id = some a → m2 id = some b → a = b

def CompatibleLedger (l1 l2 : LedgerState) : Prop :=
  Compatible l1.records l2.records ∧ CompatibleManifests l1.manifests l2.manifests

/-- Global arrival-order-invariant well-formedness for `(records, manifests)`:
    every record parent is valid and every branch manifest seed is causally closed in `records`. -/
def WellFormedLedger (l : LedgerState) : Prop :=
  WellFormed l.records ∧ ∀ id m, l.manifests id = some m → ManifestClosed l.records m

def syncManifests (m1 m2 : ManifestStore) : ManifestStore :=
  fun id =>
    match m1 id with
    | some m => some m
    | none => m2 id

def syncLedger (l1 l2 : LedgerState) : LedgerState :=
  { records := sync l1.records l2.records
    manifests := syncManifests l1.manifests l2.manifests }

/-- **Global Arrival-Order-Invariant Sync Theorem (Records + BranchManifests)**:
    Merging two compatible `WellFormedLedger` states ALWAYS preserves global `WellFormedLedger`
    (no manifest seed can ever become invalid as new records arrive). -/
theorem syncLedger_well_formed {l1 l2 : LedgerState}
    (hwf1 : WellFormedLedger l1) (hwf2 : WellFormedLedger l2)
    (hcompat : CompatibleLedger l1 l2) :
    WellFormedLedger (syncLedger l1 l2) := by
  refine ⟨sync_well_formed hwf1.1 hwf2.1 hcompat.1, ?_⟩
  intro id m hm
  unfold syncLedger syncManifests at hm
  dsimp only at hm
  cases h1 : l1.manifests id with
  | some m1 =>
    rw [h1] at hm
    injection hm with eq
    subst eq
    exact extends_preserves_manifest_closed (sync_extends_left l1.records l2.records)
      (hwf1.2 id m1 h1)
  | none =>
    rw [h1] at hm
    exact extends_preserves_manifest_closed (sync_extends_right hcompat.1)
      (hwf2.2 id m hm)

theorem syncLedger_idem (l : LedgerState) : syncLedger l l = l := by
  cases l with
  | mk r m =>
    unfold syncLedger
    congr 1
    · exact sync_idem r
    · funext id; unfold syncManifests; dsimp only; cases m id <;> rfl

theorem syncLedger_comm {l1 l2 : LedgerState} (hcompat : CompatibleLedger l1 l2) :
    syncLedger l1 l2 = syncLedger l2 l1 := by
  cases l1 with
  | mk r1 m1 =>
    cases l2 with
    | mk r2 m2 =>
      unfold syncLedger
      congr 1
      · exact sync_comm hcompat.1
      · funext id
        unfold syncManifests
        dsimp only
        cases h1 : m1 id <;> cases h2 : m2 id
        · rfl
        · rfl
        · rfl
        · rename_i a b
          exact congrArg some (hcompat.2 id a b h1 h2)

theorem syncLedger_assoc (l1 l2 l3 : LedgerState) :
    syncLedger (syncLedger l1 l2) l3 = syncLedger l1 (syncLedger l2 l3) := by
  cases l1 with
  | mk r1 m1 =>
    cases l2 with
    | mk r2 m2 =>
      cases l3 with
      | mk r3 m3 =>
        unfold syncLedger
        congr 1
        · exact sync_assoc r1 r2 r3
        · funext id; unfold syncManifests; dsimp only; cases m1 id <;> cases m2 id <;> rfl

/-!
## Range-Based Set Reconciliation (Radix-K Prefix Descent with Leaf Cap & Step Count)
-/

section RangeReconciliation

variable {α : Type} {FP : Type} [DecidableEq FP]

/-- Abstract prefix-partitioned range tree of buckets. -/
inductive PrefixTree (α : Type) where
  | leaf (bucket : α → Bool)
  | branch (bucket : α → Bool) (children : List (PrefixTree α))

/-- Total nodes in a prefix tree (upper bound on range RPCs). -/
def nodeCount : PrefixTree α → Nat
  | .leaf _ => 1
  | .branch _ cs => 1 + nodeCountList cs
where
  nodeCountList : List (PrefixTree α) → Nat
    | [] => 0
    | c :: rest => nodeCount c + nodeCountList rest

/-- Well-partitioned tree: at every branch, a member belongs to the node's bucket
    iff it belongs to at least one child bucket. -/
def Partitioned : PrefixTree α → Prop
  | .leaf _ => True
  | .branch b cs =>
    (∀ x, b x = true ↔ ∃ c ∈ cs, (match c with | .leaf cb => cb x | .branch cb _ => cb x) = true) ∧
    ∀ c ∈ cs, Partitioned c

def bucketOf : PrefixTree α → (α → Bool)
  | .leaf b => b
  | .branch b _ => b

/-- Reconciliation with `leafCap`: stops early on fingerprint match OR when `r.length ≤ leafCap`
    (matching `LEAF = 64` in `transport/mod.rs`), returning `(recovered_ids, steps_used)`. -/
def reconcile (fp : List α → FP) (leafCap : Nat) (localSet remoteSet : List α)
    : PrefixTree α → List α × Nat
  | .leaf b =>
    let l := localSet.filter b
    let r := remoteSet.filter b
    if fp l = fp r then (l, 1) else (r, 1)
  | .branch b cs =>
    let l := localSet.filter b
    let r := remoteSet.filter b
    if fp l = fp r then
      (l, 1)
    else if r.length ≤ leafCap then
      (r, 1)
    else
      let (ids, subSteps) := reconcileList fp leafCap localSet remoteSet cs
      (ids, 1 + subSteps)
where
  reconcileList (fp : List α → FP) (leafCap : Nat) (localSet remoteSet : List α)
      : List (PrefixTree α) → List α × Nat
    | [] => ([], 0)
    | c :: rest =>
      let (ids1, s1) := reconcile fp leafCap localSet remoteSet c
      let (ids2, s2) := reconcileList fp leafCap localSet remoteSet rest
      (ids1 ++ ids2, s1 + s2)

/-- **Soundness & Completeness of Range Reconciliation (with `leafCap`)**:
    Whenever `fp` is injective (collision-free) and `tree` is a valid partition,
    an element `x` is recovered if and only if `x ∈ remoteSet ∧ bucketOf tree x = true`. -/
theorem reconcile_mem_iff
    (fp : List α → FP) (leafCap : Nat)
    (hinj : ∀ xs ys, fp xs = fp ys → xs = ys)
    (localSet remoteSet : List α)
    (tree : PrefixTree α)
    (hpart : Partitioned tree) :
    ∀ x, x ∈ (reconcile fp leafCap localSet remoteSet tree).1 ↔
      x ∈ remoteSet ∧ bucketOf tree x = true := by
  match tree with
  | .leaf b =>
    intro x
    unfold reconcile bucketOf
    by_cases hfp : fp (localSet.filter b) = fp (remoteSet.filter b)
    · have heq := hinj _ _ hfp
      simp [heq]
    · simp [hfp]
  | .branch b cs =>
    intro x
    unfold Partitioned at hpart
    rcases hpart with ⟨hcover, hcs⟩
    unfold reconcile bucketOf
    by_cases hfp : fp (localSet.filter b) = fp (remoteSet.filter b)
    · have heq := hinj _ _ hfp
      simp [heq]
    · by_cases hleaf : (remoteSet.filter b).length ≤ leafCap
      · simp [hfp, hleaf]
      · simp only [hfp, hleaf, ↓reduceIte]
        have hlist : ∀ (l : List (PrefixTree α)),
            (∀ c ∈ l, x ∈ (reconcile fp leafCap localSet remoteSet c).1 ↔
              x ∈ remoteSet ∧ bucketOf c x = true) →
            (x ∈ (reconcile.reconcileList fp leafCap localSet remoteSet l).1 ↔
            ∃ c ∈ l, x ∈ remoteSet ∧ bucketOf c x = true) := by
          intro l hl
          induction l with
          | nil => simp [reconcile.reconcileList]
          | cons c rest ih =>
            simp only [reconcile.reconcileList, List.mem_append, List.mem_cons]
            have hc := hl c (by simp)
            have hrest := ih (fun c' hc' => hl c' (by simp [hc']))
            constructor
            · rintro (h1 | h2)
              · exact ⟨c, Or.inl rfl, hc.mp h1⟩
              · obtain ⟨c', hmem, hres⟩ := hrest.mp h2
                exact ⟨c', Or.inr hmem, hres⟩
            · rintro ⟨c', rfl | hmem, hres⟩
              · exact Or.inl (hc.mpr hres)
              · exact Or.inr (hrest.mpr ⟨c', hmem, hres⟩)
        have hcs_ih : ∀ c ∈ cs,
            x ∈ (reconcile fp leafCap localSet remoteSet c).1 ↔
              x ∈ remoteSet ∧ bucketOf c x = true := by
          intro c hc
          exact reconcile_mem_iff fp leafCap hinj localSet remoteSet c (hcs c hc) x
        rw [hlist cs hcs_ih]
        constructor
        · rintro ⟨c, hc_mem, hx_rem, hcb⟩
          refine ⟨hx_rem, (hcover x).mpr ⟨c, hc_mem, ?_⟩⟩
          cases c <;> exact hcb
        · rintro ⟨hx_rem, hb⟩
          obtain ⟨c, hc_mem, hcb⟩ := (hcover x).mp hb
          refine ⟨c, hc_mem, hx_rem, ?_⟩
          cases c <;> exact hcb

/-- **Bounded Step Termination Theorem**:
    The number of range RPCs executed by `reconcile` never exceeds `nodeCount tree`,
    and when fingerprints match at the root it finishes in exactly 1 step. -/
theorem reconcile_steps_le_nodes
    (fp : List α → FP) (leafCap : Nat) (localSet remoteSet : List α)
    (tree : PrefixTree α) :
    (reconcile fp leafCap localSet remoteSet tree).2 ≤ nodeCount tree := by
  match tree with
  | .leaf b =>
    unfold reconcile nodeCount
    dsimp only
    by_cases hfp : fp (localSet.filter b) = fp (remoteSet.filter b) <;> simp [hfp]
  | .branch b cs =>
    unfold reconcile nodeCount
    dsimp only
    by_cases hfp : fp (localSet.filter b) = fp (remoteSet.filter b)
    · simp [hfp]
    · by_cases hleaf : (remoteSet.filter b).length ≤ leafCap
      · simp [hfp, hleaf]
      · simp only [hfp, hleaf, ↓reduceIte]
        have hlist : ∀ (l : List (PrefixTree α)),
            (∀ c ∈ l, (reconcile fp leafCap localSet remoteSet c).2 ≤ nodeCount c) →
            (reconcile.reconcileList fp leafCap localSet remoteSet l).2 ≤ nodeCount.nodeCountList l := by
          intro l hl
          induction l with
          | nil => exact Nat.le_refl 0
          | cons c rest ih =>
            simp only [reconcile.reconcileList, nodeCount.nodeCountList]
            exact Nat.add_le_add (hl c (by simp)) (ih (fun c' hc' => hl c' (by simp [hc'])))
        have hcs_ih : ∀ c ∈ cs, (reconcile fp leafCap localSet remoteSet c).2 ≤ nodeCount c := by
          intro c _
          exact reconcile_steps_le_nodes fp leafCap localSet remoteSet c
        exact Nat.add_le_add_left (hlist cs hcs_ih) 1

end RangeReconciliation

/-!
## Adversarial Client-Side Range Reconciliation State Machine (`transport/reconcile.rs`)

Models `RangeReconciler` facing an arbitrary (potentially Byzantine) remote server oracle:
- Enforces hard cardinality cap (`hardRecordCap`) and hard step ceiling (`hardStepCap`) so
  an adversarial server claiming `count = usize::MAX` cannot defeat step limits.
- Enforces parent-child cardinality conservation (`batch.sum ≤ batch.expected` at every step,
  and `batch.sum = batch.expected` when all 16 children complete).
- Proves unconditional bounded termination (`steps ≤ hardStepCap`) against ANY oracle.
-/

section AdversarialReconciliation

structure AdvBatch where
  expected : Nat
  remaining : Nat
  sum : Nat
  deriving DecidableEq, Repr

structure AdvRangeReply where
  count : Nat
  matchedLocal : Bool
  isLeaf : Bool
  leafValid : Bool
  deriving DecidableEq, Repr

/-- Pending range frame: `(prefixLen, parentBatchIdx)`. -/
structure AdvFrame where
  prefixLen : Nat
  parentBatch : Option Nat
  deriving DecidableEq, Repr

structure AdvReconciler where
  stack : List AdvFrame
  batches : List AdvBatch
  steps : Nat
  maxSteps : Nat
  baseSteps : Nat
  hardRecordCap : Nat
  hardStepCap : Nat
  leafCap : Nat
  deriving DecidableEq, Repr

def updateBatch (batches : List AdvBatch) (idx : Nat) (count : Nat) : Option (List AdvBatch) :=
  match batches, idx with
  | [], _ => none
  | b :: rest, 0 =>
    let newSum := b.sum + count
    if newSum > b.expected || b.remaining == 0 then
      none
    else
      let newRem := b.remaining - 1
      if newRem == 0 && newSum != b.expected then
        none
      else
        some ({ expected := b.expected, remaining := newRem, sum := newSum } :: rest)
  | b :: rest, n + 1 =>
    match updateBatch rest n count with
    | none => none
    | some rest' => some (b :: rest')

/-- Exact 1-to-1 model of `RangeReconciler::step` in `crates/evidence-ledger/src/transport/reconcile.rs`. -/
def advStep (st : AdvReconciler) (reply : AdvRangeReply) : Except Unit AdvReconciler :=
  match st.stack with
  | [] => .error ()
  | frame :: restStack =>
    let nextSteps := st.steps + 1
    if nextSteps > st.maxSteps then
      .error ()
    else
      let rootCheck : Except Unit Nat :=
        if frame.prefixLen == 0 then
          if reply.count > st.hardRecordCap then
            .error ()
          else
            .ok (Nat.min (Nat.max st.baseSteps (reply.count * 2)) st.hardStepCap)
        else
          .ok st.maxSteps
      match rootCheck with
      | .error () => .error ()
      | .ok nextMaxSteps =>
        let batchesCheck : Option (List AdvBatch) :=
          match frame.parentBatch with
          | none => some st.batches
          | some idx => updateBatch st.batches idx reply.count
        match batchesCheck with
        | none => .error ()
        | some nextBatches =>
          if reply.matchedLocal then
            .ok { st with stack := restStack, batches := nextBatches, steps := nextSteps, maxSteps := nextMaxSteps }
          else if reply.isLeaf then
            if reply.count > st.leafCap || !reply.leafValid then
              .error ()
            else
              .ok { st with stack := restStack, batches := nextBatches, steps := nextSteps, maxSteps := nextMaxSteps }
          else
            if frame.prefixLen ≥ 64 || reply.count ≤ st.leafCap then
              .error ()
            else
              let batchIdx := nextBatches.length
              let newBatch : AdvBatch := { expected := reply.count, remaining := 16, sum := 0 }
              let children : List AdvFrame := List.replicate 16 { prefixLen := frame.prefixLen + 1, parentBatch := some batchIdx }
              .ok { st with
                    stack := children ++ restStack
                    batches := nextBatches ++ [newBatch]
                    steps := nextSteps
                    maxSteps := nextMaxSteps }

/-- All batches satisfy parent-child cardinality conservation (`sum ≤ expected`, and `sum = expected` when done). -/
def BatchesBalanced (bs : List AdvBatch) : Prop :=
  ∀ b ∈ bs, b.sum ≤ b.expected ∧ (b.remaining = 0 → b.sum = b.expected)

theorem updateBatch_preserves_balanced {bs bs' : List AdvBatch} {idx count : Nat}
    (hbal : BatchesBalanced bs) (hup : updateBatch bs idx count = some bs') :
    BatchesBalanced bs' := by
  induction bs generalizing bs' idx with
  | nil => cases hup
  | cons b rest ih =>
    cases idx with
    | zero =>
      unfold updateBatch at hup
      dsimp only at hup
      split at hup
      · cases hup
      · rename_i hcond1
        split at hup
        · cases hup
        · rename_i hcond2
          injection hup with eq
          subst eq
          simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at hcond1
          simp only [Bool.and_eq_true, beq_iff_eq, bne_iff_ne, not_and] at hcond2
          intro x hx
          simp only [List.mem_cons] at hx
          rcases hx with rfl | hmem
          · dsimp only
            exact ⟨by omega, fun hrem => Classical.byContradiction (hcond2 hrem)⟩
          · exact hbal x (List.mem_cons_of_mem b hmem)
    | succ n =>
      unfold updateBatch at hup
      cases hrec : updateBatch rest n count with
      | none => rw [hrec] at hup; cases hup
      | some rest' =>
        rw [hrec] at hup
        injection hup with eq
        subst eq
        have hbal_rest : BatchesBalanced rest := fun x hx => hbal x (List.mem_cons_of_mem b hx)
        have hbal' := ih hbal_rest hrec
        intro x hx
        simp only [List.mem_cons] at hx
        rcases hx with rfl | hmem
        · exact hbal x (List.mem_cons_self ..)
        · exact hbal' x hmem

/-- **Adversarial Step Invariant Theorem**:
    Every accepted `advStep` increments `steps` by 1, keeps `steps ≤ maxSteps ≤ hardStepCap`,
    and preserves `BatchesBalanced` across all split batches (no adversarial server can inflate
    step limits beyond `hardStepCap` or violate parent-child count conservation). -/
theorem advStep_preserves_invariants {st st' : AdvReconciler} {reply : AdvRangeReply}
    (hmax : st.maxSteps ≤ st.hardStepCap)
    (hbal : BatchesBalanced st.batches)
    (hok : advStep st reply = .ok st') :
    st'.steps = st.steps + 1 ∧
    st'.steps ≤ st.hardStepCap ∧
    st'.maxSteps ≤ st.hardStepCap ∧
    st'.hardStepCap = st.hardStepCap ∧
    BatchesBalanced st'.batches := by
  unfold advStep at hok
  cases hstack : st.stack with
  | nil => rw [hstack] at hok; cases hok
  | cons frame restStack =>
    rw [hstack] at hok
    dsimp only at hok
    by_cases hlim : st.steps + 1 > st.maxSteps
    · simp only [hlim, ↓reduceIte] at hok; cases hok
    · simp only [hlim, ↓reduceIte] at hok
      have hroot : ∀ nextMax,
          (if frame.prefixLen == 0 then
            if reply.count > st.hardRecordCap then Except.error ()
            else Except.ok (Nat.min (Nat.max st.baseSteps (reply.count * 2)) st.hardStepCap)
          else Except.ok st.maxSteps) = .ok nextMax →
          nextMax ≤ st.hardStepCap := by
        intro nextMax hr
        split at hr
        · split at hr
          · cases hr
          · injection hr with eq; subst eq; exact Nat.min_le_right _ _
        · injection hr with eq; subst eq; exact hmax
      cases hrc : (if frame.prefixLen == 0 then
            if reply.count > st.hardRecordCap then Except.error ()
            else Except.ok (Nat.min (Nat.max st.baseSteps (reply.count * 2)) st.hardStepCap)
          else Except.ok st.maxSteps) with
      | error _ => rw [hrc] at hok; cases hok
      | ok nextMax =>
        rw [hrc] at hok
        have hnextMax_le : nextMax ≤ st.hardStepCap := hroot nextMax hrc
        have hbc_bal : ∀ nextBatches,
            (match frame.parentBatch with
             | none => some st.batches
             | some idx => updateBatch st.batches idx reply.count) = some nextBatches →
            BatchesBalanced nextBatches := by
          intro nb hnb
          cases hpb : frame.parentBatch with
          | none => rw [hpb] at hnb; injection hnb with eq; subst eq; exact hbal
          | some idx => rw [hpb] at hnb; exact updateBatch_preserves_balanced hbal hnb
        cases hbc : (match frame.parentBatch with
            | none => some st.batches
            | some idx => updateBatch st.batches idx reply.count) with
        | none => rw [hbc] at hok; cases hok
        | some nextBatches =>
          rw [hbc] at hok
          have hnb_bal := hbc_bal nextBatches hbc
          cases hmatch : reply.matchedLocal with
          | true =>
            simp only [hmatch, ↓reduceIte] at hok
            injection hok with eq; subst eq
            dsimp only
            exact ⟨rfl, by omega, hnextMax_le, rfl, hnb_bal⟩
          | false =>
            simp only [hmatch, Bool.false_eq_true, ↓reduceIte] at hok
            cases hleaf : reply.isLeaf with
            | true =>
              simp only [hleaf, ↓reduceIte] at hok
              split at hok
              · cases hok
              · injection hok with eq; subst eq
                dsimp only
                exact ⟨rfl, by omega, hnextMax_le, rfl, hnb_bal⟩
            | false =>
              simp only [hleaf, Bool.false_eq_true, ↓reduceIte] at hok
              split at hok
              · cases hok
              · injection hok with eq; subst eq
                dsimp only
                refine ⟨rfl, by omega, hnextMax_le, rfl, ?_⟩
                intro b hb
                simp only [List.mem_append, List.mem_singleton] at hb
                rcases hb with h1 | rfl
                · exact hnb_bal b h1
                · dsimp only
                  exact ⟨Nat.zero_le _, fun h => by omega⟩

/-- Outcome of driving `advStep` against an adversarial oracle with an external fuel budget.
    Distinguishing `.outOfFuel` from `.rejected` lets us prove that the protocol's own
    `hardStepCap` guarantees unconditional termination without ever exhausting `fuel`. -/
inductive AdvOutcome where
  | ok (st : AdvReconciler)
  | rejected
  | outOfFuel
  deriving Repr

/-- Drives `advStep` against an arbitrary adversarial oracle for up to `fuel` iterations. -/
def runAdvReconcile (oracle : Nat → AdvRangeReply) : Nat → AdvReconciler → AdvOutcome
  | 0, st => if st.stack.isEmpty then .ok st else .outOfFuel
  | fuel + 1, st =>
    if st.stack.isEmpty then
      .ok st
    else
      match advStep st (oracle st.steps) with
      | .error () => .rejected
      | .ok st' => runAdvReconcile oracle fuel st'

/-- **Unconditional Fuel-Sufficiency Lemma**:
    Whenever `st.hardStepCap - st.steps + 1 ≤ fuel`, the protocol's own `hardStepCap`
    enforces termination (either `.ok` or `.rejected`) and NEVER hits the artificial
    `.outOfFuel` branch, for ANY adversarial oracle. -/
theorem adv_reconcile_never_out_of_fuel
    (oracle : Nat → AdvRangeReply) :
    ∀ (fuel : Nat) (st : AdvReconciler),
      st.steps ≤ st.hardStepCap →
      st.maxSteps ≤ st.hardStepCap →
      BatchesBalanced st.batches →
      st.hardStepCap - st.steps + 1 ≤ fuel →
      runAdvReconcile oracle fuel st ≠ .outOfFuel := by
  intro fuel
  induction fuel with
  | zero =>
    intro st _ _ _ hfuel
    omega
  | succ f ih =>
    intro st hsteps hmax hbal hfuel
    unfold runAdvReconcile
    cases hst : st.stack with
    | nil =>
      simp only [List.isEmpty_nil, ↓reduceIte]
      intro h; cases h
    | cons _ _ =>
      simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte]
      cases hstep : advStep st (oracle st.steps) with
      | error _ =>
        intro h; cases h
      | ok mid =>
        have hinv := advStep_preserves_invariants hmax hbal hstep
        rcases hinv with ⟨hinc, hsteps_mid, hmax_mid, hcap_mid, hbal_mid⟩
        exact ih mid (hcap_mid ▸ hsteps_mid) (hcap_mid ▸ hmax_mid) hbal_mid (by omega)

/-- **Unconditional Adversarial Termination & Soundness Theorem**:
    For ANY adversarial server oracle `oracle` and any valid initial state `st`,
    running with `fuel = st.hardStepCap - st.steps + 1` NEVER exhausts fuel:
    it unconditionally terminates in either `.rejected` (protocol violation detected)
    or `.ok st'` satisfying `st'.stack = []`, `st'.steps ≤ st.hardStepCap`, and
    `BatchesBalanced st'.batches`. -/
theorem adv_reconcile_terminates_bounded
    (oracle : Nat → AdvRangeReply) :
    ∀ (fuel : Nat) (st : AdvReconciler),
      st.steps ≤ st.hardStepCap →
      st.maxSteps ≤ st.hardStepCap →
      BatchesBalanced st.batches →
      st.hardStepCap - st.steps + 1 ≤ fuel →
      (runAdvReconcile oracle fuel st = .rejected) ∨
      (∃ st', runAdvReconcile oracle fuel st = .ok st' ∧
        st'.stack = [] ∧ st'.steps ≤ st.hardStepCap ∧ BatchesBalanced st'.batches) := by
  intro fuel
  induction fuel with
  | zero =>
    intro st _ _ _ hfuel
    omega
  | succ f ih =>
    intro st hsteps hmax hbal hfuel
    unfold runAdvReconcile
    cases hst : st.stack with
    | nil =>
      simp only [List.isEmpty_nil, ↓reduceIte]
      exact Or.inr ⟨st, rfl, hst, hsteps, hbal⟩
    | cons _ _ =>
      simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte]
      cases hstep : advStep st (oracle st.steps) with
      | error _ =>
        exact Or.inl rfl
      | ok mid =>
        have hinv := advStep_preserves_invariants hmax hbal hstep
        rcases hinv with ⟨hinc, hsteps_mid, hmax_mid, hcap_mid, hbal_mid⟩
        have hres := ih mid (hcap_mid ▸ hsteps_mid) (hcap_mid ▸ hmax_mid) hbal_mid (by omega)
        rcases hres with hrej | ⟨st', hok, hstack, hst_le, hst_bal⟩
        · exact Or.inl hrej
        · exact Or.inr ⟨st', hok, hstack, hcap_mid ▸ hst_le, hst_bal⟩

end AdversarialReconciliation

end Ledger.Sync

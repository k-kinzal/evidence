import EvidenceCore.Examples

/-!
# Observations that must be distinguished

Each pair has the same incomplete view and two different required answers.
A decision using only that view fails on at least one member of the pair.
This claim is about the test inputs and model, independently of Rust.
-/
namespace EvidenceCore.Witnesses
open Examples

-- span:separation
theorem separates {X Y : Type} (x y : X) (a b : Y)
    (same : x = y) (different : a ≠ b) (f : X → Y) :
    f x ≠ a ∨ f y ≠ b := by
  by_cases h : f x = a
  · exact Or.inr fun k => different (h.symm.trans ((congrArg f same).trans k))
  · exact Or.inl h
-- /span:separation

-- span:adopted
def view (s : Production.State) (latestRun : Recipe) :=
  (s.version.declaration, s.version.adopted.map Production.Adoption.snapshot, latestRun)

def edited := scenario .x .a .edit
def restored := scenario .x .a .revert

theorem adopted_pair (f : Production.Definition × Option Snapshot × Recipe → Verdict) :
    f (view edited .a) ≠ rerun edited ∨ f (view restored .a) ≠ rerun restored :=
  separates _ _ _ _ rfl (by decide) f

theorem adopted_examples :
    ⟨"history","X","A","edit","A/reproduced"⟩ ∈ histories ∧
    ⟨"history","X","A","revert","X/non_reproducible"⟩ ∈ histories := by decide
-- /span:adopted

-- span:typed
theorem typed_pair (f : Snapshot × Nat → Verdict) :
    f (emptyTree, emptyTree.digest) ≠ compareOutput emptyTree emptyTree ∨
    f (emptyTree, (file 2).digest) ≠ compareOutput emptyTree (file 2) :=
  separates _ _ _ _ rfl (by decide) f

theorem typed_examples :
    ⟨"identity","tree","tree","-","reproduced"⟩ ∈ identities ∧
    ⟨"identity","tree","blob","-","mismatch"⟩ ∈ identities := by decide
-- /span:typed

-- span:cited
def pairedOnly (slots : List (Option (Nat × Nat))) : Bool :=
  slots.all fun
    | none => true
    | some (old, now) => decide (old = now)

theorem cited_pair (f : Bool → Claims.State) :
    f (pairedOnly [some (5, 5), some (6, 6)]) ≠ citation 0 false false ∨
    f (pairedOnly [none, some (6, 6)]) ≠ citation 0 true true :=
  separates _ _ _ _ rfl (by decide) f

theorem cited_examples :
    ⟨"citation","0","keep","-","matched"⟩ ∈ citations ∧
    ⟨"citation","0","change-rebind","-","stale"⟩ ∈ citations := by decide
-- /span:cited

end EvidenceCore.Witnesses

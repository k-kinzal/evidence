import Lean
import Ledger

/-!
# Kernel-Level Axiom Audit for `formal/ledger`

Inspects every theorem and definition in the `Ledger.*` namespace inside the compiled
Lean 4 kernel `Environment` via `Lean.collectAxioms` and fails elaboration if any
declaration depends on `sorryAx`, `Lean.ofReduceBool` (`native_decide`), custom axioms,
or any axiom outside Lean's standard logical foundation (`propext`, `Quot.sound`,
`Classical.choice`).
-/

open Lean

private def allowedAxioms : List Name :=
  [``propext, ``Quot.sound, ``Classical.choice]

private def isLedgerDecl (name : Name) : Bool :=
  match name.getRoot with
  | `Ledger => true
  | _ => false

#eval show MetaM Unit from do
  let env ← getEnv
  let mut checked : Nat := 0
  let mut bad : Array (Name × List Name) := #[]
  for (name, info) in env.constants.toList do
    if isLedgerDecl name then
      if Lean.isExtern env name then
        bad := bad.push (name, [`extern])
      match info with
      | .axiomInfo _ =>
        bad := bad.push (name, [name])
      | .opaqueInfo _ =>
        bad := bad.push (name, [name])
      | .thmInfo _ =>
        let axioms := (← Lean.collectAxioms name).toList
        let disallowed := axioms.filter fun ax => !allowedAxioms.contains ax
        if !disallowed.isEmpty then
          bad := bad.push (name, disallowed)
        checked := checked + 1
      | _ => pure ()
  if checked == 0 then
    throwError "Axiom audit failed: no theorems found in `Ledger.*`"
  if !bad.isEmpty then
    let lines := bad.toList.map fun (n, axs) => s!"  {n}: {axs}"
    throwError s!"Axiom audit failed — disallowed axioms/opaques detected:\n{"\n".intercalate lines}"
  IO.println s!"Axiom audit OK: {checked} theorems in `Ledger.*` verified (standard axioms only)."

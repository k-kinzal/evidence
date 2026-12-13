import Lean
import EvidenceCore

/-!
# Core axiom audit

Check the compiled environment including dependencies reached through imported
proofs and executable definitions. Emit theorem names for the rule check.
-/
open Lean

-- span:audit
#eval show MetaM Unit from do
  let allowed := [``propext, ``Quot.sound, ``Classical.choice]
  let mut theorems : Array String := #[]
  let mut checked := 0
  for (name, info) in (← getEnv).constants.toList do
    unless name.getRoot == `EvidenceCore do continue
    if Lean.isExtern (← getEnv) name then
      throwError "External definition {name} in the Core model"
    match info with
    | .axiomInfo _ | .opaqueInfo _ =>
      throwError "Axiom or opaque declaration {name} in the Core model"
    | .thmInfo _ => theorems := theorems.push name.toString
    | .defnInfo _ => pure ()
    | _ => continue
    let unexpected := (← Lean.collectAxioms name).toList.filter (!allowed.contains ·)
    unless unexpected.isEmpty do
      throwError "Unapproved assumptions in {name} {unexpected}"
    checked := checked + 1
  if theorems.isEmpty then throwError "No EvidenceCore theorems were audited"
  for name in theorems.qsort (· < ·) do
    IO.println s!"theorem {name}"
  IO.println s!"Audited {checked} Core declarations including {theorems.size} theorems"
-- /span:audit

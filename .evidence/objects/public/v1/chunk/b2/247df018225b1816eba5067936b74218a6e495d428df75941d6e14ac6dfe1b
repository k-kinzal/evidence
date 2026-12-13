import EvidenceCore.Reproduction
import EvidenceCore.Freshness
import EvidenceCore.Planning
import EvidenceCore.Boundary

/-!
# Finite observations for the public API tests

The strings describe fixtures. Expected answers are computed by the domain
functions. The Rust adapter translates the fixtures to files and operations.
-/
namespace EvidenceCore.Examples
open Production

-- span:format
structure Row where
  group : String
  x : String
  y : String
  op : String
  expected : String
  deriving DecidableEq, Repr

def Row.line (r : Row) : String :=
  String.intercalate "\t" [r.group, r.x, r.y, r.op, r.expected]

def verdict : Verdict → String
  | .reproduced => "reproduced"
  | .mismatch => "mismatch"
  | .unavailable => "non_reproducible"

def file (digest : Nat) : Snapshot := ⟨.blob, digest⟩
def emptyTree : Snapshot := ⟨.tree, 2⟩
-- /span:format

-- span:history
/-- A and B share a command name. C changes only its name relative to A.
X acquires exactly A's bytes without declaring a reacquisition command. -/
inductive Recipe where
  | a | b | c | x
  deriving DecidableEq, Repr

def recipes : List Recipe := [.a, .b, .c, .x]

def Recipe.name : Recipe → String
  | .a => "A" | .b => "B" | .c => "C" | .x => "X"

def Recipe.definition (r : Recipe) : Definition :=
  let n := match r with | .a => 0 | .b => 1 | .c => 2 | .x => 3
  ⟨n, 0, ⟨if r = .c then 1 else 0, n, none,
    if r = .x then .acquisition false else .ordinary⟩⟩

def Recipe.candidate (r : Recipe) : Candidate :=
  let output := file (if r = .b then 1 else 0)
  ⟨⟨r.definition, [], none⟩, output, output, output, .plain, true, true, true, true⟩

def produced (r : Recipe) : State :=
  step { version := { declaration := r.definition, adopted := none } } (.run r.candidate)

inductive Operation where
  | edit | run | failure | revert
  deriving DecidableEq, Repr

def Operation.name : Operation → String
  | .edit => "edit" | .run => "run" | .failure => "failure" | .revert => "revert"

/-- The test has already adopted `target` and then `current`. Each further
operation either restores a saved version or starts by declaring `target`. -/
def scenario (target current : Recipe) (op : Operation) : State :=
  let prior := produced current
  let edited := step prior (.edit target.definition)
  match op with
  | .edit => edited
  | .run => step edited (.run target.candidate)
  | .failure => step edited (.run { target.candidate with succeeded := false })
  | .revert => step prior (.restore (produced target).version)

def rerun (s : State) : Verdict :=
  match s.execution with
  | none => .unavailable
  | some e => Reproduction.check s.version
      ⟨e.plan.definition, e.plan.inputs, e.plan.previous, true, some e.output⟩

def producer (s : State) : String :=
  match s.execution with
  | none => "-"
  | some e => ((recipes.find? (fun r => r.definition == e.plan.definition)).map
      Recipe.name).getD "-"

def history (first second : Recipe) (op : Operation) : Row :=
  let s := scenario first second op
  ⟨"history", first.name, second.name, op.name, producer s ++ "/" ++ verdict (rerun s)⟩

def histories := recipes.flatMap fun first => recipes.flatMap fun second =>
  [Operation.edit, .run, .failure, .revert].map (history first second)
-- /span:history

-- span:identity
def objects := [("tree", emptyTree), ("blob", file 2), ("other", file 3)]

def identities := objects.flatMap fun (start, x) => objects.map fun (finish, y) =>
  Row.mk "identity" start finish "-" (verdict (compareOutput x y))
-- /span:identity

-- span:citations
def stateName : Claims.State → String
  | .matched => "matched" | .stale => "stale" | .broken => "broken" | .suspect => "suspect"

def slot (n : Nat) : Claims.Citation := ⟨n, some n, false, .whole (file (5 + n))⟩
def review : Claims.Judgment := ⟨0, .whole (file 4), [slot 0, slot 1], []⟩

def citation (i : Nat) (edit rebind : Bool) : Claims.State :=
  let c := slot i
  let next := { c with target := if rebind then some 2 else c.target,
                       part := if edit then .whole (file 7) else c.part }
  Claims.evaluate (.saved review)
    ⟨0, some review.subject, (review.citations.set i next).map some, some []⟩

def citations := [0, 1].flatMap fun i =>
  [("keep", false, false), ("change", true, false), ("rebind", false, true),
   ("change-rebind", true, true)].map fun (label, edit, rebind) =>
    Row.mk "citation" (toString i) label "-" (stateName (citation i edit rebind))

def judgments : List Row :=
  let old : Claims.Judgment := { review with citations := [slot 0], selected := [0] }
  let r : Claims.Reading := ⟨0, some old.subject, [some (slot 0)], some [0]⟩
  let saved := Claims.Pin.saved old
  [("keep", saved, r), ("unpinned", .absent, r),
   ("edit", saved, { r with subject := some (.whole (file 5)) }),
   ("missing", saved, { r with citations := [none] }),
   ("add", saved, { r with selected := some [0,1] }),
   ("remove", saved, { r with selected := some [] }),
   ("add-edit", saved, { r with subject := some (.whole (file 5)), selected := some [0,1] })
  ].map fun (op, p, reading) =>
    Row.mk "judgment" op "-" "-" (stateName (Claims.evaluate p reading))
-- /span:citations

-- span:production
def candidates : List Row :=
  let command := Recipe.b.definition
  let d := { command with method.schema := some 0 }
  let changed := { d with method.schema := some 1 }
  let c := { Recipe.b.candidate with plan.definition := d }
  let previous := produced .a
  [("valid", d, c), ("schema", changed, c), ("ref", changed, c),
   ("definition", Recipe.a.definition, c), ("invalid", d, { c with valid := false }),
   ("verify", d, { c with verified := false }), ("execution", d, { c with succeeded := false }),
   ("replace", d, { c with stored := file 3 })].map fun (op, live, attempt) =>
    let after := play previous [.edit live, .run attempt]
    Row.mk "candidate" op "-" "-"
      (if after.version.adopted = previous.version.adopted then "preserved" else "adopted")
-- /span:production

-- span:inputs
def input (id root : Nat) (selected : Option Nat) (fixed := false) : Input :=
  ⟨0, id, some 0, ⟨file root, selected⟩, some .plain, fixed⟩

def context : List Row :=
  let d := Recipe.a.definition
  let recorded := input 0 1 none
  let c := { Recipe.a.candidate with plan.inputs := [recorded] }
  let v := (step (produced .a) (.run c)).version
  [("keep", recorded), ("id", input 1 1 none), ("bytes", input 0 2 none),
   ("both", input 1 2 none)].map fun (label, live) =>
    let stale := Freshness.inputReason ⟨false, some recorded, .resolved live⟩
    let check := Reproduction.check v ⟨d, [recorded], none, true, some (file 0)⟩
    Row.mk "context" label "-" "-"
      ((if stale.isSome then "stale" else "ok") ++ "/" ++ verdict check)

def propagation : List Row :=
  [("whole", none, false), ("lines", some 1, false), ("fixed", some 1, true)].flatMap
    fun (ref, part, fixed) => [("inside", true), ("outside", false)].flatMap
    fun (change, inside) => [("all", Freshness.Scope.ordinary, false),
       ("target", .downstream, false), ("dry", .downstream, true),
       ("isolated", .isolated, false), ("named", .named, false)].map fun (label, scope, dry) =>
      let used := input 0 0 part fixed
      let current := if fixed then used else input 0 1 (if inside then part.map (· + 1) else part)
      let slot : Freshness.Slot := ⟨fixed, some used, .resolved current⟩
      let changed := Freshness.upstream dry [slot]
      let facts := if dry then [] else (Freshness.inputReason slot).toList
      let run := Freshness.shouldRun { scope, changes := changed, facts }
      Row.mk "propagation" ref change label (if run then "run" else "skip")
-- /span:inputs

-- span:planning
def graphs : List (String × List Nat × List Planning.Edge) :=
  [("empty", [], []), ("single", [0], []), ("self", [0,1], [⟨0,0,.input,false⟩]),
   ("fixed", [0], [⟨0,0,.input,true⟩]), ("previous", [0], [⟨0,0,.previous,false⟩]),
   ("pair", [0,1,2], [⟨0,1,.input,false⟩, ⟨1,0,.input,false⟩]),
   ("fork", [0,1,2], [⟨2,1,.input,false⟩, ⟨2,0,.input,false⟩])]

def plans := graphs.flatMap fun (label, nodes, edges) => ["1", "3"].map fun jobs =>
  let answer := match Planning.plan nodes edges with
    | none => "cycle"
    | some stages => toString stages.flatten.length
  Row.mk "planning" label jobs "-" answer
-- /span:planning

-- span:review
def reviewBatches : List Row :=
  let previous : Claims.Pins := fun _ => some review
  let reading : Claims.Reading := ⟨0, some (.whole (file 1)), [some (slot 0)], some []⟩
  let one : Claims.Review := ⟨0, reading, true, true, true⟩
  let two := { one with key := 1 }
  [("both", [one,two]), ("first", [one]), ("missing", [one,{ two with reading.citations := [none] }]),
   ("modified", [one,{ two with adoptedCopy := false }])].map fun (label, batch) =>
    let after := Claims.pinBatch previous batch
    let checked := [0,1].map fun key => if after key = previous key then "old" else "new"
    Row.mk "batch" label "-" "-" (String.intercalate "/" checked)
-- /span:review

-- span:scheduling
def schedules : List Row :=
  [("before", 9), ("at", 10), ("after", 11)].flatMap fun (label, now) =>
    [("plain", Freshness.Scope.ordinary, false), ("force", .ordinary, true),
     ("named", .named, false)].flatMap fun (scopeName, scope, force) =>
      [false, true].map fun failed =>
        let elapsed := Freshness.due 0 now (some 10)
        let facts := if failed then [Freshness.Reason.failed, .neverRun] else
          Freshness.reasons Recipe.a.definition.method
            (.observed Recipe.a.definition.method [] elapsed)
        let run := Freshness.shouldRun {scope, force, sameFailure := failed,
                                          retryDue := elapsed, facts}
        Row.mk "schedule" label scopeName (if failed then "failure" else "success")
          (if run then "run" else "skip")
-- /span:scheduling

-- span:boundaries
def reports : List Row :=
  let prior : Boundary.Register := ⟨produced .a, [], []⟩
  [("public", some Storage.plain), ("private", some .encrypted), ("unknown", none)].map
    fun (label, storage) =>
      let next := Boundary.recordReport prior ⟨1, [(file 0, storage)]⟩
      Row.mk "report" label "-" "-"
        (if 1 ∈ next.published then "public" else "local")

def publications : List Row :=
  [("input", Boundary.Role.input), ("citation", .citation), ("previous", .previous)].flatMap
    fun (label, role) => [("public", Storage.plain), ("private", .encrypted)].map
      fun (kind, storage) =>
        let deps := Boundary.dependencies "out" [⟨"source", role, some storage, false⟩]
        let outcome := Ledger.Confidentiality.propagate (some .visPublic) true deps
        Row.mk "policy" label kind "-"
          (match outcome with | .ok .visPublic => "published" | _ => "refused")

def templates : List Row :=
  let old : Boundary.Member := ⟨0,0,0,.share,true⟩
  let next : Boundary.Member := ⟨1,1,1,.share,true⟩
  [("empty", []), ("add", [old,next]), ("duplicate-key", [old,{ next with key := 0 }]),
   ("duplicate-path", [old,{ next with path := 0 }]),
   ("duplicate-alias", [old,{ next with alias := 0 }]),
   ("invalid", [next,{ old with valid := false }])].map fun (label, members) =>
    let batch := Boundary.render false .plain members
    let retained := Boundary.refresh [old] batch
    Row.mk "template" label "-" "-"
      ((if batch.isSome then "accepted" else "rejected") ++ "/" ++ toString retained.length)
-- /span:boundaries

-- span:pins
/-- Two passages of one source. Keys are normalized by the reader before
comparison, including the display spelling on an older reference. -/
def pinSlots : List Row :=
  let a : Claims.Citation := ⟨0, some 0, false, .selected 0⟩
  let b : Claims.Citation := ⟨1, some 0, false, .selected 1⟩
  [("complete", [a,b]), ("legacy", [{ a with target := none }, { b with target := none }]),
   ("short", [a]), ("swapped", [b,a]), ("repeated", [a,a]), ("empty", [])].flatMap
    fun (label, slots) => [("keep", b), ("change", { b with part := .selected 2 })].map
      fun (action, now) =>
        let old := { review with citations := slots }
        let judged := Claims.evaluate (.saved old)
          ⟨old.definition, some old.subject, [some a, some now], some []⟩
        Row.mk "slots" label action "-" (stateName judged)
-- /span:pins

-- span:writers
def writers : List Row :=
  let w : Reproduction.Writer := ⟨some 0, some 0, file 0, .plain⟩
  let s : Reproduction.Success := ⟨0, some 0, some 0, some .blob, some .plain⟩
  [("same", s), ("legacy", { s with kind := none, run := none }),
   ("restored", { s with run := none }), ("command", { s with command := 1 }),
   ("run", { s with run := some 1 }), ("digest", { s with digest := some 1 }),
   ("kind", { s with kind := some .tree }), ("storage", { s with storage := some .encrypted })].map
    fun (label, success) =>
      Row.mk "writer" label "-" "-" (if Reproduction.belongs w success then "ok" else "stale")
-- /span:writers

-- span:observations
def observations : List Row :=
  let old := observe Recipe.a.candidate
  let previous := { old with plan.previous := some old.output }
  let withInput := { old with plan.inputs := [input 0 0 none] }
  [("same", old, old), ("method", old, observe Recipe.c.candidate), ("previous", old, previous),
   ("input", withInput, { withInput with plan.inputs := [input 0 1 none] })].flatMap
    fun (label, prior, next) =>
    [("same", old.output), ("different", file 1)].map fun (change, output) =>
      let e := { next with output }
      let observation := match classify (some prior) e false with
        | .rerunMatched => "matched"
        | .rerunDiffered => "differed"
        | _ => "executed"
      Row.mk "observation" label change "-"
        (observation ++ (if propagates (some prior) e then "/changed" else "/unchanged"))
-- /span:observations

-- span:readoption
def readoptions : List Row :=
  [("public", Storage.plain), ("local", .encrypted)].flatMap fun (policy, storage) =>
    [("reviewed", true), ("unreviewed", false)].flatMap fun (label, reviewed) =>
      let write := fun (r : Recipe) (s : State) =>
        play s [.edit r.definition, .run { r.candidate with storage }]
      let a := write .a { version := { declaration := Recipe.a.definition, adopted := none } }
      let reading : Claims.Reading := ⟨0, some (.whole (file 0)), [some (slot 0)], some []⟩
      let first : Claims.Review := ⟨0, reading, true, true, true⟩
      let saved := if reviewed then step a (.pin [first]) else a
      let second := { first with reading.subject := some (.whole (file 1)) }
      let newer := step (write .b saved) (.pin [second])
      let restored := step newer (.restore saved.version)
      [("original", some (slot 0)), ("changed", some { slot 0 with part := .whole (file 6) }),
       ("missing", none)].map fun (condition, current) =>
        let result := inspectClaim restored 0 { reading with citations := [current] }
        Row.mk "readoption" policy label condition
          (producer restored ++ "/" ++ (if (restored.version.pins 0).isSome then "pinned" else "absent")
            ++ "/" ++ stateName result)
-- /span:readoption

-- span:rows
def rows : List Row :=
  histories ++ identities ++ citations ++ judgments ++ candidates ++ context ++ propagation ++ plans ++
  reviewBatches ++ schedules ++ reports ++ publications ++ templates ++ pinSlots ++ writers ++ observations ++
  readoptions
-- /span:rows

end EvidenceCore.Examples

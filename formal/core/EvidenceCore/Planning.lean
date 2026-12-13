import EvidenceCore.Production

/-!
# Update planning

Each node is an existing producer. Edges below are oriented from reader to
prerequisite. The stage builder consumes a whole ready set before selecting
the next one. No partial schedule is returned on a cycle.
-/
namespace EvidenceCore.Planning

-- span:edges
inductive Relation where
  | input | claim | query | template | previous
  deriving DecidableEq, Repr

structure Edge where
  reader : Nat
  source : Nat
  relation : Relation
  fixed : Bool := false
  deriving DecidableEq, Repr

def orders (e : Edge) : Bool :=
  !e.fixed && (e.relation == .input || e.relation == .template)

def depends (es : List Edge) (reader source : Nat) : Bool :=
  es.any fun e => orders e && e.reader == reader && e.source == source

theorem depends_iff (es : List Edge) (x y : Nat) :
    depends es x y = true ↔ ∃ e ∈ es, e.fixed = false ∧
      (e.relation = .input ∨ e.relation = .template) ∧ e.reader = x ∧ e.source = y := by
  simp [depends, orders, and_assoc]

/-- Impact on current judgments includes citations, even though only producers
order work. Template members are rediscovered after their input is adopted. -/
def affects (e : Edge) : Bool :=
  !e.fixed && e.reader != e.source && (e.relation == .input || e.relation == .claim)

inductive Reached (es : List Edge) (seed : Nat) : Nat → Prop where
  | start : Reached es seed seed
  | via (e : Edge) : e ∈ es → affects e = true →
    Reached es seed e.source → Reached es seed e.reader

theorem reached_least (es : List Edge) (seed : Nat) (inside : Nat → Prop)
    (root : inside seed)
    (closed : ∀ e ∈ es, affects e = true → inside e.source → inside e.reader)
    (n : Nat) (reach : Reached es seed n) : inside n := by
  induction reach with
  | start => exact root
  | via e mem yes _ ih => exact closed e mem yes ih
-- /span:edges

-- span:stages
abbrev Dependencies := Nat → Nat → Bool

def ready (deps : Dependencies) (pending : List Nat) (n : Nat) : Bool :=
  !(pending.any (deps n))

def later (deps : Dependencies) (pending : List Nat) : List Nat :=
  pending.filter (fun n => !ready deps pending n)

def stages (deps : Dependencies) : Nat → List Nat → Option (List (List Nat))
  | _, [] => some []
  | 0, _ :: _ => none
  | fuel + 1, n :: ns =>
    let pending := n :: ns
    let first := pending.filter (ready deps pending)
    if first.isEmpty then none
    else (stages deps fuel (later deps pending)).map (first :: ·)

def plan (nodes : List Nat) (edges : List Edge) :=
  stages (depends edges) nodes.length nodes

/-- No producer in a stage needs anything in its own or any later stage. -/
def Ordered (deps : Dependencies) : List (List Nat) → Prop
  | [] => True
  | xs :: rest =>
    (∀ x ∈ xs, ∀ y ∈ xs ++ rest.flatten, deps x y = false) ∧ Ordered deps rest

theorem stages_sound (deps : Dependencies) (fuel : Nat) (pending : List Nat)
    (levels : List (List Nat)) (built : stages deps fuel pending = some levels) :
    levels.flatten.Perm pending ∧ Ordered deps levels := by
  induction fuel generalizing pending levels with
  | zero =>
    cases pending <;> simp [stages] at built
    subst levels
    simp [Ordered]
  | succ fuel ih =>
    cases pending with
    | nil => simp [stages] at built; subst levels; simp [Ordered]
    | cons n ns =>
      let pending := n :: ns
      let first := pending.filter (ready deps pending)
      rw [stages] at built
      split at built
      · contradiction
      cases rest : stages deps fuel (later deps pending) with
      | none => simp [pending] at rest; simp [rest] at built
      | some ls =>
        change (stages deps fuel (later deps pending)).map (first :: ·) = some levels at built
        simp only [rest, Option.map_some, Option.some.injEq] at built
        subst levels
        obtain ⟨perm, ordered⟩ := ih _ _ rest
        have all : (first ++ ls.flatten).Perm pending :=
          (perm.append_left first).trans (List.filter_append_perm _ _)
        refine ⟨by simpa using all, ?_, ordered⟩
        intro x hx y hy
        have r := (List.mem_filter.mp hx).2
        have mem := all.mem_iff.mp hy
        simp [ready] at r
        exact r y mem

theorem runs_once (nodes : List Nat) (edges : List Edge) (unique : nodes.Nodup)
    (levels : List (List Nat)) (built : plan nodes edges = some levels) :
    levels.flatten.Nodup ∧ (∀ n, n ∈ levels.flatten ↔ n ∈ nodes) := by
  have perm := (stages_sound _ _ _ _ built).1
  exact ⟨perm.nodup_iff.mpr unique, fun _ => perm.mem_iff⟩
-- /span:stages

-- span:cycles
/-- A nonempty set whose members all require another member cannot be
scheduled. The set can be embedded in any number of independent jobs. -/
theorem blocked_subset (deps : Dependencies) (blocked : List Nat)
    (nonempty : blocked ≠ []) (cycle : ∀ x ∈ blocked, ∃ y ∈ blocked, deps x y = true)
    (fuel : Nat) (pending : List Nat) (sub : ∀ x ∈ blocked, x ∈ pending) :
    stages deps fuel pending = none := by
  obtain ⟨w, hw⟩ := List.exists_mem_of_ne_nil _ nonempty
  induction fuel generalizing pending with
  | zero => cases pending <;> simp [stages] at sub ⊢; exact False.elim (sub w hw)
  | succ fuel ih =>
    cases pending with
    | nil => have := sub w hw; contradiction
    | cons n ns =>
      have still : ∀ x ∈ blocked, x ∈ later deps (n :: ns) := by
        intro x hx
        obtain ⟨y, hy, dep⟩ := cycle x hx
        apply List.mem_filter.mpr
        refine ⟨sub x hx, ?_⟩
        simp only [ready, Bool.not_not]
        exact List.any_eq_true.mpr ⟨y, sub y hy, dep⟩
      rw [stages]
      rw [ih _ still]
      simp

theorem self_input_stops_all (nodes : List Nat) (es : List Edge) (n : Nat)
    (existsNode : n ∈ nodes) (edge : ⟨n, n, .input, false⟩ ∈ es) : plan nodes es = none := by
  apply blocked_subset (depends es) [n] (by simp)
  · intro x hx
    simp at hx
    subst x
    exact ⟨n, by simp, (depends_iff _ _ _).mpr ⟨_, edge, rfl, .inl rfl, rfl, rfl⟩⟩
  · simpa
-- /span:cycles

-- span:progress
/-- A ranking strictly decreasing along every dependency suffices. Each
iteration removes a nonempty stage and retains the same ranking. -/
theorem ranked_progress (deps : Dependencies) (rank : Nat → Nat)
    (decrease : ∀ x y, deps x y = true → rank y < rank x)
    (fuel : Nat) (pending : List Nat) (enough : pending.length ≤ fuel) :
    ∃ levels, stages deps fuel pending = some levels := by
  induction fuel generalizing pending with
  | zero =>
    have : pending = [] := List.eq_nil_of_length_eq_zero (by omega)
    simp [this, stages]
  | succ fuel ih =>
    cases pending with
    | nil => simp [stages]
    | cons n ns =>
      let pending := n :: ns
      let first := pending.filter (ready deps pending)
      have ranked : pending.map rank ≠ [] := by simp [pending]
      have minMem := List.min_mem ranked
      obtain ⟨x, hx, eq⟩ := List.mem_map.mp minMem
      have r : ready deps pending x = true := by
        simp [ready]
        intro y mem
        apply Bool.eq_false_iff.mpr
        intro dep
        have lb := List.min_le_of_mem (List.mem_map_of_mem (f := rank) mem)
        have := decrease x y dep
        omega
      have mem : x ∈ first := List.mem_filter.mpr ⟨hx, r⟩
      have pos := List.length_pos_of_mem mem
      have size : first.length + (later deps pending).length = pending.length := by
        rw [← List.length_append]
        exact (List.filter_append_perm _ _).length_eq
      change pending.length ≤ fuel + 1 at enough
      obtain ⟨ls, built⟩ := ih (later deps pending) (by omega)
      refine ⟨first :: ls, ?_⟩
      rw [stages]
      change (if first.isEmpty then none else
        (stages deps fuel (later deps pending)).map (first :: ·)) = _
      have notEmpty : first.isEmpty = false := by
        simp
        exact List.ne_nil_of_mem mem
      simp [built, notEmpty]
-- /span:progress

end EvidenceCore.Planning

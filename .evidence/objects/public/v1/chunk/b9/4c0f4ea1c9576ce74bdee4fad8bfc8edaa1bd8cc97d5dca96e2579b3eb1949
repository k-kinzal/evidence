# Checking Core decisions

Core decides when a review, run, adoption or reproduction can be accepted. The
[Lean model](../formal/core/EvidenceCore.lean) represents the decisions in this chapter.
The proofs apply to the modeled inputs and transitions. The public Rust API exercises
the same decisions on real projects for the cases below. A passing comparison is evidence
about those executions. It leaves other Rust executions open to examination.

## Required comparisons

Each row names a Rust test. The three input columns form a Cartesian product. A dash
is one unused argument. Each theorem name identifies a single declaration under
`EvidenceCore`. A change to a case family, theorem statement or assumption requires review
even when the observed answers do not change.

| Test | First | Second | Operation | Required theorems | Decision to check |
|---|---|---|---|---|---|
| history | A B C X | A B C X | edit run failure revert | step_coherent history_coherent restore_cannot_compare edit_restore_differ agrees_when_present writer_agreement no_current_substitution restore_selects_version unavailable_when_merged_method_changes revert_valid separates adopted_pair adopted_examples | Select the execution of the adopted version across edits, failures and readoption. |
| identity | tree blob other | tree blob other | - | reproduced_iff_typed_equal kind_change_mismatches reproduced_iff typed_pair typed_examples | Require the same kind and digest even when file bytes encode a tree. |
| citation | 0 1 | keep change rebind change-rebind | - | aligned_iff aligned_refl resolved_all matched_requires_every_slot cited_pair cited_examples | Check both slots, including a path whose target ID changed. |
| judgment | keep unpinned edit missing add remove add-edit | - | - | matched_iff query_removal_preserves_match new_selection_requires_review aggregate_dominates aggregate_ok_iff | Separate missing evidence, changed content and query additions. |
| candidate | valid schema ref definition invalid verify execution replace | - | - | accepted_iff rejection_keeps_version changed_schema_rejected successful_provenance recovery_keeps_publication_together aborted_update_restores_all | Credit only the checked candidate and preserve the prior adoption on failure. |
| context | keep id bytes both | - | - | generated_tracks_adoption current_iff_no_reasons current_observed reproduced_input_at | Judge freshness against current inputs and reconstruct the recorded input context independently. |
| propagation | whole lines fixed | inside outside | all target dry isolated named | fixed_is_independent same_selection_iff input_unchanged_iff outside_change_irrelevant propagation_requires_a_change no_unselected_propagation targets_and_isolation | Reconsider the relevant part after an upstream change, respecting requested scope and dry runs. |
| planning | empty single self fixed previous pair fork | 1 3 | - | depends_iff reached_least stages_sound runs_once blocked_subset self_input_stops_all ranked_progress | Order producers by current inputs and stop all execution on cycles, including self-inputs. |
| batch | both first missing modified | - | - | untouched_pin rejected_batch_preserves_all | Commit selected pins together and preserve all other slots. |
| schedule | before at after | plain force named | success failure | due_boundary suppressed_retry ordinary_run_iff rerun_matched_iff unchanged_iff | Check due time, retry suppression and explicit execution against the last adoption. |
| report | public private unknown | - | - | report_separation private_report_stays_local | Keep examination separate from pinning and execution and restrict publication to public grounds. |
| policy | input citation previous | public private | - | dependency_iff public_requires_every_ground unknown_blocks_public | Supply every relevant ground to the Ledger visibility decision. |
| template | empty add duplicate-key duplicate-path duplicate-alias invalid | - | - | member_continuity invalid_member_preserves_batch rendered_keys_unique | Render the complete valid set or retain the prior members. |
| slots | complete legacy short swapped repeated empty | keep change | - | aligned_iff matched_requires_every_slot | Decode two citations of one source and require a counterpart at every position. |
| writer | same legacy restored command run digest kind storage | - | - | writer_agreement current_observed | Require agreement on every recorded fact even when a local identifier is absent. |
| observation | same method previous input | same different | - | rerun_matched_iff unchanged_iff | Separate comparability of executions from change to the output seen by consumers. |
| readoption | public local | reviewed unreviewed | original changed missing | reviewed_version restored_judgment_iff matched_iff | Restore the selected version's pin and judge it against the current source. |

In `history`, A and B share a command name and produce different bytes. C changes the
command name while preserving A's output. X produces the same bytes and declares an
acquisition without a reacquisition command. Each test records the first recipe and then
the second. It applies the operation with the first recipe as its target. The answer
identifies both the adopted recipe and the outcome of independent execution.

The `sequences` test composes these transitions. It starts with A, B, C and X in order.
Each step takes the previous **model** answer as its current recipe. A mismatch stops the
sequence and the property runner attempts to reduce it. The three pairs in
`EvidenceCore.Witnesses` show why parent order, digest alone and comparisons restricted to
paired citations lose essential information. Both sides of each pair must be exercised.

## What the proofs assume

The model receives identities, resolved references, ordered observations, command outcomes,
captured schemas, elapsed times and dependency facts. It uses Ledger's graph, protection
and recovery theorems with their explicit premises. Collection of these inputs, parsing,
selection, process behavior, storage and transport remain implementation responsibilities.
For instance, proving that a complete list of citations is checked still requires checking
that Rust supplies every declared slot. The [regressions](../crates/evidence/tests/core_regressions.rs)
exercise these boundaries, including restoration on a fresh checkout. Crash recovery and
concurrent storage behavior have separate Ledger tests.

## Evidence for a comparison

A manual claim records the rule, model passages, implementation and test it connects.
The [expected rows](../crates/evidence/tests/data/core-cases.tsv) are generated knowledge.
Their definition captures the transitive Lean sources, enumerator, writer, build script and
toolchain selection. Regenerate them with `evidence update --offline --isolated knowledge.core-cases`.
Restoring a checkout must recover the adopted rows before independently reproducing them.

Each comparison run records its revision, input digests, commands, tool versions, features,
seed, bounds, actual observations and verdict in a fresh report directory. Keep failed
measurements and reduced counterexamples. A missing prerequisite, unknown case, incomplete
report, unexecuted test or failed comparison cannot pass. Reports leave pins and adopted
versions untouched. See [running the checks](../CONTRIBUTING.md#checking-core-decisions).

The Core claims in this repository use explicit IDs. Check their stored citation order,
keys and target IDs directly against the declarations. Verify the record hashes and the
case producer's definition, inputs and result independently of `status`. Run restoration
and reproduction in a disposable copy with no local keys or previously cached results.

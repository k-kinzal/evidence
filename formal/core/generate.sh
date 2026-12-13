#!/bin/sh
# Compile only captured sources. No build products or imports from the worktree.
set -eu
toolchain=$(cat "$1")
shift
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir "$scratch/EvidenceCore" "$scratch/Ledger"
for input do
    case "$input" in
        */DAG.lean|*/Journal.lean|*/Confidentiality.lean) cp "$input" "$scratch/Ledger/" ;;
        */Generate.lean) cp "$input" "$scratch/" ;;
        *) cp "$input" "$scratch/EvidenceCore/" ;;
    esac
done
cd "$scratch"
export LEAN_PATH="$PWD"
for name in Ledger/DAG Ledger/Journal Ledger/Confidentiality \
            EvidenceCore/Identity EvidenceCore/Claims EvidenceCore/Production \
            EvidenceCore/Planning EvidenceCore/Reproduction EvidenceCore/Freshness \
            EvidenceCore/Boundary EvidenceCore/Examples
do
    elan run "$toolchain" lean -DwarningAsError=true -o "$name.olean" "$name.lean" >&2
done
elan run "$toolchain" lean -DwarningAsError=true --run Generate.lean

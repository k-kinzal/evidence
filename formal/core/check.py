"""Run the Core proofs, trace checks and public API comparisons. Requires Python 3.11+."""

import argparse
from collections import Counter, defaultdict
import hashlib
from itertools import product
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib
import traceback

ROOT = Path(__file__).resolve().parents[2]
CORE = Path("formal/core")
MODEL = CORE / "EvidenceCore"
SPEC = Path("spec/core-verification.md")
TESTS = Path("crates/evidence/tests")
CASES = TESTS / "data/core-cases.tsv"
CHECK = TESTS / "core_correspondence.rs"
FIXTURE = "knowledge.core-cases"


def require(condition, message):
    if not condition:
        raise ValueError(message)


# span:inventory
def files():
    names = subprocess.check_output(["git", "ls-files", "-co", "--exclude-standard", "-z"], cwd=ROOT)
    paths = {Path(os.fsdecode(name)) for name in names.split(b"\0") if name}
    return sorted(path for path in paths if path.is_file())


def digest(data):
    return hashlib.sha256(data).hexdigest()


def inputs(paths):
    return {
        str(p): digest(p.read_bytes())
        for p in paths
        if p.parts[0]
        in {
            "AGENTS.md",
            "Cargo.lock",
            "Cargo.toml",
            "formal",
            "crates",
            "spec",
            "evidence",
            ".github",
            ".config",
            ".cargo",
        }
        or p.parts[:3] == (".evidence", "distributed", "heads")
        or p == Path(".evidence/config.toml")
    }


def core_source(path):
    return (
        CORE in path.parents
        or path == SPEC
        or (
            path.suffix == ".rs"
            and path.parts[:3] in {("crates", "evidence", "src"), ("crates", "evidence", "tests")}
        )
    )


def inventory(paths):
    docs, ids, definitions = {}, {}, {}
    for file in paths:
        if file.parts[0] != "evidence" or file.suffix != ".evid":
            continue
        doc = tomllib.loads(file.read_text())
        subject = (file.parent / doc.get("subject", file.stem)).resolve().relative_to(ROOT)
        require(subject not in docs and doc["id"] not in ids, f"Duplicate subject or ID in {file}")
        docs[subject] = doc
        ids[doc["id"]] = subject
        definitions[doc["id"]] = file
    required = {SPEC, CASES, Path(".github/workflows/core.yml")}
    required.update(p for p in paths if core_source(p))
    missing = required - docs.keys()
    require(not missing, f"Subjects without evidence: {sorted(map(str, missing))}")
    require(ids.get(FIXTURE) == CASES, "Missing generated case definition")
    # The generator must explicitly capture the complete transitive import closure.
    todo = [CORE / "Generate.lean"]
    sources = {CORE / "generate.sh", CORE / "lean-toolchain"}
    while todo:
        source = todo.pop()
        if source in sources:
            continue
        sources.add(source)
        for module in re.findall(r"^import (\S+)", source.read_text(), re.M):
            base = CORE if module.startswith("EvidenceCore.") else Path("formal/ledger")
            todo.append(base / (module.replace(".", "/") + ".lean"))
    definition = docs[CASES]
    production = definition["evidence"]
    captured = production["from"]
    require({ids[v] for v in captured.values()} == sources, "Generator input set differs from imports")
    command = definition["commands"][production["by"]]
    args = command["run"]
    require(
        command["stdout"]
        and args[:3] == ["sh", "{input.script}", "{input.toolchain}"]
        and sorted(args[1:]) == sorted("{input." + k + "}" for k in captured),
        "Generator must consume each captured input",
    )
    return docs, ids, definitions


# /span:inventory


# span:rules
def rule_table():
    rules = {}
    for i, line in enumerate(SPEC.read_text().splitlines(), 1):
        if not line.startswith("| ") or line.startswith("| Test "):
            continue
        group, x, y, op, names, decision = (field.strip() for field in line[1:-1].split("|"))
        require(group not in rules and names and decision, f"Invalid rule on line {i}")
        keys = list(product([group], x.split(), y.split(), op.split()))
        require(keys and len(set(keys)) == len(keys), f"Missing or duplicate dimensions in {group}")
        rules[group] = (i, set(names.split()), set(keys))
    require(rules, "No required comparisons")
    return rules


def examples(rules):
    answers = {}
    ranges = defaultdict(list)
    for i, row in enumerate(CASES.read_text().splitlines(), 1):
        group, x, y, op, expected = row.split("\t")
        key = (group, x, y, op)
        require(expected and key not in answers, f"Missing or duplicate answer on line {i}")
        answers[key] = expected
        ranges[group].append(i)
    required = set().union(*(keys for _, _, keys in rules.values()))
    require(required == answers.keys(), f"Case differences: {sorted(required ^ answers.keys())}")
    for group, lines in ranges.items():
        require(lines == list(range(lines[0], lines[-1] + 1)), f"Split family {group}")
    return answers, ranges


def theorem_index(paths, audited):
    theorems = {}
    for source in paths:
        if source.parent != MODEL or source.suffix != ".lean":
            continue
        namespace = re.search(r"^namespace (EvidenceCore[\w.]*)$", source.read_text(), re.M)[1]
        marker = None
        for line in source.read_text().splitlines():
            if line.startswith("-- span:"):
                marker = line.split(":")[1]
            if line.startswith("-- /span:"):
                marker = None
            if line.startswith("theorem "):
                name = line.split()[1]
                require(marker and name not in theorems, f"Unmarked or ambiguous theorem {name}")
                require(f"{namespace}.{name}" in audited, f"Theorem not audited: {namespace}.{name}")
                theorems[name] = (source, marker)
    return theorems


def claims(doc):
    entries = doc.get("evidence", [])
    return entries if isinstance(entries, list) else [entries]


def citations(claim):
    refs = claim["from"]
    return {refs} if isinstance(refs, str) else set(refs)


def overlaps(left, right):
    """Compare two inclusive line selectors on the same Rust source."""

    def bounds(selector):
        lines = selector.removeprefix("lines:").split("-")
        return int(lines[0]), int(lines[-1])

    if not left.startswith("lines:") or not right.startswith("lines:"):
        return False
    a, b = bounds(left)
    c, d = bounds(right)
    return a <= d and c <= b


def check_trace(paths, docs, ids, audited, rules, ranges):
    proofs = theorem_index(paths, audited)
    named = set().union(*(names for _, names, _ in rules.values()))
    require(named == proofs.keys(), f"Theorem differences: {sorted(named ^ proofs.keys())}")
    code = CHECK.read_text()
    tests = set(re.findall(r"^#\[test\]\nfn (\w+)\(\)", code, re.M))
    require(tests == rules.keys() | {"sequences"}, "Test names do not match the rule table")
    test_claims = {c["id"]: c for c in claims(docs[CHECK])}
    for group, (line, names, _) in rules.items():
        spec = f"{docs[SPEC]['id']}#lines:{line}"
        require(
            any(
                c["id"] == group
                and c["at"] == f"lines:{line}"
                and any(ref.startswith("spec.") for ref in citations(c))
                for c in claims(docs[SPEC])
            ),
            f"Untraced rule {group}",
        )
        claim = test_claims[group]
        refs = citations(claim)
        require(
            claim["at"] == f"marker:{group}"
            and spec in refs
            and f"fn {group}()" in code.split(f"// span:{group}\n")[1].split(f"// /span:{group}")[0],
            f"Wrong test or rule selector for {group}",
        )
        rows = ranges[group]
        require(f"{FIXTURE}#lines:{rows[0]}-{rows[-1]}" in refs, f"Missing case citations for {group}")
        markers = set()
        for name in names:
            subject, marker = proofs[name]
            ref = f"{docs[subject]['id']}#marker:{marker}"
            markers.add(ref)
            require(
                ref in refs
                and any(
                    c["at"] == f"marker:{marker}" and spec in citations(c)
                    for c in claims(docs[subject])
                ),
                f"Missing test or model citation for {group} / {name}",
            )
        examples_doc = docs[MODEL / "Examples.lean"]
        require(
            any(
                f"{examples_doc['id']}#{c['at']}" in refs
                and spec in citations(c)
                and markers & citations(c)
                for c in claims(examples_doc)
            ),
            f"Untraced Lean examples for {group}",
        )
        implementations = [r.split("#", 1) for r in refs if r.startswith("code.evidence.") and "#" in r]
        require(
            any(
                overlaps(at, c.get("at", "")) and citations(c) & markers
                for subject, at in implementations
                for c in claims(docs[ids[subject]])
            ),
            f"No cited implementation range links back to a required model passage for {group}",
        )
    history = ranges["history"]
    sequence_refs = {
        f"{FIXTURE}#lines:{history[0]}-{history[-1]}",
        f"{docs[CHECK]['id']}#marker:history",
        f"{docs[MODEL / 'Examples.lean']['id']}#marker:history",
    }
    require(
        test_claims["sequences"]["at"] == "marker:sequences"
        and sequence_refs <= citations(test_claims["sequences"]),
        "Untraced generated histories",
    )
    return len(proofs)


# /span:rules


# span:measurements
def read_rows(directory, group):
    return [json.loads(line) for line in (directory / f"{group}.jsonl").read_text().splitlines()]


def check_results(directory, answers, options):
    def check(row, key):
        require(
            tuple(row["case"]) == key and row["actual"] == row["expected"] == answers[key],
            f"Disagreement for {key}: {row}",
        )

    groups = Counter(key[0] for key in answers)
    expected_files = {f"{group}.jsonl" for group in [*groups, "sequences"]}
    require(
        {p.name for p in directory.iterdir()} == expected_files, "Missing or unexpected test report"
    )
    seen = set()
    for group, count in groups.items():
        results = read_rows(directory, group)
        require(len(results) == count, f"Incomplete group {group}")
        for row in results:
            key = tuple(row["case"])
            require(key[0] == group and key not in seen, f"Duplicate or misplaced observation {key}")
            check(row, key)
            seen.add(key)
    require(seen == answers.keys(), "Missing cases")
    sequences = read_rows(directory, "sequences")
    require(len(sequences) == options["cases"], "Unexpected number of sequences")
    steps = 0
    for seq in sequences:
        require(
            seq["seed"] == options["seed"]
            and seq["limit"] == options["length"]
            and 1 <= len(seq["actions"]) <= seq["limit"],
            f"Wrong sequence parameters: {seq}",
        )
        current = "X"
        for (target, action), row in zip(seq["actions"], seq["results"], strict=True):
            key = ("history", target, current, action)
            check(row, key)
            current = answers[key].split("/")[0]
            steps += 1
    return {"comparisons": groups, "sequences": len(sequences), "steps": steps}


# /span:measurements


# span:records
def check_records(docs, ids, definitions):
    """Check this repository's public Core records before invoking the CLI.

    These sidecars use ID citations with explicit names in declaration order.
    Check the stored vectors independently of Core's status comparison.
    """
    history = Path(".evidence/distributed")
    main = history / "heads" / digest(b"main")

    def record(subject):
        key = digest(subject.encode())
        owner, address = json.loads((main / key[:2] / key[2:]).read_bytes())
        record_id = address.removeprefix("sha256:")
        require(
            owner == subject and re.fullmatch("sha256:[a-f0-9]{64}", address),
            f"Invalid head for {subject}",
        )
        raw = (history / "records" / record_id[:2] / record_id[2:]).read_bytes()
        require(digest(raw) == record_id, f"Invalid record identity for {subject}")
        entry = json.loads(raw)
        require(
            entry["id"] == subject
            and entry["path"] == definitions[subject].as_posix()
            and entry["definition"] == definitions[subject].read_text(),
            f"Unrecorded definition change for {subject}",
        )
        return address, entry

    def snapshot(path):
        return "sha256:" + digest(path.read_bytes())

    case_id, case_record = record(FIXTURE)
    run = case_record["adoption"]["content"]["run"]
    execution = run["execution"]
    require(
        run["subject"] == snapshot(CASES)
        and not execution["directory"]
        and execution["command"] == docs[CASES]["evidence"]["by"]
        and execution["path"] == case_record["path"]
        and execution["definition"] == snapshot(definitions[FIXTURE]),
        "The recorded case producer differs from the checked definition",
    )
    sources = docs[CASES]["evidence"]["from"]
    require(run["inputs"].keys() == sources.keys(), "Case input names have changed")
    for name, source in sources.items():
        observed = run["inputs"][name]
        require(
            observed["id"] == source
            and observed["snapshot"] == snapshot(ids[source])
            and observed["file_name"] == ids[source].name
            and not observed.get("directory", False),
            f"Unrecorded generator input {name}",
        )

    total = 0
    for path, doc in docs.items():
        if not core_source(path):
            continue
        _, entry = record(doc["id"])
        pins = entry["adoption"]["pins"]["claims"]
        for c in claims(doc):
            pin = pins[c["id"]]
            refs = c["from"]
            declared = [refs] if isinstance(refs, str) else refs
            expected = [(ref, ref.partition("#")[0]) for ref in declared]
            actual = [(ref["key"], ref["target_id"]) for ref in pin["evidence"]]
            require(expected == actual, f"Stored citations differ for {doc['id']}#{c['id']}")
            total += len(actual)
    require(total, "No recorded citations")
    return {"producer_record": case_id, "captured_inputs": len(sources), "citation_slots": total}


# /span:records


# span:restore
def check_checkout(paths, run, docs, out):
    # A reproduction copies the project. Exclude ignored local state, build
    # outputs and the report itself, and run both tools outside the copy.
    with TemporaryDirectory() as scratch:
        checkout = Path(scratch) / "project"
        for path in paths:
            if path == CASES:
                continue
            destination = checkout / path
            destination.parent.mkdir(exist_ok=True, parents=True)
            shutil.copy2(path, destination, follow_symlinks=False)
        config = Path(scratch) / "config"
        config.mkdir()
        env = {"EVIDENCE_CONFIG_DIR": str(config)}
        target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "debug"

        def inspect(label, *args):
            return json.loads(run(label, [str(target / "evidence"), *args, "--json"], checkout, env))

        update = inspect("restore", "update", "--offline")["update"]
        require(
            FIXTURE in update.get("restored", [])
            and not any(r["id"] == FIXTURE for r in update["runs"]),
            "Case table must restore from the accepted record without a new run",
        )
        require((checkout / CASES).read_bytes() == CASES.read_bytes(), "Restored table differs")
        status = inspect("status", "status")["status"]
        targets = [
            docs[p]["id"]
            for p in docs
            if MODEL in p.parents or p in (SPEC, CASES, CHECK, TESTS / "core_regressions.rs")
        ]
        require(
            not status["diagnostics"]
            and status["pending_adoptions"] == 0
            and all(
                k["currency"] == "ok"
                or (k["id"] not in targets and k["currency"] in ("due", "suspect"))
                for k in status["knowledge"]
            ),
            "Self-trace requires review. See status.log",
        )
        heads = checkout / ".evidence/distributed/heads"

        def accepted():
            return {p: digest(p.read_bytes()) for p in heads.rglob("*") if p.is_file()}

        before = accepted()
        result = inspect("reproduce", "reproduce", FIXTURE)["reproduce"]["results"]
        require(
            len(result) == 1
            and result[0]["id"] == FIXTURE
            and result[0]["status"] == "reproduced"
            and result[0]["snapshot"] == "sha256:" + digest(CASES.read_bytes()),
            "Adopted Lean generator did not reproduce the table",
        )
        run(
            "breadth", [str(target / "evidence-assess"), "coverage", "--broad", *targets], checkout, env
        )
        if out["mode"] == "nightly":
            run(
                "usage",
                [str(target / "evidence-assess"), "coverage", "--used", *targets],
                checkout,
                env,
            )
        require(before and before == accepted(), "Inspection changed accepted records")
        require((checkout / CASES).read_bytes() == CASES.read_bytes(), "Inspection changed the table")


# /span:restore


# span:driver
def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "report", type=Path, help="A new directory outside the source tree or under target/"
    )
    parser.add_argument("--nightly", action="store_true")
    parser.add_argument("--seed", type=int, default=0xE71D)
    args = parser.parse_args()
    directory = args.report.resolve()
    os.chdir(ROOT)
    require(
        ROOT not in directory.parents or ROOT / "target" in directory.parents,
        "Keep reports out of the source tree or under target/",
    )
    directory.mkdir(parents=True)
    options = {
        "seed": args.seed,
        "cases": 24 if args.nightly else 8,
        "length": 24 if args.nightly else 6,
    }
    out = {
        "verdict": "failed",
        "mode": "nightly" if args.nightly else "pr",
        "options": options,
        "commands": [],
        "python": sys.version,
        "failures": [],
    }

    def save():
        (directory / "report.json").write_text(json.dumps(out, indent=2, sort_keys=True) + "\n")

    def run(label, cmd, cwd=ROOT, env=None):
        print(f"[{label}] {' '.join(cmd)}", flush=True)
        record = {"label": label, "command": cmd, "cwd": str(cwd), "env": env or {}}
        out["commands"].append(record)
        save()
        result = subprocess.run(cmd, cwd=cwd, env=os.environ | record["env"], capture_output=True)
        (directory / f"{label}.log").write_bytes(result.stdout)
        (directory / f"{label}.stderr").write_bytes(result.stderr)
        record["exit"] = result.returncode
        if result.returncode:
            print((result.stdout + result.stderr)[-3000:].decode(errors="replace"), file=sys.stderr)
            raise RuntimeError(f"{label} failed with exit {result.returncode}")
        return result.stdout.decode()

    try:
        require(0 <= args.seed < 2**32, "Seed must be a u32")
        paths = files()
        out["inputs"] = inputs(paths)
        out["revision"] = run("revision", ["git", "rev-parse", "HEAD"]).strip()
        out["dirty"] = bool(run("changes", ["git", "status", "--porcelain"]))
        out["cargo"] = run("cargo", ["cargo", "--version"]).strip()
        out["rust"] = run("rust", ["rustc", "-vV"]).strip()
        out["lean"] = run("lean", ["lean", "--version"], CORE).strip()
        rules = rule_table()
        answers, ranges = examples(rules)
        out["required"] = {k: len(v[2]) for k, v in rules.items()}

        # Keep independent observations even when one prerequisite fails.
        def proofs():
            run("lake", ["lake", "build"], CORE)
            lean = ["lake", "env", "lean", "-DwarningAsError=true"]
            audit = run("audit", lean + ["AuditAxioms.lean"], CORE)
            audited = {
                s.removeprefix("theorem ") for s in audit.splitlines() if s.startswith("theorem ")
            }
            out["audited_theorems"] = len(audited)
            generated = run("generate", lean + ["--run", "Generate.lean"], CORE)
            require(generated.encode() == CASES.read_bytes(), "Lean case table is out of date")
            docs, ids, _ = inventory(paths)
            out["required_theorems"] = check_trace(paths, docs, ids, audited, rules, ranges)

        def compare():
            reports = directory / "observations"
            reports.mkdir()
            env = {
                "EVIDENCE_CORE_REPORT_DIR": str(reports),
                **{f"EVIDENCE_CORE_{k.upper()}": str(v) for k, v in options.items()},
                "EVIDENCE_TEST_FAST_IO": "1",
                "EVIDENCE_TEST_FAST_KDF": "1",
            }
            run(
                "compare",
                [
                    "cargo",
                    "test",
                    "--locked",
                    "-p",
                    "evidence",
                    "--all-features",
                    "--test",
                    "core_correspondence",
                    "--",
                    "--test-threads=3",
                ],
                env=env,
            )
            out.update(check_results(reports, answers, options))

        def records():
            out["records"] = check_records(*inventory(paths))

        def reproduce():
            run("build", ["cargo", "build", "--locked", "-p", "evidence-cli", "-p", "evidence-assess"])
            docs, _, _ = inventory(paths)
            check_checkout(paths, run, docs, out)

        for check in (proofs, compare, records, reproduce):
            try:
                check()
            except Exception:
                out["failures"].append(traceback.format_exc())
                print(out["failures"][-1], file=sys.stderr)
            save()
        require(inputs(files()) == out["inputs"], "Checked sources changed during measurement")
        if not out["failures"]:
            out["verdict"] = "passed"
    except Exception:
        out["failures"].append(traceback.format_exc())
        raise
    finally:
        save()
        print(f"Core verification {out['verdict']}. Report in {directory}")
    return int(out["verdict"] != "passed")


if __name__ == "__main__":
    sys.exit(main())
# /span:driver

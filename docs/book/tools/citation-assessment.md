# Citation Assessment

A pinned claim records that someone checked it against particular versions of its
sources. Coverage tells you which parts of a document have such claims. Neither tells you
whether the sources *support* the claims. The summary could say "Erin scored the most
points" while citing a row that says nothing of the sort, and status, coverage, and the
graph would all be satisfied. *Citation assessment* asks that remaining question, claim
by claim, and records how it asked.

## How Assessment Works

For each claim, `evidence assess citation-correctness` reads the text the claim covers
along with the cited excerpt from each source. It reads the current subject for editable
knowledge, the adopted version for produced knowledge, and the named version for fixed
references. It then sends both texts to a *decision API*—a service, hosted or running on
your own machine—that classifies whether the citations establish the claim. The answer is
one of four labels:

| Label | Meaning |
|---|---|
| `supported` | The citations establish every material part of the claim |
| `partial` | They establish some parts and leave the rest open |
| `insufficient` | They establish none of the material parts |
| `contradicted` | An excerpt shows the opposite of a material part, for the same subject and conditions |

`contradicted` takes precedence: a single excerpt that contradicts the claim determines
the label, regardless of what else is cited. Along with the label, the API returns a
probability for each of the four classes, and the terminal prints the label along with
`P(supported)`.

```mermaid
flowchart LR
    claim["claim text<br/>(summary#leader)"] --> req["request"]
    cites["cited text<br/>(top, scores line 5)"] --> req
    req --> api["decision API"]
    api --> res["label + probabilities"]
    res --> asse["assessment record<br/>reports/summary.md.asse"]
    req --> archive["complete run<br/>(object store)"]
    res --> archive
```

*Figure: An assessment sends the claim and its cited text to a decision API, writes the
result to an assessment record next to the evidence file, and archives the complete run.*

Keep two things in mind before running an assessment:

**It is a judgment, not a proof.** A decision API is a model, and models are sometimes
wrong. An assessment tells you where to look, not what to believe without checking. Its
result lives in its own assessment record, separate from the pins in the history.

**It sends your text to the service.** Both the claimed text and the cited text leave
your machine in the request, when using a hosted evaluator. Confidential excerpts require `--allow-confidential`
for a non-loopback endpoint. A local loopback provider such as `ollama`, `vllm`, or
`llama-cpp` keeps the request on the machine.

## Running an Assessment

Because the examples in this section require a running decision API, they weren't
executed for this book and no output is shown. To assess the summary's `leader` claim
with a local Ollama server:

```sh
evidence assess citation-correctness --provider ollama --model nimble 'summary#leader'
```

Targets are evidence IDs, paths, or directories. Add `#CLAIM` to assess a single claim.
To assess every claim under `reports/` with the default provider and print the results as
JSON:

```sh
evidence assess citation-correctness --json reports/
```

`--provider` selects the decision API, `--model` selects the model, and `--endpoint` sets
the full URL. `ASSESS_PROVIDER`, `ASSESS_MODEL`, and `ASSESS_ENDPOINT` set their
defaults. The default provider is `jev`, a hosted service; the supported providers are
`jev`, `openai`, `gemini`, `foundry`, `azure-openai`, `cloudflare`, `ollama`, `vllm`,
`llama-cpp`, and `system-one`. The [`evidence assess`](../../reference/evidence-assess.md)
reference lists each provider's default model, endpoint, and credential environment
variable. Pass `--api-key-env` to read the key from a different variable. Credentials are
sent in HTTP headers and are kept out of the archived run.

Claims that cite the exact same text are grouped into a single request, with one question
per claim. `--questions-per-request` limits the size of a group (default 16), `--jobs`
sets the number of concurrent requests in flight (default 4), and `--timeout` sets the
per-request deadline in seconds (default 120).

Split compound claims when assessing them. A claim such as "Erin scored the most points,
11" makes two separate statements: a `partial` label tells you that one of them lacks
support, but not which one. If you need to know, make each statement its own claim and
assess them separately.

## Assessment Records

Results are written to an *assessment record* next to the evidence file. It has the same
name with `.evid` replaced by `.asse`, so the summary's record is
`reports/summary.md.asse`. For each run, this JSON file records:

- The run ID
- The claims assessed
- The exact versions and ranges of the claim text and citations sent
- The results, including all four probabilities and the provider's confidence where
  available

A run covering several evidence IDs uses the same run ID in every record it writes.

An assessment record isn't a certificate. It doesn't prove that a claim is correct, and
nobody should treat it as a seal of approval. Instead, it records how one assessment was
performed: what was asked, about which versions, of which model, and what came back.
Anyone with a public record and archive can inspect and repeat its requests.

The complete run is archived in the project's object store, including the original request
and response bodies, the endpoint, the requested and returned model identifiers, and any
request IDs the provider returned. A run is public when all its captured inputs are public. Git or Ledger synchronization can
share a public run. Confidential results in the sidecar are sealed, and replay requires
the local archive and its project key.

## Replaying a Run

`evidence assess replay` resends every request from a recorded run using the original
grouping and model, and appends the new results to the assessment records:

```sh
evidence assess replay summary sha256:RUN_DIGEST
```

`RUN_DIGEST` is a run ID from an assessment record. For a custom endpoint, pass the
original URL again with `--endpoint`.

Replay answers the question "would the same request get the same answer today?" It
doesn't assess anything new—if the claim or its sources have changed since the run, run
`citation-correctness` again. Expect some variation: providers can return different
probabilities for the same request, and a hosted provider must still support the recorded
model.

## Exit Status

`citation-correctness` exits with status 1 when the API refuses a request, a request
fails, or a response lacks a valid probability distribution. It records the outcome and
any response before exiting. Problems with the input, configuration, or object store exit
with status 2.

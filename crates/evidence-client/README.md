# evidence-client

Use `evidence-client` from a Rust program to open an Evidence project, inspect or update it,
and call extensions registered by that program. Add `evidence-client` to the program's Cargo
dependencies and add the crates for any extensions it uses.

## Work with a project

Pass a project directory or a directory inside it. `Client` exposes typed methods for status,
updates, pinning, reproduction, branching, history, diffs, configuration, and peer synchronization.

```rust,no_run
use evidence_client::{Client, SyncOptions, UpdateOptions};

fn main() -> evidence_client::Result<()> {
    let client = Client::new("my-project");
    let report = client.update(&UpdateOptions::default(), &SyncOptions::default())?;
    println!("{} command runs", report.runs.len());
    Ok(())
}
```

Use `snapshot()` for the discovered knowledge, template documents (including empty ones),
branches and configuration. Use `checked_statuses()` for a complete inspection with diagnostics
and distributed findings, or `status()` for issues only. A positive `pending_adoptions` count
means inspection must wait for recovery. No subject has been checked in that report.

## Register and call an extension

Implement Core's `Extension` trait with the request, response, and error types for the operation.
Register implementations directly on a `Client` via `register` (returning a typed
`ExtensionHandle`) or `register_named` (for name-based dispatch via `call_named`). Each call
receives the client's directory.

```rust,no_run
use std::path::Path;
use evidence_client::{Client, Error, Extension};

struct KnowledgeCount;

impl Extension for KnowledgeCount {
    type Request = ();
    type Response = usize;
    type Error = Error;

    fn call(&self, directory: &Path, (): ()) -> Result<usize, Error> {
        Ok(Client::new(directory).snapshot()?.knowledge.len())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = Client::new("my-project");
    let count = client.register(KnowledgeCount);
    println!("{} pieces of knowledge", client.call(count, ())?);
    Ok(())
}
```

A handle belongs to the client that issued it. `call` returns
`Result<E::Response, ExtensionCallError<E::Error>>`. Handle `ForeignHandle` separately from
`Failed(error)` if the caller needs to distinguish dispatch from an implementation failure.
`call_named` checks the request, response and error types. It reports `InterfaceMismatch`
for an incompatible registration and `NotRegistered` for an absent name. A named call and
a handle call reach the same instance.

| Extension implementation | Request | Response |
|---|---|---|
| `evidence_assess::Assess` | `AssessRequest` for `Verify`, `Decision`, `Coverage` or `ReadReport` | `AssessReport` for that operation |
| `evidence_graph::Graph` | `GraphRequest` with optional GQL query | `GraphView` with `.report` for data and `.render_text()` for display |
| `evidence_wiki::WikiExtension` | `()` | `Wiki` for searching, browsing, exporting, and serving the selected project |
| `evidence_daemon::Daemon` | Listen address as `String` | `()` when the foreground server returns |
| `evidence_completions::Completions` | `Shell` | Completion script as `&'static str` |

Rust registrations are local to each client. At the command line, `evidence NAME` registers a
process adapter for the `evidence-NAME` executable on `PATH` for that invocation.

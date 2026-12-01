# evidence-client

Use `evidence-client` from a Rust program to open an Evidence project, inspect or update it,
and call extensions registered by that program. Add `evidence-client` to the program's Cargo
dependencies and add the crates for any extensions it uses.

## Work with a project

Pass a project directory or a directory inside it. `Client::project()` opens a Core `Project`
with typed methods for status, validation, updates, pinning, history, and peer synchronization.
The client also provides `initialize`, `clone_peer`, `status`, and `graph` for the corresponding
operations used by the CLI.

```rust,no_run
use evidence_client::{Client, core::UpdateOptions};

fn main() -> evidence_client::core::Result<()> {
    let client = Client::new("my-project");
    let mut project = client.project()?;
    let report = project.update(&UpdateOptions::default())?;
    println!("{} production runs", report.runs.len());
    Ok(())
}
```

## Register and call an extension

Implement Core's `Extension` trait with the request, response, and error types for the operation.
Register the implementation under a name on a client. The name identifies the registration and
the type parameter selects the matching Rust interface. Each call receives the client's directory.

```rust,no_run
use std::path::Path;
use evidence_client::{Client, Extension, core::{Error, Project}};

struct PairCount;

impl Extension for PairCount {
    type Request = ();
    type Response = usize;
    type Error = Error;

    fn call(&self, directory: &Path, (): ()) -> Result<usize, Error> {
        Ok(Project::open(directory)?.pairs().len())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new("my-project");
    let mut extensions = client.extensions();
    extensions.register("pair-count", PairCount)?;
    println!("{} pairs", extensions.call("pair-count", ())?);
    Ok(())
}
```

| Extension implementation | Request | Response |
|---|---|---|
| `evidence_assess::Assess` | `AssessRequest` for evaluation, replay, or sidecar migration | `AssessReport` with the recorded run or migration count |
| `evidence_wiki::WikiExtension` | `()` | `Wiki` for searching, browsing, exporting, and serving the selected project |
| `evidence_daemon::Daemon` | Listen address as `String` | `()` when the foreground server returns |
| `evidence_completions::Completions` | `Shell` | Completion script as `&'static str` |

Coverage, usage, and requirement reports are available on the Core `Project`. Rust registrations
are local to each client. At the command line, `evidence NAME` registers a process adapter for
the `evidence-NAME` executable on `PATH` for that invocation.

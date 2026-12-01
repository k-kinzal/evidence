# Distributed Workflows

Every Evidence project can act as both a node and a hub. It can fetch from any peer it
can reach, and any project that can reach it can fetch from it. This section describes
three common ways to organize a team, along with their strengths and trade-offs. You can
pick one or mix elements of several.

Before looking at them, recall the pieces each arrangement is built from:

- A **remote** is a name and URL in a project's configuration, `remote.<name>.url`.
- `evidence update` fetches from *every* remote and then decides what to apply.
- `evidence push` sends the current branch's records to *one* remote.
- A **bare peer**, optionally served by **the daemon**, holds records without a working
  copy.
- `branch.<name>.remote` limits which remote can advance a branch in your project.
- `[extensions.daemon.write]` limits who can push which branch to a daemon.

The workflows differ only in how these pieces are combined.

## Centralized Workflow

The simplest arrangement has one shared peer. Everyone clones from it, pushes to it, and
updates from it.

```mermaid
flowchart TB
  shared[("shared (bare peer)")]
  ana["Ana"] <--> shared
  ben["Ben"] <--> shared
  carol["Carol"] <--> shared
```

*Figure: Centralized workflow. Each working copy has one remote, `origin`.*

If you're coming from Git or Subversion, one detail behaves differently here. In Git, when
two people change the same branch, the second push is rejected until that person merges.
Evidence never rejects a push for that reason. Both pushes succeed, and the peer holds
both versions side by side. The next person to update integrates them in their own
project: if the changes can be combined, Evidence records a merge; if not, it records a
conflict for someone to resolve. Either way, the integration is itself a record, and it
reaches everyone else on the next push.

That makes the centralized workflow forgiving: nobody is ever blocked from sharing their
work. The trade-off is that integration happens wherever someone updates first, and every
member needs write access to the shared peer. [Contributing to a Project](contributing.md)
walks through this workflow with both a merge and a conflict.

## Integration-Manager Workflow

In many projects, one person or a small group decides what reaches the main line. In
Evidence, you set this up with a served bare peer whose daemon accepts topic branches from
contributors but blocks direct pushes to `main`:

```toml
[extensions.daemon]
receive = true

[extensions.daemon.write]
main = []
"*" = ["192.168.10.0/24"]
```

Contributors clone over TCP, record their work on a branch, and push the branch. The
maintainer fetches the branch, reviews it, merges it into `main` in their own working copy,
and pushes `main` to the bare peer through the filesystem, where the daemon's rules don't
apply. Everyone else then updates `main` from the daemon.

```mermaid
flowchart LR
  carol["Carol (contributor)"] -- "push topic branch over TCP" --> d[("shared, served by the daemon")]
  d -- "update --branch" --> ana["Ana (maintainer)"]
  ana -- "merge, then push main by path" --> d
  d -- "update" --> ben["Ben"]
  d -- "update" --> carol
```

*Figure: Integration-manager workflow. Only the maintainer writes `main`.*

Contributors are never blocked: they push whenever their branch is ready, and the
maintainer integrates changes when convenient. The main line changes only after someone
has reviewed the work. [Maintaining a Project](maintaining.md) builds this exact setup.

## Peer-to-Peer Workflow

Because any project can serve as a remote, two people can also exchange records directly,
with no shared peer at all. Ben adds Ana's working copy as a remote:

```console
$ evidence config set --local remote.ana.url ../ana
Set remote.ana.url in /path/to/ben/.evidence/config.local.toml
```

From now on, Ben's updates fetch from Ana's project as well as from `origin`.

```mermaid
flowchart LR
  ana["Ana"] <--> ben["Ben"]
  ben <--> shared[("shared")]
  ana <--> shared
```

*Figure: Peer-to-peer exchange alongside a shared peer.*

This is useful for quick collaboration: grabbing a colleague's latest table before they've
pushed it, or working on a train with a laptop next to you. Keep in mind that every update
fetches from every remote. Without further configuration, a version Ana recorded locally
but didn't intend to share yet reaches Ben's `main` the next time he updates. To keep the
main line under the shared peer's control, set an upstream:

```console
$ evidence config set --local branch.main.remote origin
Set branch.main.remote in /path/to/ben/.evidence/config.local.toml
```

With this setting, records fetched from Ana are stored in Ben's project, but they advance
`main` only once they've also arrived through `origin`. Maintaining a Project shows this
in action.

## Choosing

Start with the centralized workflow—for a small team, it's all you need. Move to an
integration manager when someone needs to review changes before they reach `main`, such as
when other knowledge depends on the main line and a mistaken table would propagate into
reports. Use direct remotes for convenience, and pair them with `branch.main.remote` so
that convenience doesn't bypass review.

Whichever workflow you choose, the guarantees stay the same. No push can destroy anyone's
records, and no project adopts a version it hasn't decided to adopt.

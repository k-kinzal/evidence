# AGENTS

## Vision

The essence of `evidence` is a dependency relation that produces and maintains knowledge from its grounds. Knowledge carries its evidence—how it was generated, or what it cites—and that evidence is the dependency. Along those edges, `evidence` detects when grounds change, regenerates what it can, and flags what needs review.

`evidence` handles two types of knowledge:
- Automatically generated knowledge
- Manually generated knowledge

For automatically generated knowledge, the evidence is how it was generated. For manually generated knowledge, the evidence is the citations of the knowledge on which it was based.
It is an infrastructure that combines these two to update knowledge, update affected knowledge, and enable the handling of the most up-to-date knowledge.

## Philosophy

### Knowledge Relationships Through Evidence

Knowledge does not exist in isolation; it is connected to other knowledge through evidence. Automatically generated knowledge carries its generation method as evidence, while manually generated knowledge carries its citations as evidence, together forming a graph of knowledge.
When knowledge serving as evidence is updated, the impact propagates along the graph. evidence keeps knowledge up to date by detecting affected knowledge and continuously updating it in order of dependency.

### Knowledge Reproducibility Through Evidence

Even if you cannot receive the contents of knowledge, as long as you have the evidence, you can recreate the same knowledge. Since the evidence for automatically generated knowledge is the generation method itself, the recipient can re-fetch the input themselves and follow the same procedure to obtain the same knowledge.
Whether the recreated knowledge is identical to the original is verified by the identity of its content. Knowledge that cannot be recreated is explicitly marked as non-reproducible.

### Verification of Evidence Correctness

evidence does not prove the correctness of knowledge, because having evidence does not mean that the knowledge is correct.
Instead, it leaves a record of how the evaluation was performed as an evaluation report, allowing anyone from the outside to conduct a re-examination. An evaluation report is not a certificate guaranteeing correctness, but merely a record of the evaluation.
In addition, it allows for the mechanical detection of areas where evidence does not fully cover the knowledge or where there are evaluation anomalies. Correctness is treated not as something to be guaranteed, but as something to be continuously verified.

### The Foundation Supporting Evidence

The foundation is the data model followed by evidence records. All operations performed by evidence are expressed on top of this model. Storage destinations and communication methods exist to realize this model and can be replaced.
The foundation does not interpret the meaning of records. It handles only the structure of connections between records. What to record, where to start confidentiality, and how to resolve discrepancies are decided by evidence.

#### Decentralization

Each participant holds records locally and can record and update them even without connecting to other participants. Participants synchronize by transferring records between each other, but transferring only adds records; it does not overwrite or delete the other party's records.
Participants can also choose to hold only the necessary records and their dependencies. A participant holding everything can be placed at the center, but even if a center is placed, the basis of correctness lies in the records themselves, not in the center.
There are also records whose content cannot be transferred. Even in such cases, the existence and structure of the record are transferred, and the inability to restore the content is explicitly marked in the record.

#### Identity

Records are identified by their content. Because IDs are calculated from the content, the same content results in the same ID on anyone's local system, and different content results in a different ID.
IDs are not affected by how they are saved. Whether saved split into parts or encrypted, the ID is determined by the original content. Aggregated content like a directory is determined by the IDs of its constituent content, and identical compositions result in identical IDs.
Therefore, even without trusting the entity holding the record or the path through which it was transferred, you can verify whether the received content matches the ID.

#### Immutability

Once recorded, things do not change. Because the content pointed to by an ID will not be rewritten later, the target pointed to by evidence does not move either.
All changes are expressed by adding new records. Updating, reverting to past versions, and deleting do not rewrite existing records, but rather add records representing those actions.

#### Atomicity

Records adopted together are either fully reflected or not reflected at all. Even if a single adoption spans multiple records or files, no partial reflection will occur.
An adoption that stops midway changes nothing if it is before the reflection is committed; if it is after commitment, it will be fully reflected in the next operation. Even if restoration fails, the local content remains as it was originally.

#### History

History is held per identifier, not for the repository as a whole. A record points to the immediately preceding record of the same identifier as its parent, and that sequence forms a history.
Because the parent is also pointed to by an ID, rewriting the past changes all subsequent IDs, making it impossible to hide tampering. The timestamp and creator of a record are merely self-reported, and the sole basis for order is the connection to the parent.
Histories can branch, and separated histories can merge into one. Discrepancies are not discarded but recorded as conflicts, and their resolutions are also left as records. What to accept and how to advance history is decided by the receiving side.

#### Security

As security, even when records are shared, the content must not be passed to those to whom it should not be passed. It maintains content confidentiality by preventing the original content from leaking not only from the confidential content itself, but also through records derived from that content.

The structure and content of records are handled separately. Structures such as connections between records are published, while content can be kept confidential.
Confidentiality propagates along the graph. Records depending on confidential records are kept confidential, and records with unknown dependencies are also treated as confidential. Confidentiality can only be removed for records whose dependencies are all public.
Confidential content can only be opened by those who possess the key or those who possess the content of its dependencies itself.

## Architecture

`evidence` consists of Core, Ledger, Client, CLI, and Extension.

```mermaid
flowchart TB
    cli["evidence CLI"]
    client["evidence-client"]
    subgraph ext["extension"]
        assess["assess"]
        wiki["wiki"]
        more["..."]
    end
    evidence["evidence"]
    ledger["ledger"]
    cli --> client
    client --> evidence
    client -. invokes registered implementations .-> ext
    ext --> evidence
    evidence --> ledger
```

- **Core**: A library that treats knowledge as a graph by connecting it with evidence, providing mechanisms for updating and reproduction. All records are expressed on top of the Ledger.
- **Ledger**: The decentralized data model mechanism supporting Core. It is responsible for record identity, immutability, history, synchronization among participants, and confidentiality, without interpreting the meaning of records. Although called a ledger, it does not perform consensus; what to accept is decided by the receiving side.
- **Client**: The Rust interface for applications to access Core and call Extensions. Each client holds the implementations its caller registers and supplies the selected directory when it invokes one.
- **CLI**: The `evidence` command uses the Client for built-in operations and dispatches other command names to Extensions. It owns argument parsing, terminal output, and the adapter for executable Extensions.
- **Extension**: An independent implementation of the Extension interface defined by Core. Extensions use Core to work with evidence records.

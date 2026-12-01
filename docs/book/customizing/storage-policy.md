# Storage Policy

A policy specifies where an accepted snapshot can be stored and who can recover its bytes.

## The Rule: Content Must Not Leak

The default in a confidential project is encrypted storage. A public snapshot requires an explicit publication decision. Inputs, citations and the list definition of a member all participate in dependency checks.

## Declaring Knowledge Shareable

Set `[storage] encryption = false` on the definition that may be shared. A receiving participant can restore the accepted plaintext from the shared manifests.

## When Private Data Flows Downstream

If a cited or consumed version is private or has unknown storage, publishing the derived snapshot fails. The project retains its existing adoption.

## Keeping Derived Knowledge Private

Set `encryption = true` or use the confidential project default. The default recovery grant seals the content for holders of the project key.

## What Local-Only Means in Practice

Set `grant = "local_only"` under `[storage]` to keep confidential content at its originating worktree. Other participants can see the record and its reason for unavailable content.

## Choosing a Policy

Choose publication and recovery independently. Use `project_key` for confidential notes and guessable inputs. An explicit `high_entropy_inputs` grant allows recovery from the exact input bytes.

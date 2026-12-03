---
rfc: 0006
title: The Capability Registry resolution surface and the alias binding model
status: accepted
author: x1zz
created: 2026-12-03
owning-document: docs/04-capability-model.md
---

# RFC 0006 · The Capability Registry resolution surface and the alias binding model

## Summary

This RFC fixes how a Capability is **referenced and resolved**. AIR references a
Capability by its **Capability ID** — the qualified name a Manifest declares
(`csv.reader`); the **Registry** is the authority that says which Capability IDs
exist and gives each a stable handle. An **alias** is a workspace-local name
declared in AIR (`capability csv.reader as reader`); it is not a second Capability
identity and carries no version or compatibility meaning. Resolution is a
validation-time, **fail-closed** step in the resolver layer, and the lowered plan
carries handles only. A Registry change does not mutate an existing Workspace.

This settles the "Registry's query surface over manifests (structured queries,
#75)" that [RFC 0004](0004-manifest-schema-and-compatibility.md) left open, and
the resolver seam that AIR plan lowering depends on
([06-adaptive-compiler.md](../06-adaptive-compiler.md)).

## Motivation

[RFC 0004](0004-manifest-schema-and-compatibility.md) froze the Manifest's logical
structure and the Capability compatibility relation, but deferred the Registry's
query surface (#75). The compiler already lowers a `plan extend` through a resolver
seam with two questions — resolve a dotted Capability ID, resolve an alias
([06-adaptive-compiler.md](../06-adaptive-compiler.md)) — but the specification
does not say:

- what an alias is, and where it lives;
- where the Capability-ID → handle mapping lives;
- which layer rejects an unresolved reference or a conflicting alias;
- how resolution reaches the composition-change plan;
- whether a Registry change advances a Workspace version.

Without those, two implementations would invent two models, and one would become
the de-facto standard.

## Guide-level explanation

A Capability is **referenced** by its qualified **Capability ID** — the identity a
Manifest declares and AIR binds. The **Registry** is the authority for which
Capability IDs exist; it gives each registered Capability a stable internal
**handle**, and AIR-derived plans are expressed over handles.

An **alias** is the local name a Workspace binds a Capability to
(`capability csv.reader as reader`). It is a name in that Workspace's AIR source,
not a second Capability identity: it resolves to a Capability ID, and the
Capability ID resolves to a handle. A plan that says
`replace reader with csv.fast_reader` reads the base Workspace's alias `reader`,
the Registry's Capability ID `csv.fast_reader`, and produces a composition change
over handles. Nothing at runtime guesses a name.

## Reference-level explanation

### 1 · How AIR references the Registry

AIR MUST NOT name the Registry. A Capability is referenced by its **Capability
ID**, a qualified name (`csv.reader`), which is the identity its Manifest declares
([RFC 0004](0004-manifest-schema-and-compatibility.md), §2). The Registry is the
lookup authority behind that identity; it is never a value in AIR.

The Registry **MUST** maintain, for each registered Capability ID, a stable
**handle** — the internal Capability identity a lowered plan carries. The handle
is stable for the lifetime of the registry entry. The Stage 0 allocation, reload
and persistence rule is frozen in [04-capability-model.md](../04-capability-model.md):
handles are assigned sequentially in registration order, the handle map is not
persisted, and a reload re-derives the handles deterministically from the same
registration order.

Registering a Manifest for a software ID that is already present is a **Manifest
update**: the superseding Manifest becomes the software ID's **current** Manifest
and the registry **re-indexes** its provided Capabilities. A Capability ID the
update retains keeps its handle; one it drops is **removed from resolution** and its
handle is **retired, never reused**; one it introduces takes the next handle. The
registry does **not** judge compatibility (RFC 0004 §5) — a changed declaration
keeps the Capability ID's identity and handle, and the Resolver judges the new
declaration at the next resolution. The registration sequence is what a reload
replays.

The Stage 0 resolution surface is deliberately minimal: **resolve a Capability ID
to its handle, and index each Manifest's provided Capabilities by Capability ID.**
The structured discovery surface a model queries (#75, tool calling) is a later
addition and MUST NOT change this resolution result.

### 2 · The alias binding model

An **alias** is a workspace-local name declared in AIR — `capability
<capability-id> as <alias>` in a workspace, or `add capability <capability-id> as
<alias>` in a plan ([RFC 0003](0003-air-grammar-and-type-system.md)). It:

- binds exactly one **Capability ID**;
- is stored with the Workspace's **AIR source**, part of its software
  configuration ([03-workspace.md](../03-workspace.md), #93);
- carries **no version, contract or compatibility meaning** — those belong to the
  Capability ID and its Manifest, never to the alias;
- is **not known to the Registry**. The Registry resolves Capability IDs, not
  aliases; the two namespaces are distinct.

A `replace <alias> with <capability-id>` resolves the alias against the **base
Workspace's** AIR source and the Capability ID against the **Registry**.

### 3 · Resolution and failure

Resolution is a validation-time step, **fail-closed**:

- A Capability ID in AIR MUST resolve against the Registry; an alias MUST resolve
  against the base Workspace's AIR source.
- An **alias MUST be unique within its scope** (one AIR document — a workspace or
  a plan). A duplicate alias in one scope is a validation error.
- An unresolved Capability ID or alias is an error with a diagnostic; resolution
  MUST NOT proceed on an assumption
  ([04-capability-model.md](../04-capability-model.md)).
- Resolution happens during AIR validation — the dependency check (step 3 of
  [05-adaptive-ir.md](../05-adaptive-ir.md)) and plan lowering — **before** the
  plan reaches the runtime. The runtime MUST NOT invent a mapping.
- The Registry MUST NOT resolve an alias, and the base Workspace MUST NOT resolve
  a Capability ID.

### 4 · How resolution reaches the plan

The lowered plan (`AdaptationPlan`) is expressed **over handles only**:

- `add capability <id> as <alias>` lowers to `PlanOp::Bind(handle(<id>))`;
- `replace <alias> with <id>` lowers to
  `PlanOp::Replace { from: handle(alias), to: handle(<id>) }`.

The plan carries **no names, aliases, versions or manifests**. Aliases and
Capability IDs are resolution-time inputs; the plan carries the resolved handles.
The alias bindings a change introduces live in the Workspace's AIR source, which
the compiler reads to resolve a later plan's `replace <alias>`.

### 5 · A Registry change and the Workspace version

A Registry change — registering or updating a Manifest — **MUST NOT by itself
change any Workspace's version or composition.** A Workspace pins the resolved
Capability it bound: its handle and, per #93, the integrity of its Capabilities in
the manifest of hashes. A Registry change alters only what a *future* resolution
finds.

Adopting a different Capability is an explicit composition change — a plan applied
through the transaction
([10-adaptation-transactions.md](../10-adaptation-transactions.md)) — and only
that advances the **software-configuration** part of the version, at commit. The
concrete increment policy remains the apply-stage decision.

## Drawbacks

- Two namespaces (Capability IDs and aliases) are more to reason about than one.
  The separation is what keeps an alias from becoming a hidden Capability identity
  and what lets a Workspace rename a binding without a registry change.
- Pinning a Workspace against Registry change means a Workspace does not silently
  pick up an updated Capability. That is the intended fail-closed behaviour; the
  cost is that adopting an update is explicit.

## Rationale and alternatives

- **Let AIR name the Registry.** Rejected: AIR declares composition, not where a
  Capability is stored. The Registry is the lookup behind a Capability ID, not a
  value AIR carries.
- **Make an alias a second Capability identity.** Rejected: it would let two names
  for one Capability diverge, and would move version and compatibility meaning
  onto a name that is only a binding.
- **Resolve aliases in the Registry.** Rejected: aliases are per-Workspace, while
  the Registry is shared. The Registry MUST stay workspace-independent.
- **Carry names in the plan and resolve at runtime.** Rejected: it moves a
  semantic step into the runtime and makes an unresolved name a runtime guess
  instead of a compile error
  ([06-adaptive-compiler.md](../06-adaptive-compiler.md)).
- **Let a Registry change advance a Workspace.** Rejected: it would mutate a
  Workspace without a transaction, contradicting #67 and #93.

## Unresolved questions

- **Resolved (Stage 0, [04-capability-model.md](../04-capability-model.md)).**
  Handle allocation is sequential in registration order; the handle map is not
  persisted, and a reload re-derives the handles deterministically from the same
  registration order. A plan is valid only against the registry instance that
  produced it.
- **Resolved (Stage 0, [04-capability-model.md](../04-capability-model.md)).**
  A Manifest update supersedes the software ID's current Manifest and re-indexes
  the provided Capability set; a dropped Capability ID is removed from resolution
  and its handle retired, never reused. The registry does not judge compatibility.
- The Registry's structured discovery surface (#75, tool calling) and its query
  language.
- The Registry's persistence and indexing layout — the concrete layout of the
  persisted Manifests, not the (unpersisted) handle map
  ([03-workspace.md](../03-workspace.md), #91, #93).
- How a Workspace records its pinned Capability integrity in the manifest of
  hashes (#93).

## What this updates

- [04-capability-model.md](../04-capability-model.md) — the Software Registry
  section gains the resolution surface and the alias binding model.
- [03-workspace.md](../03-workspace.md) — the software configuration records the
  Workspace's AIR source (its aliases) and pins the resolved Capabilities.
- [05-adaptive-ir.md](../05-adaptive-ir.md) — a Capability is referenced by
  Capability ID and bound to a workspace-local alias.
- [06-adaptive-compiler.md](../06-adaptive-compiler.md) — the resolver seam's two
  inputs: the Registry (Capability IDs) and the base Workspace (aliases).
- [10-adaptation-transactions.md](../10-adaptation-transactions.md) — the plan
  carries handles; resolution happens in the compiler.
- [16-open-questions.md](../16-open-questions.md) — records #98 and closes the
  RFC 0004 open question on the Registry query surface.
- [17-adr.md](../17-adr.md) — adds the Registry resolution decision.
- [rfc/README.md](README.md) — lists this RFC.
- [vision.ko.md](../vision.ko.md) — records the decision in the Korean master.

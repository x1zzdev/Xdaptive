# 04 · Capability model

For the OS to understand and combine software, each piece must describe what it
provides in a standard form. This document defines two things: the **Capability**
(the unit of functionality) and the **Software Manifest** (how a piece of
software declares its Capabilities and the conditions of their use).

## Capability

A **Capability** is a single executable unit of functionality. It is the atom of
composition: the Workspace is built from Capabilities, the resolver finds
Capabilities, and the compiler lowers Capabilities into execution.

Example — a data-analysis program might provide:

- CSV Reader
- Data Filter
- Statistical Analysis
- Correlation Analysis
- Chart Renderer
- Export

A Capability declares:

- a unique ID
- a description of what it does
- input and output types
- dependencies on other Capabilities
- the conditions under which it may run
- the permissions it needs
- its resource requirements
- UI extension points
- its API or IPC interface
- compatibility information

**Capability is the atom of composition.** A **Module** is an implementation
grouping (how Capabilities are packaged in code), and a **Component** is a
deployment grouping (how they are isolated and shipped). Both are sub-concepts;
neither is the unit the resolver, AIR or the Workspace reason about. This is
settled ([16-open-questions.md](16-open-questions.md), #64).

### Implementation language

A Capability's identity is **implementation-language independent**
([16-open-questions.md](16-open-questions.md), #70). Its **Module** may be
written in any language — Rust, the project's bytecode, Xz, or another — as long
as it conforms to the [Module ABI](07-execution-model.md). No language is a
mandatory dependency of the core architecture, and Stage 0 validates the design
with its own bytecode path alone. A language-specific toolchain (for example Xz)
integrates through an **independent adapter**; the `.xzint` interface format may
be reused through that adapter, not adopted directly as the manifest.

### Type rules

The type system is AIR's ([05-adaptive-ir.md](05-adaptive-ir.md)). The rules that
govern a Capability's types are settled (#14, #15, #16, #18):

- Every Capability input and output MUST have a declared type.
- **Nominal typing is the default.** A connection is decided by name and explicit
  declaration, not by shape. Two Capabilities may both accept a number while
  meaning different things; equal structure is not equal meaning. Structural
  compatibility is an explicit opt-in, not the default.
- A connection is valid only when the **type, the semantic contract, the
  preconditions and the postconditions** all agree. Type agreement alone is not
  enough.
- Data passes as **value, reference or streaming**; copying GB-scale data is
  prohibited.
- Where a Capability wraps external software whose types are not known
  statically, the type MUST be recorded in its manifest as an external type with
  a declared encoding.
- The relation MUST be checkable statically, before execution, wherever
  possible.

At Stage 0 the contract part of this rule is a **declaration only**: the
structural representation of preconditions and postconditions is defined, but
enforcement is deferred to Stage 3
([RFC 0002](rfc/0002-stage0-execution-contract.md)). Type and connection
checking still apply. The concrete type grammar and the nominal/structural
compatibility rules are frozen in
[RFC 0003](rfc/0003-air-grammar-and-type-system.md); the relation that combines
type, contract and the versioned dimensions is frozen in
[RFC 0004](rfc/0004-manifest-schema-and-compatibility.md).

## Permissions

A Capability **declares** the permissions it needs; the runtime **grants and
enforces** them ([09-security-model.md](09-security-model.md), #19, #33). The
declaration is part of the manifest, and a Capability that uses a permission it
did not declare MUST fail validation. Permissions are fine-grained — file read,
write, create and delete, directory scope, and network destination and
direction — not a single "file access" or "network access" flag.

## Software Manifest

A **Software Manifest** describes what a piece of software provides and the
conditions of use. The OS resolves against manifests.

A Manifest is **static and pre-execution**: it describes a software unit as it
is declared, before any task binds it. It is the unit the [Software
Registry](#software-registry) stores and the [Capability
Resolver](#capability-resolver) queries.

The Manifest is the **authority for a Capability's interface**. A Capability is
declared once, in its Manifest; AIR binds a Capability by identity and checks a
connection against that interface, and MUST NOT restate its types, permissions or
resources as a second declaration.

### What the Manifest is responsible for

- **Software identity** — a stable software ID, a name and a version.
- **Provided Capabilities** — the list, and for each Capability its ID, its
  description, and its **interface**: input and output types, dependencies, the
  permissions it needs, its resource requirements, UI extension points, and its
  API or IPC interface.
- **The Capability's contract** — the preconditions and postconditions that
  belong to the Capability (#18). A `requires`/`ensures` written in an AIR
  Capability body is the contract at the binding, checked against the
  Capability's declared contract ([05-adaptive-ir.md](05-adaptive-ir.md)).
- **Implementation binding** — which Module implements each Capability, the
  Module's declared ABI version range (#88), and the implementation language. The
  language is metadata, not identity (#70).
- **Compatibility values** — the Capability version and the Capability's state
  schema version, recorded where the one compatibility matrix reads them (#85).
- **Adaptation declaration** — the adaptation level the software supports, its
  side-effect declaration (idempotent or compensable) and its safe points for
  cancellation and swap (#81, #89, #90).
- **External types** — where a Capability wraps external software whose types are
  not known statically, the type and its declared encoding.
- **Provenance and integrity** — the manifest's origin and an integrity reference
  (BLAKE3, #91), and whether the manifest is **declared** or **inferred** and at
  which fidelity (#94). An inferred manifest MUST be distinguishable from a
  declared one.

### What the Manifest is not responsible for

- **Composition.** Bindings, connections, gates, panels, ordering, and the
  permission set a task requires belong to AIR
  ([05-adaptive-ir.md](05-adaptive-ir.md)). The Manifest says what a Capability
  offers; AIR says how Capabilities are wired for a task.
- **State data and versions.** A Capability's state, snapshots, checkpoints and
  the manifest-of-hashes Workspace version belong to the Workspace and the
  runtime ([03-workspace.md](03-workspace.md),
  [07-execution-model.md](07-execution-model.md)). The Manifest declares the state
  schema version, never the state itself.
- **Permission grants.** The Manifest **declares** the permissions it needs; the
  runtime **grants and enforces** them
  ([09-security-model.md](09-security-model.md), #71).
- **Implementation code.** Bytecode or a native binary lives in a Module; the
  Manifest references it by integrity hash, it does not contain it.
- **Live execution state.** Handles, trace context and in-flight state belong to
  the runtime.

The Manifest is **not** the `.xzint` interface format; `.xzint` may be reused
through an adapter, never adopted directly as the manifest (#70).

### Logical structure

The Manifest's logical structure is frozen by
[RFC 0004](rfc/0004-manifest-schema-and-compatibility.md) (#96): named groups
for **software identity**, **provenance** (origin, integrity, and declared
versus inferred), **provided Capabilities**, and an **extension area** reserved
for metadata that is not required for resolution.

**Stage 0 status:** the reference implementation's `Manifest` stores only the
software identity and its provided Capabilities. The **provenance** and
**extension area** groups are the target design and are not yet in the struct:
their fields depend on the integrity mechanism (below), which is not yet chosen.

Each provided Capability declares the facts the Resolver and the compiler need:
its **Capability ID** (a qualified name, the identity AIR binds to), a
description, its **Capability version**, its **interface** (input and output
ports, each with an AIR type), its **dependencies**, its **declared
permissions**, its **resource requirements**, its **contract**, its **state
schema version**, its **adaptation declaration**, its **implementation
binding** (the Module, the implementation language, and the ABI range), its **UI
extension points**, and its **API/IPC interface**.

A Capability's **UI extension points** declare how it attaches to the interface
layer ([02-architecture.md](02-architecture.md), #100): zero or more named
surfaces, each with a **kind** from the closed Stage 0 set — `panel` or
`control`. AIR's interface composition names the panels and binds Capabilities to
them ([05-adaptive-ir.md](05-adaptive-ir.md)); the validator matches the two — a
Capability a panel places MUST declare a `panel` extension point with the panel's
name — and the UI Composition Layer decides which panels are shown; the extension
point tells it what a Capability can render. A `control`-kind extension point is
declared but not placed at Stage 0, because Stage 0 AIR has no construct that
places a control ([RFC 0007](rfc/0007-ui-composition-layer-contract.md)). The
**API/IPC interface** declares
how the Capability is called: a **mode** — `in-process` or `ipc` — and, for
`ipc`, an optional **endpoint** descriptor. Both are declaration only at Stage 0;
the transport, protocol and endpoint encoding are not frozen here, and are the
wire format's concern (RFC 0005).

The extension area is deliberately open: analysis metadata — fidelity detail,
verification evidence, trust scores — grows there without reopening the schema,
and it MUST NOT change the resolution result. The concrete field spelling, order
and encoding are a wire concern, settled by RFC 0005.

## Software Registry

The registry stores manifests and makes them queryable. A Capability is resolved
against the registry, never against a hard-coded list.

A Capability is referenced by its **Capability ID** — the qualified name its
Manifest declares (`csv.reader`) — and the registry resolves that ID to a stable
internal **handle**, the identity a lowered plan carries
([06-adaptive-compiler.md](06-adaptive-compiler.md)). AIR never names the registry;
it names a Capability ID, and the registry is the lookup behind it. The Stage 0
resolution surface is exactly that lookup; the structured discovery surface a model
queries (#75) is a later addition and MUST NOT change the resolution result.

**Stage 0 status:** the reference implementation provides only this raw lookup —
`resolve_capability` returns the handle or nothing. The compatibility judgment,
the resolution result, and the limitation/adapter record are the target design and
are not implemented; the judgment is a **separate seam** from the lookup
([RFC 0004](rfc/0004-manifest-schema-and-compatibility.md)).

**Stage 0 handle allocation.** The registry assigns a handle to each Capability ID
**sequentially**, in the order its Manifest is registered, starting at one;
registering a Capability ID that is already present keeps the existing handle
rather than allocating a new one. The handle is **local to a registry instance**: it
is the key a lowered plan uses inside the running registry, **not** a persistent
Capability identity. The Capability ID — the qualified name — is the identity; a
handle MUST NOT be persisted, serialized or carried across an ABI as a Capability's
identity, and the same Capability ID may receive a different handle in another
registry instance.

**Stage 0 handle reload and persistence.** The handle map is **not persisted**. A
registry is rebuilt on each load by re-registering its Manifests in the same
registration order, and the handles are **re-derived deterministically**: the same
registration order over the same Manifests yields the same handles. This guarantee
is limited to an unchanged registration order — a different order MAY yield
different handles, and cross-order stability is not promised. A lowered plan is
therefore valid only against the **registry instance that produced it**: after a
registry is rebuilt, the handles a previous plan carries are neither guaranteed
valid nor reusable, so the plan is re-resolved rather than replayed. The concrete
persistence layout of the Manifests and the Workspace's software-configuration
schema remain open ([03-workspace.md](03-workspace.md), #91, #93).

**Stage 0 manifest update and re-indexing.** A Manifest is registered for a
**software ID** (the stable software ID of its software identity,
[RFC 0004](rfc/0004-manifest-schema-and-compatibility.md) §1). Registering a
Manifest for a software ID that is already registered is a **Manifest update**: the
superseding Manifest becomes that software ID's **current** Manifest — the one whose
provided Capabilities the registry indexes — and the superseded Manifest stays in the
registration sequence. The registry re-indexes the provided Capability set:

- a Capability ID the current Manifest still provides **keeps its handle**;
- a Capability ID the update **drops**, so that no current Manifest provides it, is
  **removed from resolution** — a reference to it fails closed — and its handle is
  **retired, never reused**;
- a Capability ID the update **introduces** receives the next handle.

A Capability ID provided by more than one Manifest is indexed **once**, at its first
appearance. The registry does **not** judge compatibility: a Capability ID whose
declaration changes across an update keeps its identity and its handle, and whether
the new declaration connects is the Resolver's judgment at the next resolution
([RFC 0004](rfc/0004-manifest-schema-and-compatibility.md) §5,
[RFC 0006](rfc/0006-capability-registry-resolution-surface.md) §5). The reload rule
above replays the registration sequence, so an update does not break handle
re-derivation.

An **alias** is not a registry concept. An alias is a workspace-local name declared
in AIR (`capability csv.reader as reader`), stored with the Workspace's AIR source
and bound to one Capability ID; it carries no version or compatibility meaning and
is never resolved by the registry. A `replace <alias>` resolves against the base
Workspace, and the Capability ID it names resolves against the registry. Resolution
is a validation-time, **fail-closed** step: an unresolved Capability ID or alias is
an error, never a guess, and the runtime does not invent the mapping
([10-adaptation-transactions.md](10-adaptation-transactions.md),
[RFC 0006](rfc/0006-capability-registry-resolution-surface.md), #98).

A registry change — registering or updating a manifest — MUST NOT by itself change
any Workspace's version or composition. A Workspace pins the resolved Capability it
bound, so a registry change alters only what a future resolution finds; adopting a
different Capability is an explicit composition change applied through the
transaction.

The registry MUST record, for each manifest, its origin and an integrity
reference, so a manifest cannot be silently substituted. `Open question:` the
integrity mechanism (hash pinning, signing) is not yet chosen.

## Versions and compatibility

Four versioned things meet at a Capability boundary
([16-open-questions.md](16-open-questions.md), #85). Each carries a version, and a
single compatibility matrix states which combinations are valid:

| Version | Belongs to | Changes when |
|---|---|---|
| **AIR schema version** | an IR document | the AIR grammar changes |
| **ABI version** | the module ABI | the call contract changes |
| **Capability version** | a Capability's interface | its types, contract or permissions change |
| **State schema version** | a Capability's state | the state layout changes |

A load MUST check all four: the AIR document against the compiler, the module
against the ABI, the Capability against the resolver, and a restored state
against the Capability's current state schema. A mismatch is **rejected or
converted by a declared migration, never guessed**. This matrix is the one place
that defines which combinations may run; without it, four independent version
numbers multiply into an unmanageable space. The concrete Stage 0 subset is
filled in by the AIR grammar RFC and the ABI RFC.

### Capability compatibility relation

Two Capabilities meet at exactly one of four outcomes, computed by the Resolver
from their declarations, this matrix and the declared adapter set
([RFC 0004](rfc/0004-manifest-schema-and-compatibility.md), #96, #97):

- **Compatible** — they connect directly: the port types agree (nominally, or
  structurally by explicit opt-in), the contracts and pre/postconditions agree,
  the Capability versions are within the matrix, the ABI ranges intersect, and
  the declared permissions and resources are satisfiable.
- **CompatibleWithLimitations** — they connect directly, but only under a
  declared limitation the Resolver MUST record and surface, never absorb
  silently.
- **RequiresAdapter** — a direct connection fails, but a declared adapter path
  exists; the adapter is an explicit, separate path, never an implicit
  conversion.
- **Incompatible** — neither a direct nor an adapter path exists; resolution MUST
  fail closed.

The relation is **symmetric**: both endpoints must accept each other. A Manifest
**declares requirements and offers**; the Resolver **computes and owns the
judgment** and MUST NOT trust a compatibility verdict carried inside a Manifest.

## Capability Resolver

The resolver turns a task's requirements into a set of connected Capabilities:

- find the Capabilities the task needs
- check compatibility between them
- resolve dependencies
- decide execution order
- find substitutable Capabilities
- check permissions and resources

The resolver MUST fail closed: if a required Capability cannot be found, or two
cannot be proven compatible, the resolution fails with a diagnostic rather than
proceeding on an assumption. Compatibility is one of the four outcomes above; the
outcome, and any named limitation or adapter, is recorded for audit (#38).

## State

The **runtime owns the Capability state lifecycle**
([16-open-questions.md](16-open-questions.md), #74). A Capability does not own its
authoritative state; it exposes a versioned interface:

- `get_state` — export the current state,
- `set_state` — restore state.

The runtime decides when to save, where to keep, and when to restore, and it does
**not** need to understand the internal meaning of the state. This is what makes
task continuity a runtime responsibility rather than something each Capability
must provide on its own.

A state snapshot carries at least: the Capability identifier, a **state schema
version**, the state data, and integrity information. When a new Capability
cannot restore an older state version, it MUST convert or re-derive it
([07-execution-model.md](07-execution-model.md)).

State that cannot be copied into the runtime — GPU memory, a database connection,
a network socket — is held as a **managed external handle** with an explicit
recovery policy; an invalid handle requires reconnection or re-creation.

## How a Capability is produced

A Capability can come from three sources, in increasing order of adaptation
level:

1. **Declared** — the software already provides it and its manifest describes it.
2. **Composed** — existing Capabilities are wired into a new workflow (L2).
3. **Generated or reconstructed** — a new implementation is generated, or an
   existing program is analysed and a compatible implementation is produced
   (L3). See [08-software-understanding.md](08-software-understanding.md).

A Capability produced by a model MUST pass verification before it may run against
user data. See [09-security-model.md](09-security-model.md).

## Related documents

- [03-workspace.md](03-workspace.md) — how Capabilities bind into a Workspace.
- [05-adaptive-ir.md](05-adaptive-ir.md) — how bindings and connections are
  expressed.
- [06-adaptive-compiler.md](06-adaptive-compiler.md) — how a resolved
  composition becomes executable.

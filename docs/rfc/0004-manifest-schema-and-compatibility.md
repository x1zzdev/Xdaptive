---
rfc: 0004
title: The Software Manifest schema and Capability compatibility relation
status: accepted
author: x1zz
created: 2026-11-26
owning-document: docs/04-capability-model.md
---

# RFC 0004 · The Software Manifest schema and Capability compatibility relation

## Summary

This RFC freezes the **logical structure of the Software Manifest** and the
**Capability compatibility relation** for Stage 0. [04-capability-model.md](../04-capability-model.md)
already fixes the Manifest's *responsibility scope* (#95) — identity, provided
Capabilities, contracts, implementation binding, compatibility values, adaptation
declarations and provenance, and not composition, state data, permission grants or
implementation code — but says the concrete schema "is settled by RFC when the
resolver is built". The compatibility relation decides which Capabilities the
Resolver may select and connect, so it is fixed here, before the Resolver is
built. The **serialization** (field order, byte layout, encoding) is left to
[RFC 0005](0000-template.md).

The load-bearing rule is a separation of duties: **a Manifest declares its
requirements; the Resolver computes and owns the compatibility judgment.** A
Manifest MUST NOT carry a precomputed compatibility claim that the Resolver trusts.

## Motivation

Two gaps block the Resolver and the Registry.

First, the responsibility scope of #95 names *what* the Manifest is about, but not
*what it contains*. The Registry cannot store, index or query a manifest without a
logical structure, and two implementations would otherwise invent different field
sets for the same facts. The structure has to be fixed once, in the specification,
before either is written.

Second, compatibility is the central question the Resolver answers. The settled
decisions touch it from several directions — nominal typing by default (#15),
compatibility is type plus contract plus pre/postconditions (#18), the four
versioned dimensions are governed by one matrix (#85), a module declares its ABI
range and the runtime validates it (#88) — but no document states the *relation*
that combines them or *who* evaluates it. Without that, "compatible" is an opinion
rather than a checkable function, and the Resolver cannot fail closed in a
principled way.

## Guide-level explanation

A Software Manifest is a **declaration of requirements and offers**. It says what
software provides, how it can be called, and what it needs. It is not a proof of
compatibility: it does not say "I work with Capability X". Whether two Capabilities
connect is a question the Resolver answers by reading both declarations, the
declared version matrix, and the declared adapter set — never by trusting a claim
inside one manifest.

When the Resolver compares two Capabilities it reaches exactly one of four
results:

- **Compatible** — they connect directly, with no adapter and no recorded
  limitation.
- **CompatibleWithLimitations** — they connect directly, but only under a declared
  limitation the Resolver MUST record and surface.
- **RequiresAdapter** — they cannot connect directly, but a declared adapter path
  exists; the adapter is a separate, explicit path, never an implicit conversion.
- **Incompatible** — neither a direct nor an adapter path exists; resolution MUST
  fail closed with a diagnostic.

The Manifest's logical structure is fixed, but it is deliberately **open at the
edges**: the fields the Resolver needs to decide are frozen, and an extension area
is reserved for metadata that the analysis pipeline will later produce (fidelity
detail, verification evidence, trust scores) without a schema change.

## Reference-level explanation

### 1 · Manifest logical structure

The Manifest is a set of **named groups**. The group names and their meaning are
frozen; the concrete field spelling, order and encoding are [RFC 0005](0000-template.md).

| Group | Contains |
|---|---|
| **software identity** | a stable software ID, a name and a version |
| **provenance** | the manifest's origin and an integrity reference (BLAKE3, #91), and whether the manifest is **declared** or **inferred** and at which fidelity (#94) |
| **provided Capabilities** | a list; each entry is a Capability declaration (§2) |
| **extension area** | metadata not required for resolution, reserved and explicitly not frozen here |

An **inferred** manifest MUST be distinguishable from a declared one. The
extension area MUST NOT be read as part of the resolution decision: a Resolver
MUST reach the same compatibility result whether or not the extension area is
present. The extension area exists so that analysis metadata can grow without
reopening this RFC.

**Stage 0 implementation status.** The reference implementation stores only the
**software identity** and **provided Capabilities** groups. The **provenance** and
**extension area** groups are not yet in the struct; their fields depend on the
integrity mechanism, which is not yet chosen
([04-capability-model.md](../04-capability-model.md)).

### 2 · Capability declaration

Each provided Capability declares the facts the Resolver and the compiler need.
These are frozen:

| Fact | Meaning |
|---|---|
| **Capability ID** | a qualified name, the identity AIR binds to (`csv.reader`) |
| **description** | what the Capability does |
| **Capability version** | the version of its interface (the Capability dimension of the matrix, #85) |
| **interface** | input ports and output ports, each with an AIR type (#14) |
| **dependencies** | other Capabilities it needs |
| **declared permissions** | the fine-grained permissions it needs (#19, #33) |
| **resource requirements** | named resources (`cpu`, `memory`, `gpu`, `power`), amount and unit |
| **contract** | preconditions (`requires`) and postconditions (`ensures`) (#18) |
| **state schema version** | the version of the state it produces (#85) |
| **adaptation declaration** | the adaptation level, the side-effect declaration (idempotent or compensable) and the safe points (#81, #89, #90) |
| **implementation binding** | the Module that implements it, the implementation language, and the ABI range (§3) |
| **UI extension points** | zero or more named surfaces through which the Capability attaches to the interface layer; each has a name and a kind (`panel` or `control`) |
| **API/IPC interface** | how the Capability is called: a mode (`in-process` or `ipc`) and, for `ipc`, an optional endpoint descriptor |

A Capability is declared **once**, in its Manifest. AIR binds a Capability by
Capability ID and MUST NOT restate its types, permissions or resources (#95).

The **UI extension points** and the **API/IPC interface** are declaration only at
Stage 0. The interface composition in AIR names the panels and binds Capabilities
to them ([RFC 0003](0003-air-grammar-and-type-system.md)); the UI Composition
Layer decides which panels are shown, and an extension point tells it what the
Capability can render. Its **kind** is the closed Stage 0 set `panel` and
`control`. The API/IPC **mode** is `in-process` (called within the process) or
`ipc` (called across an IPC boundary); an `ipc` interface MAY carry an
**endpoint** descriptor. The transport, protocol and endpoint encoding are not
frozen here — they are the wire format's concern (RFC 0005).

### 3 · ABI requirement and support range

The implementation binding carries the **ABI requirement and support range** (#88):
the ABI versions the Module **requires** and the versions it **supports**. A version
field alone does not make a Module compatible; the runtime MUST validate the range
against the ABI it provides before running the Module, and MUST reject explicitly
when the ranges do not intersect. An adapter is a separate path (#88).

The ABI range is a property of the Module binding, not of the Capability's
identity: a Capability identity is implementation-language independent (#70), and
the same Capability may be implemented by Modules with different ABI ranges.

### 4 · Capability compatibility relation

The compatibility relation is a **function of two Capability declarations** plus
the declared version matrix (#85) and the declared adapter set. It is evaluated by
the Resolver, never asserted by a Manifest.

The relation has exactly four outcomes:

- **Compatible.** The endpoints connect directly. All of the following hold: the
  port types are compatible (nominally, or structurally by explicit opt-in, #15);
  the contracts, preconditions and postconditions agree (#18); the Capability
  versions are within the matrix; the ABI ranges intersect (§3); and the declared
  permissions and resources are satisfiable in the Workspace envelope.
- **CompatibleWithLimitations.** The endpoints connect directly, but a **declared
  limitation** applies — for example a contract that holds only within a declared
  bound, a declared state conversion, or a declared degraded mode. The Resolver
  MUST record the limitation and it MUST be visible to the caller; a limitation is
  never silently absorbed.
- **RequiresAdapter.** Direct connection fails, but a **declared adapter path**
  exists (for example a different ABI major, or an external type with a declared
  encoding). The adapter is an explicit, separate path (#88); it is not an implicit
  conversion, and the Resolver MUST name the adapter it selected.
- **Incompatible.** Neither a direct nor an adapter path exists. Resolution MUST
  **fail closed** with a diagnostic; the Resolver MUST NOT proceed on an
  assumption.

Compatibility is **symmetric**: if `A` accepts `B` as an input, `B` must accept
`A` as an output under the same rule (RFC 0003). A nominal type accepts only its
own name; a `structural` type requires the opt-in on both endpoints.

### 5 · Who owns the judgment

The Manifest **declares requirements and offers**. The Resolver **computes and
owns the compatibility judgment** and MUST reach one of the four outcomes above
from the declarations, the matrix and the adapter set alone.

- A Manifest MUST NOT contain a precomputed compatibility verdict, and a Resolver
  MUST NOT trust one if present.
- The judgment MUST be reproducible from the two declarations and the declared
  matrix and adapter set: the same inputs MUST yield the same outcome.
- The outcome and, for `CompatibleWithLimitations` and `RequiresAdapter`, the
  named limitation or adapter, MUST be recorded for audit (#38).

This keeps the Manifest honest: it states facts, and the OS decides what those
facts permit.

**Stage 0 implementation status.** The Resolver contract in this section is not
met: the reference implementation exposes only a raw Capability-ID to handle
lookup and computes no compatibility judgment. The judgment is a **separate seam**,
implemented in a later stage ([04-capability-model.md](../04-capability-model.md)).

### 6 · Boundary with RFC 0005

This RFC freezes **what is expressed and what it means**. It does **not** freeze:

- field spelling, order, alignment or byte layout;
- the encoding of a record, a type reference, a version or a version range;
- the schema identifier and presence bitmap on the wire (#87);
- the concrete wire form of the version matrix.

Those belong to **RFC 0005 · the ABI wire format**, which MUST be able to carry
every logical field frozen here. RFC 0004 MUST NOT constrain RFC 0005's encoding
choices.

## Drawbacks

- Fixing the logical structure early risks fixing a mistake, as with any early
  freeze. The mitigation is the same as the AIR grammar's: the structure grows by
  RFC, and the extension area absorbs additive metadata without a schema change.
- Four compatibility outcomes are more than a boolean. The extra states are the
  honest ones — a limitation and an adapter are real, distinct situations — and
  collapsing them into "compatible" would hide exactly what the audit needs.

## Rationale and alternatives

- **Defer the schema to the Resolver's build.** Rejected: compatibility decides
  what may run, and its shape does not depend on the Resolver's implementation, so
  deferring it buys nothing and risks two incompatible manifest dialects.
- **Let the Manifest assert compatibility.** Rejected: a declaration that proves
  its own compatibility is unauditable and cannot be reproduced by the Resolver
  from independent inputs. Requirements in, judgment out.
- **A boolean compatible/incompatible.** Rejected: it forces "requires an adapter"
  and "compatible only within a bound" into the same bucket as a direct
  connection, losing the information the Resolver, the audit log and the user need.
- **Fix the serialization here too.** Rejected: field order and byte layout are a
  wire concern that the ABI RFC owns; freezing them here would constrain RFC 0005
  for no benefit.
- **Freeze the analysis metadata now.** Rejected: the analysis pipeline is not
  built, and pinning its output shape early would block it. The extension area is
  the deliberate hedge.

## Unresolved questions

- The concrete wire encoding of the Manifest and the version matrix (RFC 0005).
- The concrete comparison rules for `CompatibleWithLimitations`: which declared
  limitations exist, and how a bound is expressed.
- The Registry's query surface over manifests (structured queries, #75).
- The analysis pipeline's extension-area vocabulary (fidelity detail, verification
  evidence, trust scores), to be fixed when that pipeline exists (#69 follow-up).
- The Stage 3 contract language: which assertions are static and which are runtime
  (#18 follow-up).

## What this updates

- [04-capability-model.md](../04-capability-model.md) — replaces the "settled by
  RFC when the resolver is built" note with the frozen logical structure and the
  compatibility relation; the document remains the authority for the Manifest.
- [08-software-understanding.md](../08-software-understanding.md) — analysis output
  populates the frozen structure and cannot assert its own compatibility.
- [16-open-questions.md](../16-open-questions.md) — records #96 and #97, and points
  #18 and #69 at this RFC.
- [17-adr.md](../17-adr.md) — adds the Manifest structure and compatibility
  decision to the Capability and Manifest section.
- [rfc/README.md](README.md) — lists this RFC.
- [vision.ko.md](../vision.ko.md) — records the decision in the Korean master.

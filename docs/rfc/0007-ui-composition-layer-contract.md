---
rfc: 0007
title: The UI Composition Layer contract and the panel binding model
status: accepted
author: x1zz
created: 2026-12-04
owning-document: docs/02-architecture.md
---

# RFC 0007 · The UI Composition Layer contract and the panel binding model

## Summary

This RFC fixes the **contract of the UI Composition Layer** — the layer between
AIR and a renderer. It defines what AIR declares about the interface (the panel
set and which Capabilities each panel places), how a panel binds to a Capability's
declared **UI extension point**, what "shown" means and who decides it, what
happens when a binding is invalid, and the **framework-independent boundary**
between the composition layer and the renderer.

It deliberately does **not** fix layout, geometry, animation or interaction. Those
are Stage 5 implementation concerns ([12-roadmap.md](../12-roadmap.md)). This RFC
fixes the seam, not the pixels.

## Motivation

[02-architecture.md](../02-architecture.md) L6 names the UI Composition Layer and
states that the UI framework MUST NOT control the OS.
[04-capability-model.md](../04-capability-model.md) (#99) freezes a Capability's
**UI extension points** — named surfaces, each with a `panel` or `control` kind —
and [05-adaptive-ir.md](../05-adaptive-ir.md) gives AIR an `interface { panel ...
}` construct and states that the validator matches a panel's Capability against a
declared `panel` extension point. The `adaptive-ir` validator implements that
single check.

Everything else about the layer is unstated, and the existing documents do not
settle it:

- what a **panel** is beyond its name — whether one panel may place several
  Capabilities, whether a Capability may be placed in more than one panel, and
  what makes two panels distinct;
- whether a panel **name** is an identity or a display label, and what happens
  when two panels share a name or one alias is placed twice;
- what **visibility** means: the documents say "the composition layer decides which
  panels are shown", but not on what input, and not whether a hidden panel is
  removed or merely hidden;
- how the layer is **composed** — which panels are present, who owns arrangement,
  and what the renderer is allowed to decide;
- how an **invalid or stale** binding is handled, and which failures are
  validation errors versus recoverable;
- the **framework boundary**: what exactly passes from the composition layer to the
  renderer, and what guarantees framework independence.

Without these, two implementations would invent two models — most likely by letting
the renderer read AIR directly, which is the outcome the framework boundary exists
to prevent. The gap blocks Stage 2 UI adaptation and leaves Stage 5 without a seam
to build against.

## Guide-level explanation

AIR declares the interface **structurally**: which panels exist and which
Capabilities each panel places.

```air
interface {
    panel "data" { viewer }
    panel "correlation" { scatter }
}
```

A Capability declares the surfaces it can fill in its Manifest. A panel placement
requires a matching `panel`-kind extension point whose name equals the panel name
(#99). A panel name is a **key**, not a caption: it binds the AIR panel to the
Capability's extension point and to the user's saved interface state. The words
the user reads are produced by the renderer, so they can be localized (#51).

The **UI Composition Layer** turns two inputs — the AIR interface composition and
the Workspace's **interface state** ([03-workspace.md](../03-workspace.md): layout,
panels, tool placement, user preferences) — into a **panel composition**: the set
of panels present, each panel's member Capabilities, and each panel's
**visibility**. It decides which panels are shown; AIR declares only which panels
exist. Hiding a panel keeps its members; it does not remove them from the
composition.

The panel composition is a **framework-independent data model**. A **renderer**
consumes it and draws it. Slint is the Stage 0 desktop renderer and egui MAY serve
developer tooling ([02-architecture.md](../02-architecture.md), #50), but neither
is named in the contract, so either is replaceable without changing AIR, the
Manifest, or the composition layer.

## Reference-level explanation

### 1 · The layers and their responsibilities

The interface stack has four parts, with one responsibility each:

| Layer | Owns | MUST NOT |
|---|---|---|
| **AIR interface composition** | the panel set and each panel's membership (which alias it places) | layout, ordering, animation, interaction, visibility |
| **Capability Manifest** | the UI extension points a Capability declares (named surfaces, each with a kind) | panel membership, which panel is shown |
| **UI Composition Layer** | the panel composition: presence, membership, placement identity, visibility | compute layout/geometry; invent a panel or a binding AIR did not declare; draw |
| **Renderer** | drawing a panel composition, input handling, localization | decide composition; control the OS |

AIR declares **existence and membership**; the composition layer declares
**presentation state**; the renderer **draws**. A layer MUST NOT take another
layer's responsibility.

Three terms MUST stay distinct, because they are owned by different layers:

- **Composition** — the structural result: which panels are present, each panel's
  members, each member's **placement identity**, and each panel's visibility. The
  composition layer owns this.
- **Arrangement** — the layout computation: a panel's order, position and size.
  This is **Stage 5** (§8). The composition layer owns the composition, and may
  expose the structural inputs an arrangement needs, but it does not compute
  geometry.
- **Rendering** — producing pixels and widgets. The renderer owns this.

"Renderer-independent arrangement" is therefore a misuse of terms: the composition
layer produces a **renderer-independent composition**, not an arrangement.

### 2 · The panel binding model

A **panel** is a named region declared in AIR. A **placement** is an alias a panel
names. The binding rules are normative:

- A panel **name** is the panel's stable identity. It MUST be used as a key, not
  as a display label: it binds the panel to a Capability extension point and to the
  interface state, and display text is a presentation concern.
- Panel names MUST be **unique within one interface composition** (one AIR
  document). Two panels with the same name are a validation error.
- A panel MAY place **zero or more** Capabilities by alias. An **empty panel** is
  permitted — a declared region with no content — and the composition layer MAY
  choose not to show it.
- Each placement MUST match a Capability that declares a **`panel`-kind** UI
  extension point whose name equals the panel name (#99). A `control`-kind
  extension point MUST NOT satisfy a panel placement.
- One alias MUST NOT be placed **more than once in the same panel**. A duplicate
  placement in one panel is a validation error.
- A Capability MAY be placed in **more than one panel**, provided it declares a
  `panel` extension point for each such panel name. The extension-point rule
  governs; there is no separate cross-panel uniqueness rule.
- Each placement is an **independent surface instance**, not a second view of one
  shared surface. A Capability placed in panel `A` and panel `B` renders into two
  distinct surfaces — its extension points named `A` and `B` — and its
  per-placement state and interaction MUST be addressable **independently**. A
  placement's identity is the pair `(panel name, alias)` (unique per the rules
  above), and the panel composition MUST expose that identity, so a later UI-state
  or interaction feature keys on the placement and MUST NOT assume two placements
  of one Capability share state.
- Placement identity and **state preservation are separate**. Two placements that
  share an identity — the same `(panel name, alias)` before and after a change —
  do **not** by themselves guarantee that prior per-placement runtime state is
  preserved. A Capability that moves from panel `A` to panel `B`, a placement that
  is removed and later re-created, and a placement whose identity is unchanged
  while the Capability's implementation is replaced are all changes whose state
  fate is decided by the adaptation's state policy, not by identity equality. The
  lifecycle and migration policy for placement state is **not** fixed here and is
  deferred to a later design; this RFC fixes only the boundary that identity
  equality is not a preservation guarantee.

A **`control`** extension point is declared but not placed at Stage 0: AIR's
Stage 0 grammar has no construct that places a control ([RFC
0003](0003-air-grammar-and-type-system.md)). Placing controls is a later addition
and MUST NOT change the panel rules above.

### 3 · Visibility, inputs and the panel composition

The composition layer computes a **panel composition** from exactly two inputs:
the AIR interface composition and the Workspace interface state. Those are its
**only** inputs; it MUST NOT read task state, data values, wall-clock time, model
output or renderer state to decide the composition. Closing the input set is what
makes the composition reproducible and testable.

The interface state's **allowed range** is presentation only:

- it MAY set a panel's **visibility** (`shown`/`hidden`) and hold presentation
  preferences (layout, ordering, tool placement);
- it MUST NOT change the **panel set** or a panel's **membership** — those come
  from AIR alone;
- it MUST NOT name a Capability, placement or extension point that AIR did not
  declare.

The resulting rules are normative:

- A panel present in AIR is part of the composition. Its **visibility** MUST be
  decided by the composition layer from the interface state, and MUST NOT be fixed
  by AIR.
- Hiding a panel MUST retain its members. Visibility is presentation state, not
  membership: hiding is not removal.
- An interface-state entry that names a panel **no longer present in AIR**, or is
  otherwise unknown, MUST be ignored (fail-soft). A stale entry MUST NOT resurrect
  a removed panel.
- Ignoring a stale entry MUST be **local**. Valid panels — their existence,
  membership and visibility — MUST be computed as if the stale entry were absent,
  and MUST NOT be affected by it. Dropping a stale entry MUST NOT hide, remove or
  reorder any valid panel.
- The composition MUST be **deterministic**: the same AIR interface composition and
  the same interface state MUST yield the same panel composition, so the layer is
  testable ([14-evaluation.md](../14-evaluation.md)).

The composition layer MUST NOT invent a panel, a placement, or a member that AIR
did not declare.

### 4 · Invalid binding and failure

Failures split by layer, because they have different correct responses:

**Validation (fail-closed, before lowering).** The interface composition MUST fail
validation — and MUST NOT lower — when any of the following holds:

- a panel name is duplicated within the document;
- an alias is placed more than once in one panel;
- a placement names an alias the workspace does not declare (the existing alias
  check);
- a placement's Capability does not declare a matching `panel` extension point
  (name or kind) — the existing check (#99).

**Composition (fail-soft).** At composition time, a stale interface-state entry
(a panel no longer declared by AIR) MUST be ignored, not raised as an error, and
the ignore MUST be **local** (§3): the valid panels are unaffected. A removed
panel is a normal result of an interface change, and the saved state that referred
to it is not a fault.

A failure to render — a renderer fault — is a renderer concern and MUST NOT change
the panel composition or the Workspace version.

### 5 · The framework boundary

- The contract between the composition layer and the renderer is the **panel
  composition**, a framework-independent data model.
- The composition layer MUST NOT depend on any renderer's types, and a renderer
  MUST NOT be the source of a composition decision. The renderer consumes the
  composition and draws it.
- A renderer MUST NOT control the OS ([02-architecture.md](../02-architecture.md)).
  Replacing a renderer (for example replacing Slint, or adding an egui developer
  view) MUST NOT require changing AIR, the Manifest, or the composition layer.
- **Accessibility and i18n** (#51, #53) are requirements on the composition layer
  and the renderer, not on AIR: the composition carries the panel and member
  identities a renderer needs to expose focus, keyboard navigation and localized
  labels, and display text MUST NOT be baked into AIR. A panel name is a key
  (§2), so the label is the renderer's to localize.

### 6 · The interface version

A change to the interface composition (the panel set or a panel's membership)
belongs to the Workspace's **interface** part and MUST NOT force a new data
version or a new software-configuration version
([03-workspace.md](../03-workspace.md), independent versioning). A recorded
interface-state change (a show/hide, a placement preference) also belongs to the
interface part. The concrete increment policy for the interface part is the
apply-stage decision, as for the software-configuration part
([RFC 0006](0006-capability-registry-resolution-surface.md), §5).

### 7 · The UI Synthesizer is a producer, not an authority

The **UI Synthesizer** ([02-architecture.md](../02-architecture.md), L4) produces
AIR interface composition — it may add, remove or recompose panels from a task's
goal and state. It MUST produce AIR that passes the same validation (§4) and MUST
NOT bypass the binding rules. It is a producer of AIR, never a second composition
authority, and a model's interface output is subject to the same validator as any
other AIR ([09-security-model.md](../09-security-model.md)).

### 8 · Boundary with Stage 5

This RFC fixes the **seam**. It does not fix, and Stage 5 owns:

- the **arrangement** — the layout/geometry algorithm (panel order, position,
  size), as distinct from the composition (§1);
- the concrete renderer and its widget set;
- the interaction model (events, focus routing, gestures);
- the concrete interface-state schema and the interface-version increment policy.

Fixing these here would freeze a presentation choice before the system can test
it, which is exactly what the AIR-owns-structure / composition-owns-presentation
split is meant to avoid.

## Drawbacks

- The composition layer is a seam and a data model to build, more work than
  letting the renderer read AIR directly. The payoff is framework independence and
  a testable composition, but it is real cost up front.
- Declaring panels without any ordering means Stage 5 must still decide
  arrangement, and the split may prove awkward for layouts that want AIR to hint at
  grouping. The RFC accepts that risk to avoid freezing presentation early.
- Hidden-but-present panels retain members, which can surprise a Capability that
  assumes its surface is visible. The mitigation is that visibility is interface
  state, observable and reversible, not a silent removal.

## Rationale and alternatives

- **Let AIR force visibility (declare only shown panels).** Rejected: AIR declares
  composition, not presentation. A show/hide is user interface state that changes
  without a composition change, and baking it into AIR would make every toggle a
  composition edit.
- **Let the renderer own composition.** Rejected: it violates the framework
  boundary and would let the renderer become the OS, contradicting
  [02-architecture.md](../02-architecture.md).
- **Make a panel name a display label.** Rejected: it couples identity to
  presentation, breaks i18n (#51), and makes the binding name unstable.
- **Forbid a Capability in more than one panel.** Rejected: the extension-point
  rule already governs placement, and a Capability that declares two panel
  extension points can legitimately render into two regions. A blanket ban would
  remove a capability without cause.
- **Forbid empty panels.** Rejected: an empty panel is a declared region that may
  be filled by a later composition or shown as a placeholder; forbidding it buys
  nothing and makes a valid intermediate state an error.
- **Fix layout in this RFC.** Rejected: layout is Stage 5, and the seam does not
  need it. Freezing it now would over-constrain the renderer.
- **Place `control` extension points now.** Rejected: Stage 0 AIR has no control
  construct; adding one is a grammar change that belongs to a later RFC.

## Unresolved questions

- The concrete **interface-state schema** (layout, panel ordering, tool placement,
  user preferences) and the interface-version increment policy (apply stage).
- The **arrangement/geometry algorithm** and the concrete renderer (Stage 5).
- The **lifecycle and migration policy for per-placement state** (§2) — when a
  placement moves, is re-created, or survives a Capability implementation swap.
- The **`control` placement** construct and its AIR grammar (a later RFC).
- The **interaction model** between the composition layer and the renderer (events,
  focus routing).
- Whether the composition layer runs **in-process or across a boundary** at
  Stage 1, and how a panel composition crosses it.

## What this updates

On acceptance, this RFC updates:

- [02-architecture.md](../02-architecture.md) — the owning document: L6 gains the
  UI Composition Layer contract, the panel composition model and the framework
  boundary.
- [05-adaptive-ir.md](../05-adaptive-ir.md) — the interface declaration gains panel
  identity, uniqueness, membership multiplicity and the composition layer's role.
- [03-workspace.md](../03-workspace.md) — the interface state records visibility;
  the interface part owns composition changes.
- [04-capability-model.md](../04-capability-model.md) — the UI extension point
  section notes that a `control` extension point is not placed at Stage 0.
- [16-open-questions.md](../16-open-questions.md) — records the UI-composition
  decision as a **new** ledger entry (the next free number, #100), **without
  reinterpreting #52**: #52's existing meaning is preserved, the existing
  UI-composition references currently written as #52 are re-pointed to the new
  entry, and the relationship between the two is recorded explicitly. Adds the new
  sub-questions above.
- [17-adr.md](../17-adr.md) — adds the UI Composition Layer decision.
- [rfc/README.md](README.md) — lists this RFC.
- [vision.ko.md](../vision.ko.md) — records the decision in the Korean master.

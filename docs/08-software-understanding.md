# 08 · Software understanding and reconstruction

To adapt software the OS did not build, it must first understand it. This
document describes the analysis layer that extends the OS's understanding of
software beyond what official APIs expose.

## Why analysis is part of the project

Relying only on a program's official API or extension mechanism limits what the
OS can use. Analysing a program's structure and behaviour lets the OS understand
software with no available source, reason about its functionality, and attempt a
compatible implementation. This extends the OS's **software understanding**, and
it is one of the project's important technical directions.

## What analysis is not

Analysing software is not the same as making it open source, and it is not the
project's defining idea. The following are **different problems** and MUST NOT be
conflated:

- binary analysis
- understanding behaviour
- recovering source code
- producing a compatible implementation
- the right to redistribute

Being able to analyse something does not grant a right to copy or redistribute
its code.

## A separate research project

Software understanding is **not** built in the main repository during Stages 0–2
([16-open-questions.md](16-open-questions.md), #46). It is an independent
research project, because mixing binary analysis into the main line makes the
core hypothesis hard to test: when a program is not recomposed correctly, the
cause could be the AIR representation, the resolver, the compiler, or an
inference error in the analysis, and telling them apart becomes guesswork.

The split:

- **Main OS repository** — AIR, runtime, resolver, adaptive compiler, capability
  management. Stages 0–2 focus here.
- **Research repository** — binary analysis, dependency extraction, capability
  inference, program-structure recovery.
- **Integration point** — after Stages 1–2, the analysis project emits a list of
  **Capability candidates**, and the main OS resolver verifies them. An analysis
  result MUST NOT be treated as a trusted declaration on its own.

A long-term research goal is to analyse an existing program's internal structure,
reinterpret it as Capabilities, and recompose it into a new execution
environment. That is a hypothesis, not a guaranteed capability.

The research decisions (#46–#49):

- The repository name is fixed once the research purpose is clear; a temporary
  name is enough for now (#46).
- **Open-source software first** (#47): source and binary can be compared, so the
  accuracy of an analysis can be verified. Proprietary targets come later.
- **Ghidra is the first analysis tool** (#48); radare2 and angr are added as
  needed.
- A **legal and ethical guideline is documented** (#49), stating what analysis is
  permitted — authorised analysis, interoperability research, vulnerability
  research — and what is forbidden.

## The four layers

### 1 · Software Analyzer

Analyses structure and behaviour:

- binary analysis
- function and control-flow analysis
- data-structure inference
- UI and user-interaction analysis
- IPC and network behaviour
- dependency analysis

### 2 · Semantic Reconstruction

Turns analysis output into a model the OS can reason about:

- the purpose of a function
- its inputs and outputs
- its data structures
- dependencies between functions
- execution conditions
- state changes
- external interfaces

### 3 · Adaptation Generator

Turns a reconstructed model into something usable:

- connect an existing function
- generate a compatible implementation
- independently implement a needed function
- compose an interface and workflow
- verify each function

### 4 · Adaptive Composition Engine

Combines verified functions into a Workspace. See
[04-capability-model.md](04-capability-model.md).

## Fidelity and promotion

A reconstruction does not become trusted merely by existing
([16-open-questions.md](16-open-questions.md), #94). It is produced at **low
fidelity first** and promoted only through validation:

| Stage | Form | Trust |
|---|---|---|
| 1 | black-box proxy | unverified |
| 2 | wrapped Capability | observed |
| 3 | reimplemented Capability | inferred |
| 4 | differentially verified | verified |

- The original behaviour is preserved as far as possible; unanalysed behaviour is
  **not guessed** but marked explicitly.
- An unverified Capability is kept **distinct** from a trusted one.
- A reimplementation does **not replace** the proxy; it is a selectable execution
  path available only after it passes **differential validation** against the
  original.
- If reimplementation fails, execution falls back to the proxy.

Reimplementation is a promotion, not a rewrite: the project absorbs an existing
system safely first, and earns an independent implementation later.

## From analysis to a manifest

Semantic Reconstruction produces a Software Manifest: the manifest's Capability
list, with each Capability's declared type and permissions inferred where
possible and marked as inferred where not. The **responsibility scope** (#95) and
the **logical structure**
([RFC 0004](rfc/0004-manifest-schema-and-compatibility.md), #96) the output must
satisfy are settled in [04-capability-model.md](04-capability-model.md). The
analysis-specific metadata — fidelity detail, verification evidence, trust
scores — lives in the manifest's reserved **extension area** and MUST NOT change
the resolution result.

An inferred manifest MUST be distinguishable from a declared one, and a
Capability with inferred types MUST be verified before it runs against user
data. An inferred manifest **declares** its offers and requirements; it cannot
assert its own compatibility — the Resolver computes that
([04-capability-model.md](04-capability-model.md), #97). The concrete
extension-area vocabulary is fixed when the analysis pipeline exists (#69
follow-up).

## Limits

The project MUST account for these limits; it MUST NOT claim analysis is a
general solution:

- an optimised binary may lose the original source structure;
- obfuscated or encrypted programs may resist analysis;
- server-side logic cannot be understood from the client alone;
- analysing a large program fully costs a lot of time and resources;
- a wrong analysis can mean a function is misunderstood or wrongly reimplemented;
- licences and applicable law vary in what analysis and reimplementation allow.

Analysis is therefore one core technique for extending the OS's understanding,
not a universal tool for transforming any software.

## Legal and ethical rule

Before the OS analyses or reimplements a piece of software, it MUST record the
software's licence and the applicable constraints, and it MUST NOT reimplement in
a way that the licence forbids. This is a hard rule, not a preference.

## Related documents

- [04-capability-model.md](04-capability-model.md) — the manifest a reconstruction
  feeds.
- [09-security-model.md](09-security-model.md) — how an inferred Capability is
  verified before it runs.

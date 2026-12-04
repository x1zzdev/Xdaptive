# 17 · Architecture Decision Record (ADR)

This document consolidates the project's settled decisions with their rationale,
so that the reasons behind the design are not lost as implementation proceeds. It
is the narrative record; [16-open-questions.md](16-open-questions.md) is the
status ledger, and [rfc/](rfc/) holds contested proposals.

## How the three records relate

| Record | Purpose |
|---|---|
| **16 · ledger** | one line per question, with a permanent number and a tier |
| **17 · ADR** (this) | the decision, its context, and its consequences |
| **rfc/** | a proposal for a contested decision, and the reasoning against it |

A number in the form `#N` refers to the ledger.

## The three axes

Everything else is built on three boundaries:

- **AIR** declares execution structure and relationships.
- **Adaptive Compiler** turns declarations into executable modules.
- **Runtime** owns execution, permission, state and replacement.

The ABI and the VM define the boundary between the compiler and the runtime; the
type system and the async policy complete the execution semantics.

## Three principles added in this round

1. **Semantics before optimization.** Zero-copy, GPU shared memory, JIT and native
   promotion are all attractive, but data ownership and result meaning MUST be
   settled before optimizing them.
2. **The runtime may refuse to run.** When state cannot migrate, a permission is
   missing, or a module is incompatible, refusing is the correct behaviour, not
   forcing execution.
3. **Stage 0 success is not a feature count.** It is the minimal path — declare,
   connect, run, replace, verify state, recover on failure — working correctly.

## Decisions by area

### Identity, scope and release

- Xdaptive / Xdaptive OS / Adaptive Computing OS; open source; Apache-2.0 (#1-#10).
- First milestone is **PoC success**, defined as a working run-and-swap, not a demo
  screen (#1). Publicising follows it (#2).
- **Monorepo** while AIR, compiler and runtime co-evolve (#5); software
  understanding is the one separate research project (#46-#49).
- Versioning: 0.1.0 toward 1.0.0, limited early compatibility (#10).
- Linux is the substrate; a self-hosted kernel waits until Stages 0–4 prove the
  need (#59). Stage 6 starts from a minimal bootable system (#60).

### AIR — representation

- A **declarative DSL**, not a language for executable logic (#13).
- Its **own type system** (#14) with **nominal typing** by default (#15).
- The **Stage 0 grammar is frozen at schema `0.1`** by
  [RFC 0003](rfc/0003-air-grammar-and-type-system.md): a document begins with
  `air <major>.<minor>;`, a Capability is bound (not written), a connection is an
  explicit `connect` edge with a value/reference/streaming mode, a gate is a
  typed comparison over a port, and a contract is `requires`/`ensures` in a
  Capability body. One canonical form per construct.
- **Connections and bounded conditional gates (`if`/`when`); no general
  iteration** (#72). Conditions are typed and structural; repetition belongs to a
  Capability or a streaming engine.
- Data passes as **value, reference or streaming**; copying GB-scale data is
  prohibited (#16).
- **Nullable (`Option<T>`, a built-in value type) is separate from missing (a
  record-level field-presence flag, not a value type)**; primitives are global and
  only user types are namespaced (#80).
- **Explicit schema version** and migration (#17).
- **Contracts are representation only at Stage 0**; enforcement is Stage 3 (#18).
- **Permissions and resources are declared** in AIR; the runtime grants and
  enforces (#19).
- Stage 0 AIR expresses **only what the PoC needs** (#65).
- Dimensional and unit types are **deferred to a future RFC** (#73).

### Capability and Manifest

- **Capability is the composition atom**; Module is implementation, Component is
  deployment (#64).
- Capability identity is **implementation-language independent** (#70); a Module
  may be any language conforming to the ABI. Xz integrates through an adapter.
- **Capability is not Permission**; a Capability grants no permission (#71).
- The **runtime owns the state lifecycle**; a Capability exposes versioned
  `get_state`/`set_state`; external resources are managed handles (#74).
- Compatibility is **type plus semantic contract plus pre/postconditions** (#18).
- **Four versioned dimensions** (AIR schema, ABI, Capability, state schema) are
  governed by one **compatibility matrix** in `docs/04` (#85).
- The **Software Manifest is the static declaration of a software unit** and the
  authority for a Capability's interface (#95): it carries identity, provided
  Capabilities, contracts, implementation binding, compatibility values,
  adaptation declarations and provenance, but **not** composition (AIR), state
  data, permission grants or implementation code.
- The **Manifest's logical structure is frozen** by
  [RFC 0004](rfc/0004-manifest-schema-and-compatibility.md) (#96): named groups
  for software identity, provenance, provided Capabilities and an open extension
  area; the wire serialization is the ABI RFC (RFC 0005).
- **Compatibility is a four-state relation** — `Compatible`,
  `CompatibleWithLimitations`, `RequiresAdapter`, `Incompatible` — computed and
  owned by the Resolver (#97); a Manifest declares requirements and offers, and
  never asserts its own compatibility.
- **AIR references a Capability by its Capability ID, and the Registry resolves it
  to a handle** (#98); an **alias** is a workspace-local name stored in the AIR
  source, bound to one Capability ID and carrying no version or compatibility
  meaning, and the Registry never resolves an alias. Resolution is a
  validation-time, fail-closed step in the resolver layer, the lowered plan carries
  handles only, and a registry change does not by itself advance a Workspace
  version ([RFC 0006](rfc/0006-capability-registry-resolution-surface.md)).
- A Capability declares its **UI extension points** and its **API/IPC interface**
  (#99): named interface-layer surfaces, each with a `panel` or `control` kind,
  and a call mode (`in-process` or `ipc`) with an optional endpoint descriptor.
  The validator matches AIR's interface composition against the declared points —
  a Capability a panel places MUST declare a `panel` extension point with the
  panel's name. The match covers a workspace's composition and a plan's, resolving
  the aliases the plan itself `add`s or `replace`s and, when the plan is validated
  against the base it extends, the base-workspace aliases too. Both are declaration
  only at Stage 0; the endpoint encoding is
  the wire format's concern ([RFC 0004](rfc/0004-manifest-schema-and-compatibility.md)).

### Unified experience

- The **UI Composition Layer** sits between AIR and the renderer and owns the
  **composition** — the panels present, each panel's members, each member's
  placement identity and each panel's visibility — while **arrangement** (layout)
  and **rendering** belong to Stage 5 and the renderer (#100,
  [RFC 0007](rfc/0007-ui-composition-layer-contract.md)).
- AIR declares the panel set and membership; a panel name is a stable **key**, not
  a display label, so the renderer localizes it. A panel placement matches a
  declared `panel` UI extension point (#99) and is an **independent surface
  instance** keyed by `(panel name, alias)`; identity equality does not by itself
  preserve per-placement state.
- The composition layer's only inputs are the AIR interface composition and the
  Workspace's interface state (presentation only), so the composition is
  **deterministic**. Validation is **fail-closed**; a stale interface-state entry
  is ignored **fail-soft** without affecting valid panels.
- The UI framework MUST NOT control the OS: the panel composition is
  framework-independent, so Slint (desktop) and egui (developer tooling) are
  replaceable (#50).

### Compiler, ABI and VM

- **Hybrid execution**: native and bytecode, chosen by analysis, verification and
  permissions, **not by origin** (#20, #21).
- **ABI value passing is a normalized ABI plus generational handles** (#78):
  handles are `(workspace_epoch, slot, generation)`, single-owner by move, so a
  stale handle is detected rather than silent. Every call carries a trace context.
- **Minimal ABI skeleton with a version field**, verified before a module runs
  (#22).
- **Typed stack-machine VM with mandatory static verification** (#79): bytecode
  carries AIR type ids, so the verifier enforces the AIR type contract
  structurally; invalid bytecode is rejected before execution. Resource limits
  are instruction budget, wall-clock timeout and a memory ceiling. A canonical
  disassembly is specified.
- **Incremental compilation** per Capability plus dependents, with a local
  content-addressed cache (#25, #26).
- LLVM is the first native backend; Cranelift is compared later (#21).
- **The Stage 0 lowering target is the gate**, the only computation AIR carries:
  a gate lowers to a verified bytecode module returning `Bool`, using the existing
  instruction set (a `String` or `Bool`-ordering comparison is rejected). The
  runtime evaluates a gate before running a gated Capability, **fail-closed**.
- **AIR `plan` lowering lives in the compiler**, not the runtime: a `plan extend`
  is lowered to the runtime's resolved composition-change plan, with Capability
  identities and aliases resolved through a **resolver seam** the Registry fills
  (#75). The compiler never depends on a Registry implementation, and an
  unresolved identity is a compile error, not a runtime guess.

### Runtime, state and swap

- **State preservation is a three-step policy**: migrate, re-derive, or reject
  (#66); old state is preserved until the new state is verified.
- **Change is an atomic transition** (#67); state integrity and numerical
  equivalence are two independent layers (RFC 0002).
- **The adaptation plan carries composition changes only**; the Workspace version
  increment is applied at **commit**, so a previewed or rolled-back plan does not
  advance the version.
- **Runtime owns the state lifecycle** (#74).
- **A swap drains gracefully first and cancels only when safe** (#81): a hard
  drain bound is a Workspace policy, the swap is **rejected** on exceed (force-stop
  only for a declared-disposable Capability), and an external side effect needs an
  idempotent or compensable declaration.
- Storage is **SQLite plus content-addressed storage**; snapshots are COW and
  incremental; checkpoints are selective per engine (#27, #28, #29).
- Clone shares immutable data with COW (#30).
- **Stage 0 runs in-process, trusted code only, behind an execution interface**
  (RFC 0002); process isolation is Stage 1, VM sandbox later (#23).

### Security

- **AI proposes, the OS disposes** — hard invariants, no origin-based trust
  (#20, #36).
- **Fine-grained permissions** with least privilege, approval before execution
  (#33, #34).
- Integrity by **hash plus signature**; install integrity and execution
  permission are separate (#35, #76).
- Secrets are passed **by reference**, never stored in a Capability (#37).
- An **audit log** reconstructs a run; prompt and personal data are not logged
  (#38, #44).
- **The model discovers Capabilities through structured registry queries**;
  discovery, selection, validation, authorization and execution are separate
  (#75); metadata is never an instruction.

### AI

- **Local small models are the default; remote models are an optional, permissioned
  extension** (#39, #45). The OS works offline; sensitive data is not sent
  externally by default; model selection weighs memory, GPU and power.
- First candidates: Qwen-family model, llama.cpp (#39, #40).
- Structured output is **JSON Schema first**, validated then converted to AIR
  (#42).

### Performance and resources

- **AI is not in the execution path of ordinary work** (#45).
- A **policy layer over the existing kernel**, not a kernel scheduler (#54).
- **GPU backend abstraction** (Vulkan general, CUDA/ROCm optional) (#55).
- Per-work-type benchmarks; power measured (#56, #57).
- **Determinism is a three-level model** (#82), declared per output and recorded
  in a signed verification record the runtime trusts.

### Process, environment and observability

- **English spec + Korean master**; DCO; RFCs approved by maintainers with extra
  review for security, ABI and compatibility (#8, #3, #9).
- **Linux primary; WSL2 allowed for development**; isolation tests on real Linux
  (#83).
- **Structured event tracing** as a typed schema with a pluggable encoding (JSON
  first, binary later) and a trace context in the ABI; **layered testing**
  (#84).

## Further decisions

- **Presence** is `name?: T` on a field; `Option<T>` is value optionality (#86).
  A record crosses the ABI as schema id + presence bitmap + values (#87).
- **ABI compatibility** is declared by the module and validated by the runtime;
  majors are incompatible by default, and incompatible modules are rejected
  (#88).
- **Cancellation** is cooperative, with Capability-declared safe points; `await`
  is not automatically safe, and cancellation is not rollback (#89).
- **Compensation** is declared by the Capability and owned by the runtime (#90).
- **Storage** uses BLAKE3 (#91), reflink-first COW with a logical fallback (#92),
  and a manifest-of-hashes Workspace version with an atomic pointer swap (#93).
- **Software understanding** produces low-fidelity Capabilities first and
  promotes them through differential validation (#94).

## Consequences

- The design is deliberately conservative at the boundary and generous in the
  interior: the ABI, VM verifier and security invariants are strict; the module
  implementation language is free.
- Two independent verification layers, a versioned ABI and a verified VM cost
  more to build than a single check, a frozen ABI and an unverified VM. They are
  chosen because a single check is unsound, a frozen ABI is usually wrong, and an
  unverified VM moves the risk to runtime.

## Open problems (to be settled by test)

- ABI handle lifetime and ownership rules.
- VM verification rules (the verifier's own correctness).
- Safe cancellation of in-flight asynchronous work.
- The concrete storage and transaction model.
- Per-operation tolerances, per-representation integrity, error accumulation.
- The split between static and runtime contract checking in Stage 3.
- The Manifest and version-matrix wire format (RFC 0005).
- The analysis extension-area vocabulary (fidelity detail, verification evidence,
  trust scores).

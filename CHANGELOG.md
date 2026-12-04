# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html)
once it reaches a releasable state. Before then, entries track the specification
and the workspace skeleton.

## [Unreleased]

### Added

- Repository bootstrap: Apache-2.0 license, notice and trademark policy.
- Brand identity: README (English and Korean) with the wordmark and the
  `Beyond Applications.` positioning.
- Community health files: contributing guide, code of conduct, security policy,
  governance, support and citation metadata.
- GitHub scaffolding: CI workflow, issue templates, pull request template,
  `CODEOWNERS` and Dependabot.
- Stage 0 specification set under `docs/`, including the preserved Korean master
  vision and the RFC process.
- Cargo workspace skeleton: `adaptive-core`, `adaptive-ir` and the `aos` CLI.
- Stage 0 bytecode VM skeleton: `adaptive-vm` with a typed stack instruction
  set, a static verifier, a canonical disassembly and a versioned module ABI
  call/return path.
- Stage 0 Workspace runtime skeleton: `adaptive-workspace-runtime` with the
  lifecycle phase machine over the nine operations of `docs/03-workspace.md` and
  the execution interface behind which the in-process executor runs trusted code
  (RFC 0002).
- Stage 0 reference data engine: `adaptive-data-engine` with a strict CSV parser
  (quoting, commas, embedded newlines), online statistics (mean, variance,
  correlation) and a resumable plain-data processing state (`docs/13-poc.md`).
- Stage 0 runtime gate execution: `adaptive-workspace-runtime` evaluates a
  Capability's compiled gate module before running it and runs the Capability
  only when the gate returns `true` (fail-closed, `docs/07-execution-model.md`).
- Stage 0 gate lowering: `adaptive-compiler` lowers an AIR gate assertion to a
  verified bytecode module that returns `Bool`, using the existing instruction
  set (`docs/06-adaptive-compiler.md`).
- Stage 0 adaptation transaction: `adaptive-workspace-runtime` applies a change
  plan as a snapshot-stage-test-commit sequence against a candidate copy and
  rolls back on failure, so a failed change leaves the Workspace at its previous
  version (`docs/10-adaptation-transactions.md`).
- Stage 0 Capability Registry: `adaptive-registry` indexes each registered
  Manifest's provided Capabilities by Capability ID, assigns each a sequential
  handle, and resolves an AIR plan through the compiler's `PlanResolver` seam by
  composing the Registry (Capability IDs) with the base Workspace's AIR source
  (aliases) (`docs/04-capability-model.md`, RFC 0006).
- Stage 0 Manifest update re-indexing: `adaptive-registry` supersedes a software
  ID's current Manifest when a new one is registered, keeps a retained Capability
  ID's handle, removes a dropped one from resolution (its handle retired, never
  reused), and gives an introduced one the next handle
  (`docs/04-capability-model.md`).
- Stage 0 adaptation verification: `adaptive-workspace-runtime` connects its
  transaction test step to the three-step state policy and the two-layer
  consistency rule, so a Capability swap commits only when the migrated or
  re-derived state passes both the numerical-equivalence and state-integrity
  layers, and a change that loses state is rejected and rolled back
  (`docs/13-poc.md`).
- Stage 0 interface-composition check: `adaptive-ir` validates a panel's
  Capability against the UI extension points declared in its Manifest through the
  `CapabilityFacts` seam, which `adaptive-registry` implements over its current
  Manifests, so a Capability a panel places MUST declare a `panel` extension point
  with the panel's name (`docs/05-adaptive-ir.md`, `docs/04-capability-model.md`,
  #99).
- Stage 0 plan interface-composition check: `adaptive-ir` extends the same check
  to a plan's `interface` composition, resolving the aliases the plan `add`s or
  `replace`s itself; a panel placing a base-workspace alias is resolved against the
  base when the plan is validated against it (`docs/05-adaptive-ir.md`, #99).
- Stage 0 plan alias resolution: `adaptive-ir` resolves a plan's alias references
  — a `connect`, a contract, a gate, a `migrate` and a panel placement — against
  the aliases the plan `add`s plus the base Workspace's, and a `replace` against
  the base, through `validate_plan_against_base` (`docs/05-adaptive-ir.md`,
  RFC 0006 §3).
- Stage 0 plan base-alias interface-composition check: `adaptive-ir` resolves a
  plan panel's base-workspace alias against the base's Capability declarations in
  `validate_plan_against_base` through the `CapabilityFacts` seam, so the same
  panel-to-UI-extension-point match applies to it (`docs/05-adaptive-ir.md`, #99).
- Stage 0 combined plan validation: `adaptive-ir` adds `validate_plan_with_base`,
  which runs the plan document's own checks (`validate_with`) together with the
  base-workspace alias resolution (`validate_plan_against_base`) in one call, so a
  caller holding a plan and its base does not combine the two results by hand
  (`docs/05-adaptive-ir.md`, #99).
- Stage 0 plan compilation pipeline: `adaptive-compiler` adds `compile_plan`, which
  validates a plan document against the base Workspace it extends and lowers it
  only when it passes, so the compiler's validate-then-lower step has a production
  caller and a rejected plan is never lowered (`docs/06-adaptive-compiler.md`,
  `docs/05-adaptive-ir.md`, #99).
- Stage 0 combined Registry plan compilation: `adaptive-registry` adds
  `compile_plan`, which composes the Registry's `CapabilityFacts` and its
  `RegistryResolver` over the base Workspace with the compiler's validate-then-lower
  pipeline, so a caller holding a Registry and the base Workspace compiles a plan in
  one call (`docs/06-adaptive-compiler.md`, `docs/04-capability-model.md`, #99).
- Stage 0 Registry plan-compilation errors: `adaptive-registry` re-exports
  `PlanCompileError` and `PlanLowerError`, so a caller that holds a Registry matches
  a `compile_plan` failure without depending on `adaptive-compiler` directly
  (`docs/04-capability-model.md`, #99).
- Stage 0 resolved composition model: `adaptive-core` adds resolved connections
  (`Passing`, `Port`, `Connection`), interface panels (`InterfacePanel`) and
  state migrations (`Migration`), carries them on the `Workspace`, and extends
  `PlanOp` with `Connect`, `AddPanel` and `Migrate` (`docs/03-workspace.md`,
  `docs/05-adaptive-ir.md`, `docs/10-adaptation-transactions.md`).

### Changed

- Stage 0 state-preservation seam: `adaptive-workspace-runtime`'s transaction test
  step now returns the three-step policy's outcome (`StatePreservation`:
  `Migrated`, `ReDerived` or `Rejected`) instead of a bare `bool`, and `adapt`
  returns the committed `AdaptOutcome` — the version and the step — so the runtime
  owns the commit-or-reject decision and a migration is distinguishable from a
  re-derivation (`docs/07-execution-model.md`,
  `docs/10-adaptation-transactions.md`, #74).
- Stage 0 migrate seam: `adaptive-workspace-runtime` hands a plan's validated
  `migrate` declarations to the transaction's test step, so the state owner reads
  the state-migration instruction from the runtime instead of the plan itself
  (`docs/07-execution-model.md`, `docs/10-adaptation-transactions.md`).
- Stage 0 PoC swap pinning: the PoC adaptation verification gives its swap plan a
  `migrate` declaration and the test step follows the runtime's validated
  instruction — its source, target and `re_derive` policy — to carry the state,
  so the state-migration path is fixed end to end (`docs/13-poc.md`,
  `docs/07-execution-model.md`).
- Stage 0 AIR identifier lexical rule: an identifier starts with a letter and
  continues with letters, digits and underscores, and a hyphen is accepted only in
  the keyword `re-derive`, matching RFC 0003 §2 instead of a relaxed dialect.
- Stage 0 plan lowering lowers `connect`, `interface` and `migrate`:
  `adaptive-compiler` resolves a plan's connection ports, panel placements and
  migration ends to Capability ids and lowers them into the resolved plan instead
  of dropping them, and `adaptive-core` carries resolved connections, interface
  panels and migrations on the Workspace and the plan; the runtime validates a
  migration and applies a connection and a panel fail-closed
  (`docs/05-adaptive-ir.md`, `docs/06-adaptive-compiler.md`,
  `docs/10-adaptation-transactions.md`, `docs/07-execution-model.md`).
- Stage 0 specification status markers: `docs/06` marks each compiler-pipeline
  step with its Stage 0 scope; `docs/03` and `docs/07` mark Persist, Restore,
  Clone and the state-migration and swap protocols as target design; `docs/04`
  and RFC 0004 record that the Manifest provenance/extension groups and the
  Resolver compatibility judgment are not implemented; RFC 0003 records that
  older-minor schema migration is deferred.

### Fixed

- Stage 0 Registry handle retirement: a Capability ID an update drops had its
  handle reused when a later Manifest re-introduced it. The handle map is now
  pruned so a re-introduction takes a fresh handle, honoring "retired, never
  reused" (`docs/04-capability-model.md`).
- Stage 0 interface validation: the validator now rejects a duplicate panel name
  and a duplicate placement in one panel, the two interface-composition rules
  `docs/05-adaptive-ir.md` and RFC 0007 §2 already require.

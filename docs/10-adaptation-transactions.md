# 10 · Transactional adaptation

Changing a Workspace in place is dangerous: a failure partway through can lose
data or leave the environment unusable. Xdaptive therefore applies every change
as a **transaction**, so the Workspace is never observed in a half-changed
state.

## The procedure

1. **Snapshot** — preserve the current Workspace state.
2. **Plan** — produce the change plan (an AIR `plan`; see
   [05-adaptive-ir.md](05-adaptive-ir.md)).
3. **Validate** — check types, dependencies, permissions and compatibility.
4. **Stage** — build the change in an environment separate from the running one.
5. **Test** — verify the changed environment.
6. **Commit** — apply the successful change.
7. **Rollback** — on failure, restore the previous state.

Steps 1–5 MUST NOT affect the running Workspace. The user keeps working while the
change is prepared beside them. Only step 6 changes what the user sees.

## Atomicity across the four states

A Workspace versions its software configuration, workflow, interface and data
separately ([03-workspace.md](03-workspace.md)). A transaction MAY change more
than one of them, but the commit MUST be atomic across the parts it changes: the
user MUST NOT observe a new interface against old data, or new software against
an old workflow.

## What rollback must restore

Rollback MUST restore:

- the software configuration
- the workflow state
- the interface state
- the data state, to the extent the change touched it

If a change cannot be rolled back completely, it MUST be rejected in step 3, not
attempted.

## State migration

A change may need existing state to cross from the old composition to the new one
([07-execution-model.md](07-execution-model.md)). The transaction follows the
three-step policy there — migrate, re-derive, or reject — and MUST additionally:

- verify, after staging, that migrated state matches the pre-change state where
  the two are comparable;
- keep the old Capability alive until the new state is verified, so a failure
  returns to the existing state rather than an already-torn-down one;
- ensure a data change made during migration is not applied twice.

This is the **atomic transition**. Not every change can be atomic — a change that
touches an external system or an irreversible operation is out of scope for this
transaction and MUST be rejected if it cannot be made atomic.

## Storage

The transaction relies on the persistence mechanisms in
[03-workspace.md](03-workspace.md): immutable content-addressed objects for data,
a change log for composition history, and checkpoints for execution state. The
snapshot in step 1 and the restore in step 7 are the same mechanism seen from two
directions.

The transaction's shape is settled (snapshot through rollback, atomic across the
parts it touches); the concrete storage and transaction model is still open
([16-open-questions.md](16-open-questions.md), #67).

## The Stage 0 transaction skeleton

Stage 0 realizes steps 1–7 **in memory** in the Workspace runtime
(`core/workspace-runtime`). A change is a **resolved plan**: the composition
changes to apply, expressed over the Workspace's Capability ids. The runtime:

1. **snapshots** the current Workspace;
2. **validates** the plan against the current composition (step 3);
3. **stages** it against a candidate copy (step 4);
4. **tests** the candidate (step 5), handing it the validated `migrate`
   declarations and reading back the **three-step state policy's outcome**
   (`Migrated`, `ReDerived` or `Rejected`), so the runtime commits only when the
   state was preserved and rolls back on `Rejected`;
5. **commits** by swapping the whole Workspace in one step, or **rolls back** by
   discarding the candidate.

Because the candidate is a separate copy and the commit is a single swap, the
Workspace is never observed half-changed, and a failed change leaves it at its
previous version. The plan is *resolved*: mapping an AIR `plan`'s Capability
identities and aliases to the Workspace's Capabilities is the Registry's job
([04-capability-model.md](04-capability-model.md), #75), and the compiler performs
that lowering before the plan reaches the runtime
([06-adaptive-compiler.md](06-adaptive-compiler.md)); the runtime does not invent
the mapping. The plan carries **handles only** — a Capability ID resolves against
the Registry and an alias against the base Workspace's AIR source, and the plan
carries neither names nor aliases
([RFC 0006](rfc/0006-capability-registry-resolution-surface.md), #98).

The plan carries the composition changes only. The Workspace version increment is
decided and applied at **commit** (step 6), so a plan that is previewed, or one
whose test fails and is rolled back, does not advance the version. The concrete
increment policy — which part advances, and whether a multi-part change advances
once — is settled at the apply stage. The storage-backed snapshot and restore, and
the three-step state migration, remain open (#67).

A resolved plan carries more than bindings: a `connect` is a resolved edge, an
`interface` block adds panels to the composition, and a `migrate` is a resolved
state-migration declaration. Staging applies a connection and a panel to the
candidate, rejecting a duplicate edge or a duplicate panel name fail-closed, and
**validates** a migration: its **from** end is the pre-change Capability, so it is
accepted when bound in the snapshot (it may have been replaced away) or the
candidate, and its **to** end is the post-change Capability, so it MUST be bound in
the candidate. The migration does not itself change the composition and is not
executed by the runtime — it is the declared instruction the state owner follows
inside the test step, which the runtime hands the validated `migrate`
declarations ([07-execution-model.md](07-execution-model.md)). The test step
returns the three-step policy's outcome — `Migrated`, `ReDerived` or
`Rejected` — and the runtime commits on a preserved state and rolls back on
`Rejected`, so the state-preservation decision is the runtime's, not the
caller's. The
Workspace therefore holds the resolved **connections** and **interface
composition** alongside its Capability bindings
([03-workspace.md](03-workspace.md)).

## Guarantees

- A committed change is atomic across the parts it touches.
- A failed change leaves the Workspace at its previous consistent version.
- No change is committed without passing test in step 5.
- A change that cannot preserve required state is rejected before it is applied.

## Related documents

- [03-workspace.md](03-workspace.md) — the state the transaction protects.
- [05-adaptive-ir.md](05-adaptive-ir.md) — the plan the transaction applies.
- [09-security-model.md](09-security-model.md) — why the boundary is a hard rule.

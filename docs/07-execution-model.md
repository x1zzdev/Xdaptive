# 07 · Execution model

Xdaptive treats a program not as a fixed executable but as an execution unit
that can be composed and changed. The project does not rewrite a program from
scratch each time; it preserves as much of the running state and functionality as
possible and adds or replaces only what a change requires.

## Adaptation levels

Software supports a different range of change. The OS MUST know the range and
stay inside it.

### Level 1 · Interface adaptation

Change the user interface to fit the task:

- rearrange panels, remove unneeded elements, surface needed tools
- create controls suited to the task
- merge several functions into one interface

### Level 2 · Workflow adaptation

Connect existing functionality and change the execution flow:

- pass data between functions
- change execution order
- connect several engines
- automate task steps
- conditional execution and result handling

### Level 3 · Program adaptation

Change or extend the program's behaviour and functionality itself:

- generate new functionality
- change how an existing function behaves
- restructure internal modules
- reimplement a compatible function
- optimise execution structure and data handling

Not every program supports Level 3. A Capability's manifest MUST declare the
highest level it supports, and the OS MUST NOT attempt a change beyond it.

## Approaching different kinds of software

Different software needs different strategies:

| Software type | Approach |
|---|---|
| Software built for Xdaptive | direct recomposition via internal structure and extension API |
| Open-source software | plug-ins, API, source modification, module recomposition |
| External proprietary software | official API, IPC, accessibility interfaces, automation |
| Analysable binaries | reverse engineering and behaviour analysis |
| Software with limited support | wrap as an external program or independent service |

The point is that the OS does not treat every program the same way. It must
understand each piece's structure and use an appropriate method.

## Dynamic composition

The execution architecture treats a program as a set of modules that can be
composed and changed at runtime. Core research targets:

- dynamic module composition
- per-function start and stop
- structural change while running
- dependency management
- state migration
- inter-module communication
- incremental update
- execution isolation

The module ABI is fixed from the start; Stage 0 defines a minimal skeleton with a
version field ([16-open-questions.md](16-open-questions.md), #22). See
[06-adaptive-compiler.md](06-adaptive-compiler.md) for what the ABI MUST define.

### Conditional execution

A Capability may carry a **gate** — a typed comparison over a port
([05-adaptive-ir.md](05-adaptive-ir.md)). The compiler lowers a gate to a
bytecode module ([06-adaptive-compiler.md](06-adaptive-compiler.md)), and the
runtime evaluates that module **before** running the Capability: the Capability
runs only when the gate returns `true`. A gate decides *whether* a Capability
runs; it never carries the Capability's execution logic. A gate error and a
Capability error are distinct, and a gate error MUST NOT fall back to running the
Capability — the decision is **fail-closed**.

## Preserving state across a change

The hardest requirement: when a running program's structure changes, the existing
task state MUST NOT be lost. State preservation is a **three-step policy**; the
first step that applies is used ([16-open-questions.md](16-open-questions.md),
#66).

1. **State migration.** Move the existing state directly into the new
   Capability.
2. **State re-derivation.** Reconstruct the state from the original inputs or
   from stored data.
3. **Reject the change.** If neither method can preserve the state safely, the
   change is refused before it is applied.

**Stage 0 status:** the migration protocol is the target design. A plan's
`migrate` declaration is now lowered into the resolved plan and **validated** by
the runtime against the composition it changes — both ends MUST be bound — so a
migration the change cannot honour is rejected rather than dropped. The runtime
does not yet move the state: `adapt` applies the composition change and takes a
test closure
([10-adaptation-transactions.md](10-adaptation-transactions.md)) that returns
the **three-step policy's outcome** — `Migrated` (step 1), `ReDerived` (step 2)
or `Rejected` (step 3). The runtime commits only when the state was preserved
and rolls back on `Rejected`, so it owns the commit-or-reject decision; a change
that carries no state trivially satisfies step 1. The caller still performs the
state transfer inside that closure, which the runtime hands the plan's validated
`migrate` declarations as its instruction, and the per-engine checkpoint is not
implemented.

The policy deliberately does not force one state model on every Capability: a
file system and an AI inference engine hold state of a completely different
nature, and each MUST be free to declare the method that fits it.

Re-derivation alone is not sufficient (#29). State such as a consumed one-shot
external response or a live network session cannot be reconstructed by
re-running. Such state requires a **selective per-engine checkpoint**; if neither
a checkpoint nor re-derivation can preserve it, the change is rejected.

The **runtime owns the state lifecycle** ([16-open-questions.md](16-open-questions.md),
#74). A Capability exposes a versioned `get_state`/`set_state`; the runtime
decides when to save, where to keep, and when to restore, and does not need to
understand the state's internal meaning. External resources — GPU memory, a
database connection, a network socket — are held as **managed handles** with an
explicit recovery policy. See [04-capability-model.md](04-capability-model.md).

### Atomic transition

The policy depends on an **atomic transition**, the same idea as the transaction
in [10-adaptation-transactions.md](10-adaptation-transactions.md):

- The existing state is preserved until the new state is verified.
- If migration fails, the system MUST return to the existing state; the old
  Capability MUST NOT have been torn down first.
- A data change made during migration MUST NOT be applied twice.

Not every change can be seamless. Changes that touch an external system or an
irreversible operation need a separate policy, and a change that cannot be made
atomic MUST be rejected rather than attempted.

### The governing rule

> Change only when the change can be made safely. Never trade data integrity for
> performance or adaptability.

This is principle 6 ([15-principles.md](15-principles.md)) applied to state: the
OS is not one that can always change, but one that changes only when it can do so
safely.

## Swapping a running Capability

**Stage 0 status:** the drain, cancellation and compensation protocol below is
the target design and is not implemented. The runtime swaps the composition
atomically in one step ([10-adaptation-transactions.md](10-adaptation-transactions.md)).

A Capability is replaced while it may be working, so the swap is a **graceful
drain first, limited cancellation second** ([16-open-questions.md](16-open-questions.md),
#81). A Capability has three states:

| State | Meaning |
|---|---|
| **Running** | accepts new work and processes existing work |
| **Draining** | accepts no new work, finishes existing work |
| **Stopped** | work finished, safe to replace |

The swap order is: Running → Draining (block new work, wait for existing work) →
Snapshot → Restore and Validate on the new Capability → Commit.

Draining cannot wait forever. The order of preference is:

1. wait for normal completion;
2. on timeout, check whether the work can be cancelled;
3. if it can, stop at a safe cancellation point;
4. if a checkpoint exists, preserve a recoverable state;
5. if neither cancellation nor recovery is safe, **reject the swap**.

**A cancellation request is not a completed cancellation.** A Capability that has
received a request may not be able to stop safely at once.

### The hard bound

The runtime enforces a **hard upper bound on draining**, independent of any
Capability's declaration. The declaration says *how* to drain (where a safe point
is); it never says *whether* a bound applies. The bound is a **Workspace policy**
with a global default, because different tasks tolerate different drain times.

On exceeding the bound, the runtime **rejects the swap and rolls back** to the
running Capability. It MUST NOT force-kill a Capability that holds state, because
that loses the state the whole policy exists to protect (principle 12). The one
exception is a Capability declared **disposable** — pure or stateless — which the
runtime MAY force-stop, since there is no state to lose.

### Cancellation protocol

Cancellation is **cooperative**: the runtime issues a **cancellation token**, and
the Capability acknowledges at a **safe point it declares**
([16-open-questions.md](16-open-questions.md), #89):

```text
RUNNING → CANCEL_REQUESTED → SAFE POINT REACHED → CLEANUP → CANCELLED
```

- **`await` is not automatically a safe point.** A cancellation during a database
  commit can break consistency, so safe points are declared, not inferred from
  await boundaries.
- **Cancellation is not rollback.** Work already done externally is handled by
  compensation, not by cancellation.
- **An unresponsive Capability is bounded**: after a grace period the runtime MAY
  terminate an isolated process as a last resort, but it MUST NOT claim that
  external side effects were undone.
- The execution state is explicit: `Running`, `CancelRequested`, `Cancelling`,
  `Cancelled`, `Completed`, `Failed`.

### Compensation

A Capability **declares** its compensation action and conditions; the runtime
owns the compensation **lifecycle** (#90). The division is: *the Capability owns
the compensation semantics, the runtime owns the compensation lifecycle.* The
manifest carries:

```text
compensation:
  action: refund
  retryable: true
  idempotent: true
  timeout: 30s
```

The runtime decides the order and executes; a transaction manager tracks the
compensation state and history; storage persists the progress so a compensation
can be recovered after a restart. The runtime MUST handle idempotency, retry,
durability, partial failure (some compensations succeed and others do not), and a
Capability that is explicitly **not compensable**. Compensation is distinct from
atomic rollback: undoing an external effect is not the same as reverting a
transaction.

### External side effects

A Capability with an external side effect (an API call, a database transaction)
is not swapped by force. It is swapped only when the side effect is declared as
one of:

- **idempotent** — re-running it is safe, so drain and retry is acceptable; or
- **compensable** — a compensating action is declared, so the effect can be
  undone.

If neither is declared, the swap is rejected. Stage 0 defines these declarations
in the manifest and exercises the no-side-effect case in the PoC; the mechanism
exists from the start rather than being bolted on later.

## Isolation

Every execution module runs isolated. The target isolation is the **process
boundary**, with untrusted, model-generated code in the **VM sandbox**
([16-open-questions.md](16-open-questions.md), #23). The starting mechanism on
Linux is `namespaces`, `seccomp` and `cgroups`. Stronger sandboxes (gVisor,
Firecracker) are not early requirements; they are added if the process and VM
boundaries prove insufficient. See [09-security-model.md](09-security-model.md).

**Stage 0 is an exception, by design.** It runs **in-process, and only trusted,
self-written code** ([RFC 0002](rfc/0002-stage0-execution-contract.md)). The
runtime MUST talk to an **execution interface** so that isolation can be
introduced later without redesigning the runtime:

- Stage 0 — in-process executor (trusted code only)
- Stage 1 — process executor
- later — hardened VM sandbox

Untrusted or model-generated code MUST NOT run through the trusted in-process
path, and Stage 0 MUST NOT claim that process isolation or a VM sandbox exists.

## Concurrency

Concurrency is **async/await with channel-based communication**
([16-open-questions.md](16-open-questions.md), #24). A full actor model is not
introduced up front; channels carry data between Capabilities and modules, and
the module ABI ([06-adaptive-compiler.md](06-adaptive-compiler.md)) defines the
asynchronous rules across a module boundary.

## Related documents

- [04-capability-model.md](04-capability-model.md) — the units that are composed.
- [06-adaptive-compiler.md](06-adaptive-compiler.md) — what emits the modules.
- [10-adaptation-transactions.md](10-adaptation-transactions.md) — how a change
  is applied atomically.

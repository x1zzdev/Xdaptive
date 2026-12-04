# 06 · Adaptive Compiler

The Adaptive Compiler turns AIR into an executable structure and is the
component accountable for what actually runs. A model generates or proposes;
the compiler is what the OS trusts.

The compiler is not merely a code generator. It analyses the composition and
execution plan the OS manages and lowers it into a structure that is safe and
efficient.

## Pipeline

The pipeline, in order. Each step is marked with its Stage 0 reference
implementation status; an unmarked target step is architecture, not a current
guarantee.

1. **AIR Parser** — produce an AST from an AIR document. `[Stage 0: implemented]`
2. **AST construction** — a structured tree of the composition and change.
   `[Stage 0: implemented]`
3. **Static type checking** — every connection type-compatible
   ([04-capability-model.md](04-capability-model.md)). `[partially implemented]`:
   only a panel's UI extension-point match is checked; connection type
   compatibility is not.
4. **Semantic analysis** — bind names, resolve Capabilities, reject
   contradictions. `[partially implemented]`: alias resolution and the panel match
   run at validation; Capability-ID resolution runs at lowering.
5. **Typed IR** — a checked representation with types attached.
   `[not implemented]`
6. **Dependency analysis** — the Capability dependency graph.
   `[not implemented]`
7. **Data-flow analysis** — where data is produced, transformed and consumed.
   `[not implemented]`
8. **Execution-plan optimisation** — order, fuse, and eliminate redundant work.
   `[not implemented]`
9. **Incremental compilation** — recompile only what a change touched.
   `[not implemented]`
10. **Code and module generation** — emit the execution modules.
    `[partially implemented]`: gate lowering and plan lowering are implemented;
    the native backend and full module generation are not.
11. **Hand-off** — deliver a verified execution plan to the runtime.
    `[partially implemented]`: a resolved `AdaptationPlan` reaches the runtime; a
    full execution plan does not.

## Native or bytecode

Execution modules are **hybrid**: native object code and a project bytecode
path, unified by a module ABI ([16-open-questions.md](16-open-questions.md),
#20, #21). The choice is **not** made from the code's origin. It is made from the
analysis and the trust the compiler can establish:

- A Capability may be compiled **native** when static analysis, the verification
  level, and the execution permissions it needs all support it — **including a
  Capability a model generated**, once it has been analysed and proven safe.
- A Capability runs as **bytecode** when its safety cannot yet be established.
- Bytecode is **not** trusted by virtue of being bytecode. The runtime MUST still
  verify memory access, syscalls and resource use, and the VM itself is part of
  the attack surface ([09-security-model.md](09-security-model.md)).

The direction is to start safe and raise performance as trust is earned:
initially a Capability may run as bytecode, and a later compiler pass MAY
recompile a verified Capability to native. That recompilation is a **future
extension**, not a Stage 0 feature
([11-performance.md](11-performance.md), #68).

## The bytecode VM and the native backend

- The bytecode path is a **minimal project VM** (#20), and it is a **stack
  machine** (#79). A stack machine keeps the instruction format simple, the
  generator easy, and the stack state easy to verify statically. A register
  machine is a later performance option.
- **Static verification is mandatory** (#79). Before execution the verifier MUST
  check: every instruction is valid; the stack neither underflows nor overflows;
  every branch target is valid; the stack state agrees across branch paths;
  operand types match; and no disallowed memory access or instruction appears.
  Invalid bytecode is **rejected before it runs**, not caught at runtime.
- **The bytecode is typed.** The compiler lowers typed AIR to bytecode that
  carries **AIR's own type ids** on each value slot, and the verifier checks that
  every operation respects them. The verifier is therefore **not a second type
  system**: it enforces the same nominal type vocabulary structurally, in one
  pass with the structural checks, so a verified module cannot violate the AIR
  type contract. This is what closes the gap between "verification passed" and
  "AIR-compatible".
- **Resource limits are threefold.** Verification is not execution safety, so
  three limits cover what it cannot: an **instruction budget** (a deterministic,
  gas-like counter that works across a process boundary), a **wall-clock
  timeout** as a backstop for blocked I/O, and a **per-module memory ceiling**.
  Stage 0 implements the budget structure.
- **A canonical disassembly** is part of the VM specification: a stable textual
  form of a module, used for golden tests, debugging and review. Without a
  canonical form, bytecode golden tests are brittle.
- The native backend's first candidate is **LLVM** (#21). Cranelift is compared
  when fast compilation and JIT matter more than peak code quality.

The verifier is part of the trusted computing base, so its own correctness
matters: a verifier bug is a security bug, not a correctness bug. Stage 0 treats
the verifier as a **known risk mitigated by design** — a small, auditable
instruction set, fuzzing and property tests — and puts **formal verification of
the verifier** on the Stage 3 roadmap, alongside the contract engine (#36).

### The Stage 0 instruction set

The Stage 0 instruction set is deliberately small and scalar; it is the seed the
PoC grows from, and every addition is an RFC. A module carries an ABI
declaration, the number of leading local slots that are its parameters, an
optional result type, the types of all local slots, and a sequence of
instructions.

Values are `Int`, `Float`, `Bool` and `String`. Table, tensor, nominal and
handle-backed values arrive with the ABI wire format (RFC 0005); they are not
part of the scalar skeleton. Branches use **absolute** instruction indices, and
the entry runs with an empty stack: parameters are read through `load_local`.

| Instruction | Stack effect | Notes |
|---|---|---|
| `push_int n` | `[] -> [Int]` | |
| `push_float x` | `[] -> [Float]` | |
| `push_bool b` | `[] -> [Bool]` | |
| `push_string s` | `[] -> [String]` | |
| `add_int`, `sub_int`, `mul_int`, `div_int` | `[Int, Int] -> [Int]` | `div_int` by zero is a runtime error |
| `add_float`, `sub_float`, `mul_float`, `div_float` | `[Float, Float] -> [Float]` | |
| `eq_int`, `lt_int` | `[Int, Int] -> [Bool]` | |
| `eq_float`, `lt_float` | `[Float, Float] -> [Bool]` | |
| `pop` | `[T] -> []` | |
| `dup` | `[T] -> [T, T]` | |
| `load_local i` | `[] -> [locals[i]]` | |
| `store_local i` | `[locals[i]] -> []` | |
| `jump t` | `[] -> []` | absolute target index |
| `jump_if_false t` | `[Bool] -> []` | absolute target index |
| `return` | terminal | the stack MUST match the result type |

### The verifier

Verification is static and mandatory; invalid bytecode is rejected before it
runs. The verifier checks:

- every local index and branch target is in range;
- the stack never underflows or overflows a fixed ceiling;
- the stack state agrees across every branch path that merges;
- every operand has the type the instruction requires;
- every reachable path ends at `return`, and the stack at `return` matches the
  declared result type exactly (`[T]` for a `T` result, `[]` for none).

The verifier tracks an abstract stack of value types. Two paths that reach the
same instruction MUST arrive with the same stack shape; otherwise the module is
rejected. Because the checks are structural and use the same scalar type
vocabulary the compiler lowers from AIR, a verified module cannot violate the
scalar type contract. Unreachable instructions are still checked for a valid
local index and branch target, but their stack effect is not type-checked; a
module that cannot reach a `return` on every live path is rejected.

### Canonical disassembly

`disassemble` renders a module in a stable textual form: a fixed-width
instruction index, a lower-case mnemonic and its operand, one instruction per
line. Golden tests compare this form, so it MUST NOT change without a version
bump of the bytecode schema.

### Call and return validation

A module **declares** its ABI requirement and supported range; the runtime
**validates** it before a call:

1. check the declaration against the runtime's own ABI version and reject an
   incompatible module — a different major is incompatible, and a minor MUST
   fall inside the declared range;
2. check the argument count and each argument's type against the parameter list;
3. run the verified module under an **instruction budget**;
4. check the returned value against the declared result type.

Stage 0 runs in-process and resolves the awaited result immediately; the call
boundary is shaped so a later executor can return before resolution without a
protocol change. Large-data handles, the trace context and the asynchronous
result handle are specified by the ABI wire format (RFC 0005).

### Stage 0 lowering: the gate module

AIR is a declarative DSL with no executable logic, so the only computation it
carries is an **assertion** — a gate (`when`) or a contract (`requires`/`ensures`)
— which is a single typed comparison over a port
([05-adaptive-ir.md](05-adaptive-ir.md)). The first thing the Stage 0 compiler
lowers is therefore a **gate**; a contract is representation only until Stage 3
([RFC 0002](rfc/0002-stage0-execution-contract.md), #18).

A gate `alias.port <comparator> literal` lowers to a module whose single
parameter is the port value and whose result is a `Bool`. The parameter's type is
the literal's type, because an assertion compares the port and the literal at one
type; the module declares `result: Bool` and the verifier enforces it. The module
decides **whether** a Capability runs; it never contains the Capability's
execution logic.

The comparison is expressed with the existing instruction set — no instruction is
added for Stage 0:

| Comparator | `Int` / `Float` | `Bool` |
|---|---|---|
| `==` | `eq_int` / `eq_float` | branch |
| `!=` | `eq`, then invert on the false path | branch |
| `<` | `lt_int` / `lt_float` | rejected |
| `<=` | `lt`, then `eq` on the false path | rejected |
| `>` | `lt` with the operands swapped | rejected |
| `>=` | `<=` with the operands swapped | rejected |

A **`String` comparison** and an **ordering comparison over a `Bool`** are not
lowerable at Stage 0: the compiler rejects them rather than emit code it cannot
verify. The compiler verifies every module it emits before returning it, so an
unverifiable plan is a failure, not a warning (see *The compiler is the trust
boundary*, below).

The runtime evaluates a gated Capability's gate module first and runs the
Capability only when the gate returns `true`. A gate error and a Capability error
are distinct, and a gate error MUST NOT fall back to running the Capability — the
decision is **fail-closed** ([07-execution-model.md](07-execution-model.md)).

### Stage 0 lowering: the change plan

AIR also carries a change plan (`plan extend`, [05-adaptive-ir.md](05-adaptive-ir.md)).
The compiler lowers a plan to the runtime's **resolved composition-change plan**:
the Capability bindings, replacements, connections and interface-composition
changes to apply, plus the declared state migrations, expressed over the
Workspace's Capability ids. Lowering is a semantic step, so it belongs to the
compiler, not the runtime ([10-adaptation-transactions.md](10-adaptation-transactions.md)).

Every plan item that names a Capability is lowered, not silently dropped:

| Plan item | Lowered to |
|---|---|
| `add capability <id> as <alias>` | a binding of the resolved Capability |
| `replace <alias> with <id>` | a replacement, resolved on both sides |
| `connect <a>.<p> -> <b>.<q>` | a resolved connection edge (`a` and `b` to Capability ids) |
| `interface { panel ... }` | the panels, with each placement resolved to a Capability id |
| `migrate <a> -> <b> [by re-derive]` | a resolved state-migration declaration |

A `connect` port and an `interface` placement resolve their alias the same way a
plan resolves any reference: against the aliases the plan itself `add`s or
`replace`s first, then against the base Workspace. A `migrate` resolves its
**from** end against the base (the pre-change binding) and its **to** end against
the plan (the post-change binding), so a migration that accompanies a `replace`
names the old Capability and the new one. A `goal`, a `type`, a `permission` and
a `resource` do not change composition and are not part of the plan.

A plan names Capabilities by their dotted identity and by alias. Resolving those
names to the registered Capability ids is the Registry's job
([04-capability-model.md](04-capability-model.md), #75): the dotted identity
resolves against the **Registry**, while the alias resolves against the **base
Workspace's AIR source** — the Registry does not know aliases
([RFC 0006](rfc/0006-capability-registry-resolution-surface.md), #98). The compiler
depends only on a **resolver seam** — it MUST NOT depend on a Registry
implementation — and reports an unresolved identity as a compile error rather than
guessing it. The lowered plan carries the composition changes only; the Workspace
version increment is applied by the runtime at commit
([10-adaptation-transactions.md](10-adaptation-transactions.md)).

Validation comes **before** lowering ([05-adaptive-ir.md](05-adaptive-ir.md)):
the compiler validates the plan document against the base Workspace it extends
(schema, aliases and interface composition) and lowers only a plan that passes, so
an unresolved alias is a validation error, never a lowered guess. The compiler
exposes this as **one pipeline step** — validate-then-lower — rather than leaving a
caller to run the two halves in the right order. The Registry composes its own
lookup with that pipeline: it exposes a **combined entry point** that supplies the
`CapabilityFacts` the interface composition is checked against and the resolver
over the base Workspace's aliases, so a caller holding a Registry and the base
Workspace compiles a plan in one call instead of assembling the two inputs by
hand ([04-capability-model.md](04-capability-model.md), #99).

## Implementation languages

The compiler does not privilege one implementation language
([16-open-questions.md](16-open-questions.md), #70). A Module may come from the
project's bytecode, from Rust, from Xz through an adapter, or from another
language, as long as it conforms to the Module ABI. Stage 0 builds and validates
only the bytecode path; a language-specific toolchain is connected through an
**independent adapter** and is never a mandatory dependency of the core.

## The module ABI

The ABI is a **project ABI**, not C ABI as the internal standard (#22). It serves
both native and bytecode modules.

**Stage 0 defines a minimal ABI skeleton** ([RFC 0002](rfc/0002-stage0-execution-contract.md)):

- value passing (the basic rule for input and output values),
- error handling (a common success/failure result rule),
- one asynchronous execution rule (await and receive a result),
- an **explicit ABI version field**.

### Value passing

Value passing is a **normalized ABI plus large-data handles** (#78):

- **Small values** — integers, floats, booleans, strings, small structs — pass by
  value in the normalized ABI, with an explicit type and length.
- **Large data** — arrays, tables, buffers — passes as a **runtime-managed
  handle**, not a raw address.

**Handles are generational and single-owner.** A handle is
`(workspace_epoch, slot, generation)`: the runtime keeps a handle table per
Workspace, and invalidating a slot bumps its generation. A stale handle — from a
freed slot or an earlier Workspace version — is **detected and rejected**, so a
dangling reference is a clean error rather than silent corruption, even
in-process. Ownership is by **move**: creation yields ownership, a call transfers
it, and the receiver either consumes or returns it. Reference counting and
shared/zero-copy handles are a later addition; the generational design leaves
room for them without a redesign.

A handle is **not** zero-copy by itself. Real memory sharing is a later
optimization to be measured, not assumed.

### Trace context

Every module call carries a **trace context** — a trace id and a span id, in the
spirit of W3C `traceparent` — as part of the ABI (#84 follow-up). A trace
therefore survives a module moving to another process in Stage 1 without a
protocol change, and the same id links every event of a swap.

### Record encoding

A record crosses the ABI as **Schema ID + presence bitmap + field values**
([16-open-questions.md](16-open-questions.md), #87):

- The **Schema ID** references a schema definition; field order follows it.
- The **presence bitmap** has one bit per field, in schema order, recording only
  whether the field is present.
- `Option<T>`'s `None` is a **separate value tag**, not a bitmap bit.
- Empty data and absence are different and MUST be distinguishable.
- Unknown fields are handled by the ABI version and extension rules.

Presence and `Option` stay separate all the way through the ABI, exactly as they
are in AIR ([05-adaptive-ir.md](05-adaptive-ir.md)).

Deferred to later RFCs, based on implementation evidence: complex ownership and
lifetime rules, zero-copy transfer of large data, streaming-transfer details, GPU
memory sharing, and advanced native/VM call optimisation.

### ABI version compatibility

A module **declares** its ABI requirements and supported range; the runtime
**validates** them. The declaration is not self-proving (#88). The manifest
carries:

```text
abi:
  required:  { major: 1, minor: 2 }
  supported: { min: 1.2, max: 1.5 }
```

The runtime reads the module's declared range and validates it against the
runtime's ABI:

- a different **major** is incompatible by default;
- a **minor** follows the defined backward-compatibility rules;
- a module's declaration is verified, not trusted;
- an incompatible module is **rejected**, never converted on the fly;
- an adapter, if present, is a **separate, explicit** conversion path.

Different ABI versions MAY coexist in one Workspace, each module validated on its
own. Stage 0 MUST validate only that one **bytecode** module is called through
this ABI and returns a result; the native backend is not built at Stage 0.

## Incremental compilation

Recompiling the whole Workspace on every change violates principle 5
([15-principles.md](15-principles.md)). The compiler MUST:

- recompile only the Capabilities a change affects, **and the Capabilities that
  depend on a changed dependency** (#25);
- cache dependency analysis keyed by the inputs that produced it, in a **local,
  content-addressed module cache** (#26); a remote registry is a later addition;
- reuse unchanged execution modules;
- keep the incremental result identical to a full compile (checked by a test).

## The compiler is the trust boundary

Because a model may have produced the AIR, the compiler MUST NOT assume the AIR
is benign. In particular:

- It MUST reject a composition that violates its declared permissions.
- It MUST NOT emit code that can escape the isolation boundary.
- It MUST produce a verifiable execution plan; an unverifiable plan is a
  failure, not a warning.

## Related documents

- [05-adaptive-ir.md](05-adaptive-ir.md) — the input.
- [07-execution-model.md](07-execution-model.md) — the modules it emits and how
  they run.
- [11-performance.md](11-performance.md) — the performance the pipeline targets.

//! The PoC gate experiment: AIR declaration → compiler lowering → runtime.
//!
//! Steps 2 and 3 of the minimal experiment (`docs/13-poc.md`): a Capability's
//! gate is expressed in AIR, lowered by the compiler to a verified bytecode
//! module, and evaluated by the runtime **before** the Capability runs. A passing
//! gate runs the Capability; a blocking gate does not.

use adaptive_compiler::compile_gate;
use adaptive_core::{TaskGoal, Workspace, WorkspaceId};
use adaptive_ir::{Declaration, parse, validate};
use adaptive_vm::{
    AbiDeclaration, AbiVersion, CallContext, Instruction, Module, Value, ValueType, verify,
};
use adaptive_workspace_runtime::{
    GateOutcome, InProcessExecutor, Lifecycle, Trust, WorkspaceRuntime,
};

/// The PoC workspace: a CSV reader and a gated viewer, wired reader to viewer.
const AIR: &str = r#"
air 0.1;

workspace "sales-analysis" {
    goal "Analyse sales.csv and show the data"

    capability csv.reader as reader
    capability data.viewer as viewer when reader.has_rows == true

    connect reader.rows -> viewer.input
}
"#;

/// The Capability's execution module: `a + b`, standing in for the data engine.
fn capability_module() -> Module {
    Module {
        abi: AbiDeclaration::new(
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
            AbiVersion::new(1, 0),
        ),
        param_count: 2,
        result: Some(ValueType::Int),
        locals: vec![ValueType::Int, ValueType::Int],
        code: vec![
            Instruction::LoadLocal(0),
            Instruction::LoadLocal(1),
            Instruction::AddInt,
            Instruction::Return,
        ],
    }
}

/// An initialized runtime over the PoC workspace.
fn runtime() -> WorkspaceRuntime<InProcessExecutor> {
    let mut runtime = WorkspaceRuntime::create(
        Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales")),
        InProcessExecutor::new(),
    );
    runtime.initialize().expect("initialize succeeds");
    runtime
}

/// The compiled gate of the viewer declared in [`AIR`].
fn compiled_gate() -> adaptive_compiler::CompiledGate {
    let document = parse(AIR).expect("AIR parses");
    assert!(validate(&document).is_empty(), "AIR validates");
    let Declaration::Workspace(workspace) = &document.declaration else {
        panic!("expected a workspace");
    };
    let viewer = workspace
        .capabilities()
        .find(|capability| capability.alias == "viewer")
        .expect("viewer is declared");
    let gate = viewer.gate.as_ref().expect("viewer carries a gate");
    compile_gate(gate).expect("the gate lowers")
}

#[test]
fn a_passing_gate_runs_the_capability() {
    let gate = compiled_gate();
    let capability = capability_module();
    let capability = verify(&capability).expect("the capability module verifies");
    let mut runtime = runtime();

    let outcome = runtime
        .execute_gated(
            &gate.verified(),
            &[Value::Bool(true)],
            &capability,
            Trust::Trusted,
            &[Value::Int(2), Value::Int(3)],
            &CallContext::default(),
        )
        .expect("gated execute succeeds");

    assert_eq!(outcome, GateOutcome::Executed(Some(Value::Int(5))));
    assert_eq!(runtime.lifecycle(), Lifecycle::Running);
}

#[test]
fn a_blocking_gate_does_not_run_the_capability() {
    let gate = compiled_gate();
    let capability = capability_module();
    let capability = verify(&capability).expect("the capability module verifies");
    let mut runtime = runtime();

    let outcome = runtime
        .execute_gated(
            &gate.verified(),
            &[Value::Bool(false)],
            &capability,
            Trust::Trusted,
            &[Value::Int(2), Value::Int(3)],
            &CallContext::default(),
        )
        .expect("gated execute succeeds");

    assert_eq!(outcome, GateOutcome::Blocked);
    assert_eq!(runtime.lifecycle(), Lifecycle::Initialized);
}

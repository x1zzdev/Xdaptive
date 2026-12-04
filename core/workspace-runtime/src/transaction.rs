//! The Stage 0 adaptation transaction skeleton.
//!
//! Changing a Workspace in place is dangerous, so
//! `docs/10-adaptation-transactions.md` applies every change as a transaction:
//! snapshot, plan, validate, stage, test, commit, rollback. This module is the
//! minimal, in-memory realization of that procedure. A change is prepared
//! against a **candidate** copy of the Workspace, the running Workspace is
//! untouched until the candidate passes its test, and the commit swaps the whole
//! Workspace in one step, so the Workspace is never observed half-changed
//! ([`WorkspaceRuntime::adapt`](crate::WorkspaceRuntime::adapt)).
//!
//! The plan is the **resolved** change plan: composition changes over
//! [`CapabilityId`]s ([`AdaptationPlan`](adaptive_core::AdaptationPlan)). Mapping
//! an AIR `plan`'s Capability identities and aliases to them is the Registry's
//! job ([04-capability-model.md](../../docs/04-capability-model.md), #75) and the
//! compiler performs the lowering ([06-adaptive-compiler.md](../../docs/06-adaptive-compiler.md));
//! it is not invented here. The transaction shape is settled by
//! [10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md); the
//! on-disk storage and transaction model remain open (#67).

use core::fmt;

use adaptive_core::{
    AdaptationPlan, CapabilityId, Connection, Migration, PlanOp, Port, Workspace, WorkspaceVersion,
};

/// A reason a plan is not valid against the current composition
/// ([10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md),
/// step 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// The plan binds a Capability that is already bound.
    AlreadyBound {
        /// The Capability that is already bound.
        capability: CapabilityId,
    },
    /// The plan unbinds or replaces a Capability that is not bound.
    UnknownCapability {
        /// The Capability that is not bound.
        capability: CapabilityId,
    },
    /// The plan replaces a Capability with itself.
    ReplaceUnchanged {
        /// The Capability named on both sides of the replacement.
        capability: CapabilityId,
    },
    /// The plan adds a connection that is already present.
    AlreadyConnected {
        /// The producing port of the duplicate connection.
        from: Port,
        /// The consuming port of the duplicate connection.
        to: Port,
    },
    /// The plan adds a panel whose name is already in the composition.
    DuplicatePanel {
        /// The panel name that is already present.
        panel: String,
    },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyBound { capability } => {
                write!(f, "Capability {capability:?} is already bound")
            }
            Self::UnknownCapability { capability } => {
                write!(f, "Capability {capability:?} is not bound")
            }
            Self::ReplaceUnchanged { capability } => {
                write!(f, "Capability {capability:?} cannot replace itself")
            }
            Self::AlreadyConnected { from, to } => {
                write!(f, "connection {from:?} -> {to:?} is already present")
            }
            Self::DuplicatePanel { panel } => {
                write!(f, "panel `{panel}` is already in the interface composition")
            }
        }
    }
}

impl std::error::Error for PlanError {}

/// The result of staging a plan (steps 3 and 4 of
/// [10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md)).
///
/// The **candidate** is the Workspace with the composition changes applied; it is
/// committed by the caller only after it passes its test. The **migrations** are
/// the plan's `migrate` declarations, in plan order, that the stage validated
/// against the composition. They are handed to the test step as the state
/// owner's instruction ([07-execution-model.md](../../docs/07-execution-model.md));
/// staging validates them but does not move state.
#[derive(Debug)]
pub(crate) struct Staged {
    /// The candidate Workspace with the composition changes applied.
    pub(crate) workspace: Workspace,
    /// The validated `migrate` declarations, in plan order.
    pub(crate) migrations: Vec<Migration>,
}

/// Stages `plan` against `workspace` (steps 3 and 4 of
/// [10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md)).
///
/// It validates each operation against the composition as it evolves and applies
/// it to a copy. A `connect` adds an edge and an `interface` panel adds a panel,
/// each rejected fail-closed when it duplicates one already present; a `migrate`
/// is validated against the composition (both ends bound) but does not change it
/// ([07-execution-model.md](../../docs/07-execution-model.md)). The input
/// `workspace` is not touched, and the version is left unchanged: the increment
/// is applied by the commit, not by staging. The returned candidate is committed
/// by the caller only after it passes its test, and the validated migrations are
/// carried with it for that test.
///
/// # Errors
///
/// Returns a [`PlanError`] when an operation names a Capability that is not bound
/// (or is already bound), replaces a Capability with itself, adds a connection
/// that is already present, or adds a panel whose name is already in the
/// composition.
pub(crate) fn stage(workspace: &Workspace, plan: &AdaptationPlan) -> Result<Staged, PlanError> {
    let mut candidate = workspace.clone();
    let mut migrations = Vec::new();
    for op in plan.ops() {
        match op {
            PlanOp::Bind(capability) => {
                if is_bound(&candidate, *capability) {
                    return Err(PlanError::AlreadyBound {
                        capability: *capability,
                    });
                }
                candidate.bind(*capability);
            }
            PlanOp::Unbind(capability) => {
                if !unbind(&mut candidate, *capability) {
                    return Err(PlanError::UnknownCapability {
                        capability: *capability,
                    });
                }
            }
            PlanOp::Replace { from, to } => {
                if from == to {
                    return Err(PlanError::ReplaceUnchanged { capability: *from });
                }
                if !replace(&mut candidate, *from, *to) {
                    return Err(PlanError::UnknownCapability { capability: *from });
                }
            }
            PlanOp::Connect(connection) => {
                if is_connected(&candidate, connection) {
                    return Err(PlanError::AlreadyConnected {
                        from: connection.from.clone(),
                        to: connection.to.clone(),
                    });
                }
                candidate.connections.push(connection.clone());
            }
            PlanOp::AddPanel(panel) => {
                if candidate.interface.iter().any(|p| p.name == panel.name) {
                    return Err(PlanError::DuplicatePanel {
                        panel: panel.name.clone(),
                    });
                }
                candidate.interface.push(panel.clone());
            }
            PlanOp::Migrate(migration) => {
                // The runtime validates the declared migration against the
                // composition; it does not change it. The **from** end is the
                // pre-change Capability, so it may have been replaced away and is
                // checked against the snapshot or the candidate; the **to** end is
                // the post-change Capability and must be bound in the candidate.
                // The state move itself is the state owner's job (`docs/07`).
                if !is_bound(workspace, migration.from) && !is_bound(&candidate, migration.from) {
                    return Err(PlanError::UnknownCapability {
                        capability: migration.from,
                    });
                }
                if !is_bound(&candidate, migration.to) {
                    return Err(PlanError::UnknownCapability {
                        capability: migration.to,
                    });
                }
                migrations.push(*migration);
            }
        }
    }
    Ok(Staged {
        workspace: candidate,
        migrations,
    })
}

/// Whether `connection`'s endpoints are already connected in `workspace`.
fn is_connected(workspace: &Workspace, connection: &Connection) -> bool {
    workspace
        .connections
        .iter()
        .any(|existing| existing.from == connection.from && existing.to == connection.to)
}

/// Whether `capability` is bound in `workspace`.
fn is_bound(workspace: &Workspace, capability: CapabilityId) -> bool {
    workspace
        .capabilities
        .iter()
        .any(|binding| binding.capability == capability)
}

/// Removes `capability`; returns whether it was bound.
fn unbind(workspace: &mut Workspace, capability: CapabilityId) -> bool {
    let before = workspace.capabilities.len();
    workspace
        .capabilities
        .retain(|binding| binding.capability != capability);
    workspace.capabilities.len() != before
}

/// Replaces `from` with `to`; returns whether `from` was bound.
fn replace(workspace: &mut Workspace, from: CapabilityId, to: CapabilityId) -> bool {
    match workspace
        .capabilities
        .iter_mut()
        .find(|binding| binding.capability == from)
    {
        Some(binding) => {
            binding.capability = to;
            true
        }
        None => false,
    }
}

/// Adds `delta` to `version` component-wise, saturating at the maximum.
pub(crate) fn bumped(version: WorkspaceVersion, delta: WorkspaceVersion) -> WorkspaceVersion {
    WorkspaceVersion {
        software: version.software.saturating_add(delta.software),
        workflow: version.workflow.saturating_add(delta.workflow),
        interface: version.interface.saturating_add(delta.interface),
        data: version.data.saturating_add(delta.data),
    }
}

#[cfg(test)]
mod tests {
    use adaptive_core::{
        AdaptationPlan, CapabilityId, Connection, InterfacePanel, Migration, Passing, PlanOp, Port,
        TaskGoal, Workspace, WorkspaceId, WorkspaceVersion,
    };

    use super::{PlanError, stage};

    fn workspace() -> Workspace {
        let mut workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));
        workspace.bind(CapabilityId::new(10));
        workspace
    }

    fn plan(ops: Vec<PlanOp>) -> AdaptationPlan {
        AdaptationPlan::new(ops)
    }

    #[test]
    fn a_bind_adds_a_capability() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Bind(CapabilityId::new(20))]),
        )
        .expect("the plan stages");

        assert_eq!(staged.workspace.capabilities.len(), 2);
        assert_eq!(
            staged.workspace.capabilities[1].capability,
            CapabilityId::new(20)
        );
    }

    #[test]
    fn an_unbind_removes_a_capability() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Unbind(CapabilityId::new(10))]),
        )
        .expect("the plan stages");

        assert!(staged.workspace.capabilities.is_empty());
    }

    #[test]
    fn a_replace_swaps_the_implementation() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Replace {
                from: CapabilityId::new(10),
                to: CapabilityId::new(20),
            }]),
        )
        .expect("the plan stages");

        assert_eq!(
            staged.workspace.capabilities[0].capability,
            CapabilityId::new(20)
        );
    }

    #[test]
    fn staging_leaves_the_version_unchanged() {
        // The version increment is applied by the commit, not by staging.
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Bind(CapabilityId::new(20))]),
        )
        .expect("the plan stages");

        assert_eq!(staged.workspace.version, WorkspaceVersion::default());
    }

    #[test]
    fn staging_does_not_touch_the_input() {
        let workspace = workspace();
        let _ = stage(&workspace, &plan(vec![PlanOp::Bind(CapabilityId::new(20))]))
            .expect("the plan stages");

        assert_eq!(workspace.capabilities.len(), 1);
        assert_eq!(workspace.version, WorkspaceVersion::default());
    }

    #[test]
    fn binding_a_bound_capability_is_rejected() {
        let error = stage(
            &workspace(),
            &plan(vec![PlanOp::Bind(CapabilityId::new(10))]),
        )
        .expect_err("the plan is invalid");

        assert_eq!(
            error,
            PlanError::AlreadyBound {
                capability: CapabilityId::new(10),
            }
        );
    }

    #[test]
    fn unbinding_an_unknown_capability_is_rejected() {
        let error = stage(
            &workspace(),
            &plan(vec![PlanOp::Unbind(CapabilityId::new(99))]),
        )
        .expect_err("the plan is invalid");

        assert_eq!(
            error,
            PlanError::UnknownCapability {
                capability: CapabilityId::new(99),
            }
        );
    }

    #[test]
    fn replacing_an_unknown_capability_is_rejected() {
        let error = stage(
            &workspace(),
            &plan(vec![PlanOp::Replace {
                from: CapabilityId::new(99),
                to: CapabilityId::new(20),
            }]),
        )
        .expect_err("the plan is invalid");

        assert_eq!(
            error,
            PlanError::UnknownCapability {
                capability: CapabilityId::new(99),
            }
        );
    }

    #[test]
    fn replacing_a_capability_with_itself_is_rejected() {
        let error = stage(
            &workspace(),
            &plan(vec![PlanOp::Replace {
                from: CapabilityId::new(10),
                to: CapabilityId::new(10),
            }]),
        )
        .expect_err("the plan is invalid");

        assert_eq!(
            error,
            PlanError::ReplaceUnchanged {
                capability: CapabilityId::new(10),
            }
        );
    }

    #[test]
    fn operations_are_validated_as_the_composition_evolves() {
        // Binding and then unbinding the same Capability is valid: the second
        // operation sees the composition the first one produced.
        let staged = stage(
            &workspace(),
            &plan(vec![
                PlanOp::Bind(CapabilityId::new(20)),
                PlanOp::Unbind(CapabilityId::new(20)),
            ]),
        )
        .expect("the plan stages");

        assert_eq!(staged.workspace.capabilities.len(), 1);
    }

    #[test]
    fn a_connect_adds_an_edge() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Connect(Connection::new(
                Port::new(CapabilityId::new(10), "rows"),
                Port::new(CapabilityId::new(20), "input"),
                Passing::Value,
            ))]),
        )
        .expect("the plan stages");

        assert_eq!(staged.workspace.connections.len(), 1);
        assert_eq!(staged.workspace.connections[0].from.name, "rows");
    }

    #[test]
    fn a_duplicate_connection_is_rejected() {
        let connection = Connection::new(
            Port::new(CapabilityId::new(10), "rows"),
            Port::new(CapabilityId::new(20), "input"),
            Passing::Value,
        );
        let error = stage(
            &workspace(),
            &plan(vec![
                PlanOp::Connect(connection.clone()),
                PlanOp::Connect(connection),
            ]),
        )
        .expect_err("the plan is invalid");

        assert_eq!(
            error,
            PlanError::AlreadyConnected {
                from: Port::new(CapabilityId::new(10), "rows"),
                to: Port::new(CapabilityId::new(20), "input"),
            }
        );
    }

    #[test]
    fn an_add_panel_adds_a_panel() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::AddPanel(InterfacePanel::new(
                "data",
                vec![CapabilityId::new(10)],
            ))]),
        )
        .expect("the plan stages");

        assert_eq!(staged.workspace.interface.len(), 1);
        assert_eq!(staged.workspace.interface[0].name, "data");
    }

    #[test]
    fn a_duplicate_panel_name_is_rejected() {
        let error = stage(
            &workspace(),
            &plan(vec![
                PlanOp::AddPanel(InterfacePanel::new("data", vec![CapabilityId::new(10)])),
                PlanOp::AddPanel(InterfacePanel::new("data", vec![CapabilityId::new(20)])),
            ]),
        )
        .expect_err("the plan is invalid");

        assert_eq!(
            error,
            PlanError::DuplicatePanel {
                panel: "data".to_string(),
            }
        );
    }

    #[test]
    fn a_migration_does_not_change_the_composition() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Migrate(Migration::new(
                CapabilityId::new(10),
                CapabilityId::new(10),
                true,
            ))]),
        )
        .expect("the plan stages");

        assert_eq!(staged.workspace, workspace());
    }

    #[test]
    fn staging_carries_the_validated_migrations_in_plan_order() {
        let migration = Migration::new(CapabilityId::new(10), CapabilityId::new(10), true);
        let staged = stage(
            &workspace(),
            &plan(vec![
                PlanOp::Migrate(migration),
                PlanOp::Bind(CapabilityId::new(20)),
                PlanOp::Migrate(Migration::new(
                    CapabilityId::new(20),
                    CapabilityId::new(20),
                    false,
                )),
            ]),
        )
        .expect("the plan stages");

        assert_eq!(
            staged.migrations,
            vec![
                migration,
                Migration::new(CapabilityId::new(20), CapabilityId::new(20), false),
            ]
        );
    }

    #[test]
    fn staging_a_plan_without_migrations_carries_none() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Bind(CapabilityId::new(20))]),
        )
        .expect("the plan stages");

        assert!(staged.migrations.is_empty());
    }

    #[test]
    fn a_migration_naming_an_unbound_capability_is_rejected() {
        let error = stage(
            &workspace(),
            &plan(vec![PlanOp::Migrate(Migration::new(
                CapabilityId::new(10),
                CapabilityId::new(99),
                false,
            ))]),
        )
        .expect_err("the plan is invalid");

        assert_eq!(
            error,
            PlanError::UnknownCapability {
                capability: CapabilityId::new(99),
            }
        );
    }
}

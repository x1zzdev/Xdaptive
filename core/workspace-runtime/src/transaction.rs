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

use adaptive_core::{AdaptationPlan, CapabilityId, PlanOp, Workspace, WorkspaceVersion};

/// A reason a plan is not valid against the current composition
/// ([10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md),
/// step 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        }
    }
}

impl std::error::Error for PlanError {}

/// Stages `plan` against `workspace` (steps 3 and 4 of
/// [10-adaptation-transactions.md](../../docs/10-adaptation-transactions.md)).
///
/// It validates each operation against the composition as it evolves and applies
/// it to a copy. The input `workspace` is not touched, and the version is left
/// unchanged: the increment is applied by the commit, not by staging. The
/// returned candidate is committed by the caller only after it passes its test.
///
/// # Errors
///
/// Returns a [`PlanError`] when an operation names a Capability that is not bound
/// (or is already bound) or replaces a Capability with itself.
pub(crate) fn stage(workspace: &Workspace, plan: &AdaptationPlan) -> Result<Workspace, PlanError> {
    let mut candidate = workspace.clone();
    for op in plan.ops() {
        match *op {
            PlanOp::Bind(capability) => {
                if is_bound(&candidate, capability) {
                    return Err(PlanError::AlreadyBound { capability });
                }
                candidate.bind(capability);
            }
            PlanOp::Unbind(capability) => {
                if !unbind(&mut candidate, capability) {
                    return Err(PlanError::UnknownCapability { capability });
                }
            }
            PlanOp::Replace { from, to } => {
                if from == to {
                    return Err(PlanError::ReplaceUnchanged { capability: from });
                }
                if !replace(&mut candidate, from, to) {
                    return Err(PlanError::UnknownCapability { capability: from });
                }
            }
        }
    }
    Ok(candidate)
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
        AdaptationPlan, CapabilityId, PlanOp, TaskGoal, Workspace, WorkspaceId, WorkspaceVersion,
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

        assert_eq!(staged.capabilities.len(), 2);
        assert_eq!(staged.capabilities[1].capability, CapabilityId::new(20));
    }

    #[test]
    fn an_unbind_removes_a_capability() {
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Unbind(CapabilityId::new(10))]),
        )
        .expect("the plan stages");

        assert!(staged.capabilities.is_empty());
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

        assert_eq!(staged.capabilities[0].capability, CapabilityId::new(20));
    }

    #[test]
    fn staging_leaves_the_version_unchanged() {
        // The version increment is applied by the commit, not by staging.
        let staged = stage(
            &workspace(),
            &plan(vec![PlanOp::Bind(CapabilityId::new(20))]),
        )
        .expect("the plan stages");

        assert_eq!(staged.version, WorkspaceVersion::default());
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

        assert_eq!(staged.capabilities.len(), 1);
    }
}

//! Foundational types for Xdaptive.
//!
//! The identifiers and the Workspace identity that the rest of the workspace
//! shares. The model follows `docs/03-workspace.md`; only the parts the
//! specification already names are defined here, and each type is added as its
//! owning document settles it.

use core::fmt;

/// Defines an opaque newtype identifier over `u64`.
macro_rules! define_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u64);

        impl $name {
            /// Creates the identifier from its raw value.
            #[must_use]
            pub const fn new(raw: u64) -> Self {
                Self(raw)
            }

            /// Returns the raw value.
            #[must_use]
            pub const fn get(self) -> u64 {
                self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), self.0)
            }
        }
    };
}

define_id!(
    /// A unique identifier for a [`Workspace`].
    WorkspaceId
);
define_id!(
    /// A unique identifier for a Capability.
    ///
    /// See `docs/04-capability-model.md`.
    CapabilityId
);

/// The independent versions of a Workspace's parts.
///
/// Software configuration, workflow, interface and data are versioned
/// separately, so a change to one does not force a new version of another
/// (`docs/03-workspace.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceVersion {
    /// The software-configuration version.
    pub software: u32,
    /// The workflow version.
    pub workflow: u32,
    /// The interface version.
    pub interface: u32,
    /// The data version.
    pub data: u32,
}

/// The goal of the task a [`Workspace`] serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskGoal(String);

impl TaskGoal {
    /// Creates a goal from its description.
    #[must_use]
    pub fn new(description: impl Into<String>) -> Self {
        Self(description.into())
    }

    /// Returns the description.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The association of a Capability to a [`Workspace`].
///
/// A binding records whether a Capability is enabled and how it is configured
/// (`docs/04-capability-model.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityBinding {
    /// The Capability that is bound.
    pub capability: CapabilityId,
    /// Whether the Capability is enabled in the Workspace.
    pub enabled: bool,
}

/// How a [`Connection`] carries data across an edge
/// (`docs/05-adaptive-ir.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Passing {
    /// Small data, passed by value. The default when the mode is omitted.
    #[default]
    Value,
    /// Shared data, passed by reference.
    Reference,
    /// Large data, streamed.
    Streaming,
}

/// One endpoint of a resolved [`Connection`]: a Capability and a port name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// The Capability the port belongs to.
    pub capability: CapabilityId,
    /// The port name within the Capability.
    pub name: String,
}

impl Port {
    /// Creates a port from its Capability and name.
    #[must_use]
    pub fn new(capability: CapabilityId, name: impl Into<String>) -> Self {
        Self {
            capability,
            name: name.into(),
        }
    }
}

/// A resolved data-flow edge from one Capability's output to another's input
/// (`docs/05-adaptive-ir.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// The producing port.
    pub from: Port,
    /// The consuming port.
    pub to: Port,
    /// How data crosses the edge.
    pub passing: Passing,
}

impl Connection {
    /// Creates a connection with the given endpoints and passing mode.
    #[must_use]
    pub fn new(from: Port, to: Port, passing: Passing) -> Self {
        Self { from, to, passing }
    }
}

/// A resolved interface-composition panel: a named surface and the Capabilities
/// it shows (`docs/03-workspace.md`, RFC 0007).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfacePanel {
    /// The panel name.
    pub name: String,
    /// The Capabilities the panel shows.
    pub capabilities: Vec<CapabilityId>,
}

impl InterfacePanel {
    /// Creates a panel from its name and the Capabilities it shows.
    #[must_use]
    pub fn new(name: impl Into<String>, capabilities: Vec<CapabilityId>) -> Self {
        Self {
            name: name.into(),
            capabilities,
        }
    }
}

/// A resolved state-migration declaration (`docs/07-execution-model.md`).
///
/// It names the Capability the state crosses from and to, and whether the state
/// is moved or re-derived. The runtime validates it; the state move itself is
/// the state owner's job (`docs/10-adaptation-transactions.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Migration {
    /// The Capability the state migrates from.
    pub from: CapabilityId,
    /// The Capability the state migrates to.
    pub to: CapabilityId,
    /// Whether the state is re-derived instead of moved.
    pub re_derive: bool,
}

impl Migration {
    /// Creates a migration between two Capabilities.
    #[must_use]
    pub fn new(from: CapabilityId, to: CapabilityId, re_derive: bool) -> Self {
        Self {
            from,
            to,
            re_derive,
        }
    }
}

/// A persistent, integrated execution environment for one task.
///
/// This is the identity and composition of a Workspace. The workflow,
/// interface, data and history parts are added as their owning documents settle
/// them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    /// The Workspace identifier.
    pub id: WorkspaceId,
    /// The goal of the task.
    pub goal: TaskGoal,
    /// The current independent versions of the parts.
    pub version: WorkspaceVersion,
    /// The Capabilities bound to the Workspace.
    pub capabilities: Vec<CapabilityBinding>,
    /// The resolved data-flow connections between Capabilities.
    pub connections: Vec<Connection>,
    /// The resolved interface composition: the panels and what they show.
    pub interface: Vec<InterfacePanel>,
}

impl Workspace {
    /// Creates an empty Workspace for `goal` at version zero.
    #[must_use]
    pub fn new(id: WorkspaceId, goal: TaskGoal) -> Self {
        Self {
            id,
            goal,
            version: WorkspaceVersion::default(),
            capabilities: Vec::new(),
            connections: Vec::new(),
            interface: Vec::new(),
        }
    }

    /// Binds a Capability, enabled by default.
    pub fn bind(&mut self, capability: CapabilityId) {
        self.capabilities.push(CapabilityBinding {
            capability,
            enabled: true,
        });
    }

    /// Returns the enabled Capabilities.
    pub fn enabled(&self) -> impl Iterator<Item = &CapabilityBinding> {
        self.capabilities.iter().filter(|binding| binding.enabled)
    }
}

/// One composition change in an [`AdaptationPlan`].
///
/// A plan is expressed over [`CapabilityId`]s. Mapping an AIR `plan`'s aliases
/// and dotted identities to them is the Registry's job
/// (`docs/04-capability-model.md`, #75); the compiler performs that lowering
/// before the plan reaches the runtime (`docs/06-adaptive-compiler.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanOp {
    /// Add a Capability to the composition.
    Bind(CapabilityId),
    /// Remove a Capability from the composition.
    Unbind(CapabilityId),
    /// Swap the Capability bound as `from` for `to`.
    Replace {
        /// The Capability currently bound.
        from: CapabilityId,
        /// The Capability that takes its place.
        to: CapabilityId,
    },
    /// Add a resolved data-flow connection.
    Connect(Connection),
    /// Add a resolved panel to the interface composition.
    AddPanel(InterfacePanel),
    /// Declare a resolved state migration across the change.
    ///
    /// The runtime validates the declaration against the composition; the state
    /// move itself is performed by the state owner (`docs/07-execution-model.md`).
    Migrate(Migration),
}

/// The composition changes a change applies
/// (`docs/10-adaptation-transactions.md`).
///
/// It carries the operations only. The Workspace version increment is **not**
/// part of the plan, because a plan may be previewed or rolled back before it
/// commits; the runtime applies the increment at commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdaptationPlan {
    ops: Vec<PlanOp>,
}

impl AdaptationPlan {
    /// Creates a plan from its composition changes.
    #[must_use]
    pub fn new(ops: Vec<PlanOp>) -> Self {
        Self { ops }
    }

    /// The composition changes, in order.
    #[must_use]
    pub fn ops(&self) -> &[PlanOp] {
        &self.ops
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AdaptationPlan, CapabilityBinding, CapabilityId, Connection, InterfacePanel, Migration,
        Passing, PlanOp, Port, TaskGoal, Workspace, WorkspaceId,
    };

    #[test]
    fn new_workspace_starts_empty_at_version_zero() {
        let workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));

        assert_eq!(workspace.id, WorkspaceId::new(1));
        assert_eq!(workspace.goal.as_str(), "analyse sales");
        assert_eq!(workspace.version, Default::default());
        assert_eq!(workspace.capabilities.len(), 0);
    }

    #[test]
    fn bind_adds_an_enabled_capability() {
        let mut workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));
        workspace.bind(CapabilityId::new(10));

        assert_eq!(workspace.capabilities.len(), 1);
        assert_eq!(workspace.enabled().count(), 1);
    }

    #[test]
    fn disabled_capabilities_are_not_enabled() {
        let mut workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));
        workspace.capabilities.push(CapabilityBinding {
            capability: CapabilityId::new(10),
            enabled: false,
        });

        assert_eq!(workspace.enabled().count(), 0);
    }

    #[test]
    fn identifiers_are_opaque_but_comparable() {
        assert_eq!(WorkspaceId::new(7).get(), 7);
        assert!(WorkspaceId::new(7) < WorkspaceId::new(8));
        assert_eq!(format!("{:?}", WorkspaceId::new(7)), "WorkspaceId(7)");
    }

    #[test]
    fn a_plan_keeps_its_operations_in_order() {
        let ops = vec![
            PlanOp::Bind(CapabilityId::new(1)),
            PlanOp::Replace {
                from: CapabilityId::new(1),
                to: CapabilityId::new(2),
            },
        ];
        let plan = AdaptationPlan::new(ops.clone());

        assert_eq!(plan.ops(), ops.as_slice());
    }

    #[test]
    fn a_new_workspace_has_no_connections_or_interface() {
        let workspace = Workspace::new(WorkspaceId::new(1), TaskGoal::new("analyse sales"));

        assert!(workspace.connections.is_empty());
        assert!(workspace.interface.is_empty());
    }

    #[test]
    fn a_connection_panel_and_migration_carry_resolved_capabilities() {
        let connection = Connection::new(
            Port::new(CapabilityId::new(1), "rows"),
            Port::new(CapabilityId::new(2), "input"),
            Passing::Value,
        );
        assert_eq!(connection.from.capability, CapabilityId::new(1));
        assert_eq!(connection.to.name, "input");
        assert_eq!(connection.passing, Passing::Value);

        let panel = InterfacePanel::new("data", vec![CapabilityId::new(2)]);
        assert_eq!(panel.name, "data");
        assert_eq!(panel.capabilities, vec![CapabilityId::new(2)]);

        let migration = Migration::new(CapabilityId::new(1), CapabilityId::new(2), true);
        assert_eq!(migration.from, CapabilityId::new(1));
        assert_eq!(migration.to, CapabilityId::new(2));
        assert!(migration.re_derive);
    }
}

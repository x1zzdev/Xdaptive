//! The Stage 0 AIR validator skeleton.
//!
//! `docs/05-adaptive-ir.md` requires five validation steps before execution:
//! parse, type check, dependency check, permission check and resource check.
//! The parser covers the parse step. This module implements the checks that need
//! no registry or manifest — the schema-version rule and the internal
//! consistency of aliases — and is the seam where the registry-backed steps
//! attach. A plan is checked for duplicate bindings only, because the aliases it
//! extends live in the base workspace, which the validator does not yet hold.

use core::fmt;
use std::collections::HashSet;

use crate::ast::{
    BodyItem, CapabilityDecl, Declaration, Document, InterfaceDecl, PlanDecl, PlanItem,
    SchemaVersion, WorkspaceDecl, WorkspaceItem,
};

/// The major schema version the Stage 0 compiler accepts.
const SUPPORTED_MAJOR: u32 = 0;
/// The newest minor schema version the Stage 0 compiler accepts.
const SUPPORTED_MINOR: u32 = 1;

/// A problem found while validating an AIR document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationError {
    /// The document's major schema version is not supported.
    UnsupportedSchemaMajor {
        /// The major version the document declares.
        found: u32,
    },
    /// The document's minor schema version is newer than supported.
    UnsupportedSchemaMinor {
        /// The minor version the document declares.
        found: u32,
    },
    /// Two Capabilities are bound to the same alias.
    DuplicateAlias {
        /// The alias that is declared more than once.
        alias: String,
    },
    /// A port or panel reference names an alias the workspace does not declare.
    UnknownAlias {
        /// The alias that is not declared.
        alias: String,
    },
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchemaMajor { found } => {
                write!(f, "unsupported AIR schema major version {found}")
            }
            Self::UnsupportedSchemaMinor { found } => {
                write!(f, "unsupported AIR schema minor version {found}")
            }
            Self::DuplicateAlias { alias } => {
                write!(f, "alias `{alias}` is declared more than once")
            }
            Self::UnknownAlias { alias } => {
                write!(f, "alias `{alias}` is not declared")
            }
        }
    }
}

impl std::error::Error for ValidationError {}

/// Validates a parsed AIR document, returning every problem found.
///
/// An empty result means the document passed the checks implemented at Stage 0.
#[must_use]
pub fn validate(document: &Document) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    check_schema(document.schema, &mut errors);
    match &document.declaration {
        Declaration::Workspace(workspace) => validate_workspace(workspace, &mut errors),
        Declaration::Plan(plan) => validate_plan(plan, &mut errors),
    }
    errors
}

/// Enforces the schema-version rule of RFC 0003 §1.
fn check_schema(schema: SchemaVersion, errors: &mut Vec<ValidationError>) {
    if schema.major != SUPPORTED_MAJOR {
        errors.push(ValidationError::UnsupportedSchemaMajor {
            found: schema.major,
        });
    } else if schema.minor > SUPPORTED_MINOR {
        errors.push(ValidationError::UnsupportedSchemaMinor {
            found: schema.minor,
        });
    }
}

/// Checks a workspace's aliases and the references to them.
fn validate_workspace(workspace: &WorkspaceDecl, errors: &mut Vec<ValidationError>) {
    let aliases: Vec<&str> = workspace
        .capabilities()
        .map(|capability| capability.alias.as_str())
        .collect();
    report_duplicates(&aliases, errors);
    for item in &workspace.items {
        match item {
            WorkspaceItem::Capability(capability) => check_capability(capability, &aliases, errors),
            WorkspaceItem::Connect(connection) => {
                check_alias(&connection.from.alias, &aliases, errors);
                check_alias(&connection.to.alias, &aliases, errors);
            }
            WorkspaceItem::Interface(interface) => check_interface(interface, &aliases, errors),
            WorkspaceItem::Goal(_)
            | WorkspaceItem::Type(_)
            | WorkspaceItem::Permission(_)
            | WorkspaceItem::Resource(_) => {}
        }
    }
}

/// Checks a plan's own bindings for duplicates.
fn validate_plan(plan: &PlanDecl, errors: &mut Vec<ValidationError>) {
    let mut aliases = Vec::new();
    for item in &plan.items {
        match item {
            PlanItem::Add(capability) => aliases.push(capability.alias.as_str()),
            PlanItem::Replace(replace) => aliases.push(replace.alias.as_str()),
            _ => {}
        }
    }
    report_duplicates(&aliases, errors);
}

/// Checks the ports a Capability's contracts and gate reference.
fn check_capability(
    capability: &CapabilityDecl,
    aliases: &[&str],
    errors: &mut Vec<ValidationError>,
) {
    for item in &capability.body {
        match item {
            BodyItem::Requires(assertion) | BodyItem::Ensures(assertion) => {
                check_alias(&assertion.port.alias, aliases, errors);
            }
            BodyItem::Setting(_) => {}
        }
    }
    if let Some(gate) = &capability.gate {
        check_alias(&gate.port.alias, aliases, errors);
    }
}

/// Checks the aliases a panel shows.
fn check_interface(interface: &InterfaceDecl, aliases: &[&str], errors: &mut Vec<ValidationError>) {
    for panel in &interface.panels {
        for alias in &panel.capabilities {
            check_alias(alias, aliases, errors);
        }
    }
}

/// Reports every alias that appears more than once.
fn report_duplicates(aliases: &[&str], errors: &mut Vec<ValidationError>) {
    let mut seen = HashSet::new();
    for alias in aliases {
        if !seen.insert(*alias) {
            errors.push(ValidationError::DuplicateAlias {
                alias: (*alias).to_string(),
            });
        }
    }
}

/// Reports `alias` if the workspace does not declare it.
fn check_alias(alias: &str, aliases: &[&str], errors: &mut Vec<ValidationError>) {
    if !aliases.contains(&alias) {
        errors.push(ValidationError::UnknownAlias {
            alias: alias.to_string(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{ValidationError, validate};
    use crate::parse;

    #[test]
    fn a_consistent_workspace_has_no_errors() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as first
    capability c.d as second
    connect first.out -> second.in
    interface { panel "p" { first } }
}
"#,
        )
        .unwrap();
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn duplicate_aliases_are_reported() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as dup
    capability c.d as dup
}
"#,
        )
        .unwrap();
        assert_eq!(
            validate(&document),
            vec![ValidationError::DuplicateAlias {
                alias: "dup".to_string(),
            }]
        );
    }

    #[test]
    fn unknown_aliases_are_reported() {
        let document = parse(
            r#"
air 0.1;
workspace "w" {
    capability a.b as first
    connect first.out -> second.in
}
"#,
        )
        .unwrap();
        assert_eq!(
            validate(&document),
            vec![ValidationError::UnknownAlias {
                alias: "second".to_string(),
            }]
        );
    }

    #[test]
    fn an_unsupported_schema_is_reported() {
        let newer_major = parse("air 2.0; workspace \"w\" {}").unwrap();
        assert_eq!(
            validate(&newer_major),
            vec![ValidationError::UnsupportedSchemaMajor { found: 2 }]
        );

        let newer_minor = parse("air 0.2; workspace \"w\" {}").unwrap();
        assert_eq!(
            validate(&newer_minor),
            vec![ValidationError::UnsupportedSchemaMinor { found: 2 }]
        );
    }
}

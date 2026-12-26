//! Declaration checks shared by authoring, composition and compilation.

use super::{NetworkDef, NetworkError, PortPath};
use crate::TypeIdentity;
use crate::component::ComponentDef;
use crate::contract::{Contract, catalog};
use crate::interface::{Interface, InterfacePhase, PortDef};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(super) fn check_type(
    path: &PortPath,
    expected: &TypeIdentity,
    actual: &TypeIdentity,
) -> Result<(), NetworkError> {
    if expected == actual {
        Ok(())
    } else {
        Err(NetworkError::WrongType {
            path: path.clone(),
            expected: expected.clone(),
            actual: actual.clone(),
        })
    }
}
pub(super) fn validate_process_name(name: &str) -> Result<(), NetworkError> {
    if name.is_empty()
        || name.len() > crate::MAX_IDENTIFIER_BYTES
        || matches!(name, "." | "..")
        || name.contains('/')
        || name.chars().any(char::is_control)
    {
        Err(NetworkError::InvalidName(name.into()))
    } else {
        Ok(())
    }
}
pub(super) fn port<'a>(
    instances: &'a BTreeMap<String, Arc<ComponentDef>>,
    path: &PortPath,
    input: bool,
) -> Result<&'a PortDef, NetworkError> {
    let component = instances
        .get(&path.process)
        .ok_or_else(|| NetworkError::UnknownProcess(path.process.clone()))?;
    if input {
        component
            .interface
            .input(&path.port)
            .ok_or_else(|| NetworkError::UnknownInput(path.clone()))
    } else {
        component
            .interface
            .output(&path.port)
            .ok_or_else(|| NetworkError::UnknownOutput(path.clone()))
    }
}
pub(super) fn validate_source(name: &str, component: &ComponentDef) -> Result<(), NetworkError> {
    if !component.interface.inputs().is_empty() {
        Err(NetworkError::InvalidSource(name.into()))
    } else {
        Ok(())
    }
}
pub(super) fn validate_claims(
    interface: &Interface,
    claims: &[Contract],
    path: &str,
) -> Result<(), NetworkError> {
    catalog(claims)?;
    for claim in claims {
        claim
            .check(interface, claims)
            .map_err(|e| e.context(InterfacePhase::Compiled, path, Some(claim.id())))?;
    }
    Ok(())
}
pub(super) fn validate_network(network: &NetworkDef) -> Result<(), NetworkError> {
    for (name, component) in &network.instances {
        validate_process_name(name)?;
        validate_claims(&component.interface, &component.claims, name)?;
    }
    catalog(
        network
            .instances
            .values()
            .flat_map(|component| &component.claims),
    )?;
    let mut edges = BTreeSet::new();
    for edge in &network.connections {
        let from = port(&network.instances, &edge.from, false)?;
        let to = port(&network.instances, &edge.to, true)?;
        check_type(&edge.to, &from.value, &to.value)?;
        if !edges.insert((&edge.from, &edge.to)) {
            return Err(NetworkError::DuplicateConnection {
                from: edge.from.clone(),
                to: edge.to.clone(),
            });
        }
    }
    if !network.interface.inputs().keys().eq(network.inputs.keys())
        || !network
            .interface
            .outputs()
            .keys()
            .eq(network.outputs.keys())
    {
        return Err(NetworkError::IncompletePublicBoundary);
    }
    for (name, projection) in &network.inputs {
        if projection.targets.is_empty() {
            return Err(NetworkError::InvalidProjection(name.clone()));
        }
        let mut targets = BTreeSet::new();
        for path in &projection.targets {
            let actual = port(&network.instances, path, true)?;
            check_type(path, &network.interface.inputs()[name].value, &actual.value)?;
            if !targets.insert(path) {
                return Err(NetworkError::InvalidProjection(name.clone()));
            }
        }
    }
    for (name, path) in &network.outputs {
        let actual = port(&network.instances, path, false)?;
        check_type(
            path,
            &network.interface.outputs()[name].value,
            &actual.value,
        )?;
    }
    let mut sources = BTreeSet::new();
    for name in &network.sources {
        let component = network
            .instances
            .get(name)
            .ok_or_else(|| NetworkError::UnknownProcess(name.clone()))?;
        validate_source(name, component)?;
        if !sources.insert(name) {
            return Err(NetworkError::InvalidSource(name.clone()));
        }
    }
    Ok(())
}

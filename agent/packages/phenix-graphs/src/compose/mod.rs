//! Build one network from patches that independent authors contribute.
//!
//! A [`Composer`] applies each [`Registration`] on top of the ones before it, and
//! rejects a registration that leaves the network invalid. A registration may
//! only write a declaration that another registration wrote if it depends on
//! that one, so the result never depends on the order of unrelated authors.
//! There is no numeric priority.

use crate::component::ComponentDef;
use crate::interface::Interface;
use crate::network::{
    CompiledNetwork, ConnectionDef, InputProjection, NetworkDef, NetworkError, PortPath,
};
use crate::{GraphOrigin, PortDef};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroUsize;
use std::sync::Arc;

mod author;
mod edit;

pub use author::{PatchBuilder, PatchComponent, PatchInput, PatchMap, PatchOutput};
pub use edit::{ConnectionKey, Edit, Footprint, NetworkPatch};

/// A patch with the identity and dependencies its host gives it.
#[derive(Clone, Debug)]
pub struct Registration {
    id: String,
    dependencies: BTreeSet<String>,
    origin: GraphOrigin,
    patch: NetworkPatch,
}
impl Registration {
    pub fn new(
        id: impl Into<String>,
        dependencies: impl IntoIterator<Item = String>,
        origin: GraphOrigin,
        patch: NetworkPatch,
    ) -> Self {
        Self {
            id: id.into(),
            dependencies: dependencies.into_iter().collect(),
            origin,
            patch,
        }
    }
}

/// Why an edit does not apply to the network it was made for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvalidEditReason {
    DuplicateComponent {
        path: String,
    },
    DuplicateConnection {
        connection: ConnectionKey,
    },
    MissingDisconnection {
        connection: ConnectionKey,
    },
    DuplicateInputExport {
        name: String,
    },
    EmptyInputProjection {
        name: String,
    },
    MissingInputComponent {
        name: String,
        target: PortPath,
    },
    MissingInputPort {
        name: String,
        target: PortPath,
    },
    DuplicateOutputExport {
        name: String,
    },
    MissingOutputComponent {
        name: String,
        target: PortPath,
    },
    MissingOutputPort {
        name: String,
        target: PortPath,
    },
    DuplicateSource {
        path: String,
    },
    MissingSpliceConnection {
        anchor: ConnectionKey,
        connection: ConnectionKey,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeError {
    DuplicateRegistration(String),
    /// Dependencies are registered before their dependents.
    MissingDependency {
        registration: String,
        dependency: String,
    },
    Conflict {
        first: String,
        second: String,
        footprint: Box<Footprint>,
    },
    InvalidEdit {
        registration: String,
        reason: Box<InvalidEditReason>,
    },
    Network(NetworkError),
}
impl From<NetworkError> for ComposeError {
    fn from(error: NetworkError) -> Self {
        Self::Network(error)
    }
}
impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "composition: {self:?}")
    }
}
impl std::error::Error for ComposeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Network(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Applied {
    /// Every registration this one depends on, directly or not.
    ancestors: BTreeSet<String>,
    writes: BTreeSet<Footprint>,
}

/// A network under composition. A failed registration changes nothing.
#[derive(Clone)]
pub struct Composer {
    network: NetworkDef,
    compiled: CompiledNetwork,
    applied: BTreeMap<String, Applied>,
    /// The output that currently feeds each spliced connection's destination.
    splices: BTreeMap<ConnectionKey, PortPath>,
}
impl Default for Composer {
    fn default() -> Self {
        Self::new(NetworkDef::default()).expect("an empty network is valid")
    }
}
impl Composer {
    pub fn new(base: NetworkDef) -> Result<Self, ComposeError> {
        Ok(Self {
            compiled: base.compile()?,
            network: base,
            applied: BTreeMap::new(),
            splices: BTreeMap::new(),
        })
    }

    pub fn network(&self) -> &NetworkDef {
        &self.network
    }

    /// The current network. Handles bound to an earlier one are rejected.
    pub fn compiled(&self) -> &CompiledNetwork {
        &self.compiled
    }

    pub fn register(
        &mut self,
        registration: Registration,
    ) -> Result<&CompiledNetwork, ComposeError> {
        let Registration {
            id,
            dependencies,
            origin,
            patch,
        } = registration;
        if self.applied.contains_key(&id) {
            return Err(ComposeError::DuplicateRegistration(id));
        }
        let mut ancestors = BTreeSet::new();
        for dependency in dependencies {
            let Some(applied) = self.applied.get(&dependency) else {
                return Err(ComposeError::MissingDependency {
                    registration: id,
                    dependency,
                });
            };
            ancestors.extend(applied.ancestors.iter().cloned());
            ancestors.insert(dependency);
        }
        let writes = self.writes(&patch);
        for (other, applied) in &self.applied {
            if ancestors.contains(other) {
                continue;
            }
            if let Some(footprint) = applied.writes.intersection(&writes).next() {
                return Err(ComposeError::Conflict {
                    first: other.clone(),
                    second: id,
                    footprint: Box::new(footprint.clone()),
                });
            }
        }
        let mut network = self.network.clone();
        let mut splices = self.splices.clone();
        for edit in patch.edits() {
            apply(&mut network, &mut splices, edit, &origin).map_err(|error| match error {
                EditError::Invalid(reason) => ComposeError::InvalidEdit {
                    registration: id.clone(),
                    reason,
                },
                EditError::Network(error) => ComposeError::Network(error),
            })?;
        }
        self.compiled = network.compile()?;
        self.network = network;
        self.splices = splices;
        self.applied.insert(id, Applied { ancestors, writes });
        Ok(&self.compiled)
    }

    /// Every declaration `patch` writes, including the edges that its splices
    /// find in place of the original one.
    fn writes(&self, patch: &NetworkPatch) -> BTreeSet<Footprint> {
        let mut writes = BTreeSet::new();
        let mut spliced = BTreeMap::new();
        for edit in patch.edits() {
            writes.extend(edit.footprints());
            if let Edit::Splice {
                anchor,
                input,
                output,
            } = edit
            {
                let from = spliced
                    .insert(anchor, output)
                    .or_else(|| self.splices.get(anchor))
                    .unwrap_or(&anchor.from);
                for to in [&anchor.to, input] {
                    writes.insert(Footprint::Connection(ConnectionKey::new(
                        from.clone(),
                        to.clone(),
                    )));
                }
            }
        }
        writes
    }
}

enum EditError {
    Invalid(Box<InvalidEditReason>),
    Network(NetworkError),
}
impl From<InvalidEditReason> for EditError {
    fn from(reason: InvalidEditReason) -> Self {
        Self::Invalid(Box::new(reason))
    }
}
impl From<crate::InterfaceError> for EditError {
    fn from(error: crate::InterfaceError) -> Self {
        Self::Network(error.into())
    }
}

/// Compilation checks types, names and ports afterwards.
fn apply(
    network: &mut NetworkDef,
    splices: &mut BTreeMap<ConnectionKey, PortPath>,
    edit: &Edit,
    origin: &GraphOrigin,
) -> Result<(), EditError> {
    match edit {
        Edit::Add { path, definition } => {
            if network.instances.contains_key(path) {
                return Err(InvalidEditReason::DuplicateComponent { path: path.clone() }.into());
            }
            let component = ComponentDef::clone(definition).with_origin(origin.clone());
            network.instances.insert(path.clone(), Arc::new(component));
        }
        Edit::Connect(edge) => {
            if position(network, &edge.from, &edge.to).is_some() {
                return Err(InvalidEditReason::DuplicateConnection {
                    connection: ConnectionKey::new(edge.from.clone(), edge.to.clone()),
                }
                .into());
            }
            network.connections.push(edge.clone());
        }
        Edit::Disconnect(key) => {
            let index = position(network, &key.from, &key.to).ok_or_else(|| {
                InvalidEditReason::MissingDisconnection {
                    connection: key.clone(),
                }
            })?;
            network.connections.remove(index);
        }
        Edit::ExposeInput {
            name,
            targets,
            capacity,
        } => expose_input(network, name, targets, *capacity)?,
        Edit::ExposeOutput { name, from } => expose_output(network, name, from)?,
        Edit::AddSource(path) => {
            if network.sources.contains(path) {
                return Err(InvalidEditReason::DuplicateSource { path: path.clone() }.into());
            }
            network.sources.push(path.clone());
        }
        Edit::Splice {
            anchor,
            input,
            output,
        } => {
            let from = splices
                .insert(anchor.clone(), output.clone())
                .unwrap_or_else(|| anchor.from.clone());
            let index = position(network, &from, &anchor.to).ok_or_else(|| {
                InvalidEditReason::MissingSpliceConnection {
                    anchor: anchor.clone(),
                    connection: ConnectionKey::new(from.clone(), anchor.to.clone()),
                }
            })?;
            let ConnectionDef { capacity, .. } = network.connections.remove(index);
            network.connections.extend([
                ConnectionDef {
                    from,
                    to: input.clone(),
                    capacity,
                },
                ConnectionDef {
                    from: output.clone(),
                    to: anchor.to.clone(),
                    capacity,
                },
            ]);
        }
    }
    Ok(())
}

fn position(network: &NetworkDef, from: &PortPath, to: &PortPath) -> Option<usize> {
    network
        .connections
        .iter()
        .position(|edge| edge.from == *from && edge.to == *to)
}

fn expose_input(
    network: &mut NetworkDef,
    name: &str,
    targets: &[PortPath],
    capacity: NonZeroUsize,
) -> Result<(), EditError> {
    let name = name.to_owned();
    if network.inputs.contains_key(&name) {
        return Err(InvalidEditReason::DuplicateInputExport { name }.into());
    }
    let Some(target) = targets.first() else {
        return Err(InvalidEditReason::EmptyInputProjection { name }.into());
    };
    let target = target.clone();
    let Some(component) = network.instances.get(&target.process) else {
        return Err(InvalidEditReason::MissingInputComponent { name, target }.into());
    };
    let Some(port) = component.interface().input(&target.port) else {
        return Err(InvalidEditReason::MissingInputPort { name, target }.into());
    };
    let port = PortDef {
        name: name.clone(),
        value: port.value.clone(),
    };
    network.interface = Arc::new(Interface::new(
        network.interface.inputs().values().cloned().chain([port]),
        network.interface.outputs().values().cloned(),
    )?);
    network.inputs.insert(
        name,
        InputProjection {
            targets: targets.to_vec(),
            capacity,
        },
    );
    Ok(())
}

fn expose_output(network: &mut NetworkDef, name: &str, from: &PortPath) -> Result<(), EditError> {
    let name = name.to_owned();
    let target = from.clone();
    if network.outputs.contains_key(&name) {
        return Err(InvalidEditReason::DuplicateOutputExport { name }.into());
    }
    let Some(component) = network.instances.get(&from.process) else {
        return Err(InvalidEditReason::MissingOutputComponent { name, target }.into());
    };
    let Some(port) = component.interface().output(&from.port) else {
        return Err(InvalidEditReason::MissingOutputPort { name, target }.into());
    };
    let port = PortDef {
        name: name.clone(),
        value: port.value.clone(),
    };
    network.interface = Arc::new(Interface::new(
        network.interface.inputs().values().cloned(),
        network.interface.outputs().values().cloned().chain([port]),
    )?);
    network.outputs.insert(name, target);
    Ok(())
}

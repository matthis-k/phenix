//! The edits a patch can contain, and the declarations each one writes.

use crate::component::ComponentDef;
use crate::network::{ConnectionDef, NetworkError, PortPath};
use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ConnectionKey {
    pub from: PortPath,
    pub to: PortPath,
}
impl ConnectionKey {
    pub fn new(from: PortPath, to: PortPath) -> Self {
        Self { from, to }
    }
}

/// One declaration that an edit writes. Unrelated registrations may not write
/// the same one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Footprint {
    Component(String),
    Connection(ConnectionKey),
    InputExport(String),
    OutputExport(String),
    Source(String),
}

#[derive(Clone, Debug)]
pub enum Edit {
    Add {
        path: String,
        definition: Arc<ComponentDef>,
    },
    Connect(ConnectionDef),
    Disconnect(ConnectionKey),
    ExposeInput {
        name: String,
        targets: Vec<PortPath>,
        capacity: NonZeroUsize,
    },
    ExposeOutput {
        name: String,
        from: PortPath,
    },
    AddSource(String),
    /// Insert an existing component between the original edge's endpoints.
    /// A dependent splice of the same edge goes after this one.
    Splice {
        anchor: ConnectionKey,
        input: PortPath,
        output: PortPath,
    },
}
impl Edit {
    pub fn add(path: impl Into<String>, definition: impl Into<Arc<ComponentDef>>) -> Self {
        Self::Add {
            path: path.into(),
            definition: definition.into(),
        }
    }

    pub fn connect(
        from: impl Into<PortPath>,
        to: impl Into<PortPath>,
        capacity: NonZeroUsize,
    ) -> Self {
        Self::Connect(ConnectionDef {
            from: from.into(),
            to: to.into(),
            capacity,
        })
    }

    pub fn disconnect(from: impl Into<PortPath>, to: impl Into<PortPath>) -> Self {
        Self::Disconnect(ConnectionKey::new(from.into(), to.into()))
    }

    pub fn expose_input(
        name: impl Into<String>,
        targets: impl IntoIterator<Item = impl Into<PortPath>>,
        capacity: NonZeroUsize,
    ) -> Self {
        Self::ExposeInput {
            name: name.into(),
            targets: targets.into_iter().map(Into::into).collect(),
            capacity,
        }
    }

    pub fn expose_output(name: impl Into<String>, from: impl Into<PortPath>) -> Self {
        Self::ExposeOutput {
            name: name.into(),
            from: from.into(),
        }
    }

    pub fn splice(
        from: impl Into<PortPath>,
        to: impl Into<PortPath>,
        input: impl Into<PortPath>,
        output: impl Into<PortPath>,
    ) -> Self {
        Self::Splice {
            anchor: ConnectionKey::new(from.into(), to.into()),
            input: input.into(),
            output: output.into(),
        }
    }

    pub fn expose_bound_input<T>(
        network: &crate::CompiledNetwork,
        name: impl Into<String>,
        targets: &[crate::BoundInput<T>],
        capacity: NonZeroUsize,
    ) -> Result<Self, NetworkError> {
        let targets = targets
            .iter()
            .map(|target| target.symbolic_path(network).cloned())
            .collect::<Result<_, _>>()?;
        Ok(Self::ExposeInput {
            name: name.into(),
            targets,
            capacity,
        })
    }

    pub fn expose_bound_output<T>(
        network: &crate::CompiledNetwork,
        name: impl Into<String>,
        from: &crate::BoundOutput<T>,
    ) -> Result<Self, NetworkError> {
        Ok(Self::ExposeOutput {
            name: name.into(),
            from: from.symbolic_path(network)?.clone(),
        })
    }

    /// The declarations this edit names. Splicing after an earlier splice also
    /// writes the edge which that one left behind; the composer adds it.
    pub fn footprints(&self) -> BTreeSet<Footprint> {
        use Footprint::*;
        match self {
            Self::Add { path, .. } => [Component(path.clone())].into(),
            Self::Connect(edge) => [Connection(ConnectionKey::new(
                edge.from.clone(),
                edge.to.clone(),
            ))]
            .into(),
            Self::Disconnect(key) => [Connection(key.clone())].into(),
            Self::ExposeInput { name, .. } => [InputExport(name.clone())].into(),
            Self::ExposeOutput { name, .. } => [OutputExport(name.clone())].into(),
            Self::AddSource(path) => [Source(path.clone())].into(),
            Self::Splice { anchor, output, .. } => [
                Connection(anchor.clone()),
                Connection(ConnectionKey::new(output.clone(), anchor.to.clone())),
            ]
            .into(),
        }
    }
}

/// An ordered list of edits.
#[derive(Clone, Debug, Default)]
pub struct NetworkPatch {
    edits: Arc<[Edit]>,
}
impl NetworkPatch {
    pub fn new(edits: impl IntoIterator<Item = Edit>) -> Self {
        Self {
            edits: edits.into_iter().collect(),
        }
    }
    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }
}

//! Network declarations, and the indexed form a session runs.
//!
//! Typed edges unify their Rust type at the call site:
//! ```compile_fail
//! use phenix_graph::network::{NetworkBuilder, InputRef, OutputRef};
//! use std::num::NonZeroUsize;
//! fn mismatch(builder: &mut NetworkBuilder, from: OutputRef<i64>, to: InputRef<String>) {
//!     builder.connect(from, to, NonZeroUsize::new(1).unwrap()).unwrap();
//! }
//! ```
//! Direction is checked by the signature, not an integer slot convention:
//! ```compile_fail
//! use phenix_graph::network::{NetworkBuilder, InputRef, OutputRef};
//! use std::num::NonZeroUsize;
//! fn backwards(builder: &mut NetworkBuilder, from: InputRef<i64>, to: OutputRef<i64>) {
//!     builder.connect(from, to, NonZeroUsize::new(1).unwrap()).unwrap();
//! }
//! ```
use crate::component::ComponentDef;
use crate::contract::Contract;
use crate::interface::{Interface, InterfaceError};
use crate::process::ProcessFactory;
use crate::{GraphOrigin, TypeIdentity};
use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroUsize;
use std::sync::Arc;

mod authoring;
mod compiler;
mod resolution;
mod validation;

pub use authoring::{ComponentRef, InputRef, NetworkBuilder, OutputRef};
pub(crate) use resolution::HandleLeases;
pub use resolution::{
    BoundComponent, BoundDeclaration, BoundInput, BoundOutput, CaptureHandle, IngressHandle,
    SourceHandle,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PortPath {
    pub process: String,
    pub port: String,
}

impl PortPath {
    pub fn new(process: impl Into<String>, port: impl Into<String>) -> Self {
        Self {
            process: process.into(),
            port: port.into(),
        }
    }
}

impl<P: Into<String>, N: Into<String>> From<(P, N)> for PortPath {
    fn from((process, port): (P, N)) -> Self {
        Self::new(process, port)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkError {
    Readiness(crate::runtime::ReadinessError),
    Interface(Box<InterfaceError>),
    InvalidName(String),
    DuplicateInstance(String),
    UnknownProcess(String),
    UnknownInput(PortPath),
    UnknownOutput(PortPath),
    WrongType {
        path: PortPath,
        expected: TypeIdentity,
        actual: TypeIdentity,
    },
    /// A handle issued by another builder or another compilation.
    ForeignScope,
    DuplicateConnection {
        from: PortPath,
        to: PortPath,
    },
    InvalidProjection(String),
    IncompletePublicBoundary,
    InvalidSource(String),
}
impl From<InterfaceError> for NetworkError {
    fn from(error: InterfaceError) -> Self {
        Self::Interface(Box::new(error))
    }
}
impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Readiness(error) => write!(f, "network readiness: {error}"),
            Self::Interface(error) => write!(f, "network: {error}"),
            _ => write!(f, "network: {self:?}"),
        }
    }
}
impl std::error::Error for NetworkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Interface(error) => Some(error.as_ref()),
            Self::Readiness(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionDef {
    pub from: PortPath,
    pub to: PortPath,
    pub capacity: NonZeroUsize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputProjection {
    pub targets: Vec<PortPath>,
    /// Each root ingress fanout destination receives this connection capacity.
    pub capacity: NonZeroUsize,
}

/// A network as declared. [`NetworkDef::compile`] checks it.
#[derive(Clone, Debug, Default)]
pub struct NetworkDef {
    pub(crate) interface: Arc<Interface>,
    pub(crate) instances: BTreeMap<String, Arc<ComponentDef>>,
    pub(crate) connections: Vec<ConnectionDef>,
    pub(crate) inputs: BTreeMap<String, InputProjection>,
    pub(crate) outputs: BTreeMap<String, PortPath>,
    pub(crate) sources: Vec<String>,
}
impl NetworkDef {
    pub fn interface(&self) -> &Arc<Interface> {
        &self.interface
    }
    pub fn instances(&self) -> &BTreeMap<String, Arc<ComponentDef>> {
        &self.instances
    }
    pub fn connections(&self) -> &[ConnectionDef] {
        &self.connections
    }
    pub fn input_projections(&self) -> &BTreeMap<String, InputProjection> {
        &self.inputs
    }
    pub fn output_projections(&self) -> &BTreeMap<String, PortPath> {
        &self.outputs
    }
    pub fn source_starts(&self) -> &[String] {
        &self.sources
    }
}

/// One declared component in a compiled network.
#[derive(Clone)]
pub struct FlatProcess {
    pub(crate) path: String,
    pub(crate) interface: Arc<Interface>,
    pub(crate) factory: Arc<dyn ProcessFactory>,
    pub(crate) claims: Vec<Contract>,
    pub(crate) origin: Option<GraphOrigin>,
}
impl FlatProcess {
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn interface(&self) -> &Arc<Interface> {
        &self.interface
    }
    pub fn factory(&self) -> &Arc<dyn ProcessFactory> {
        &self.factory
    }
    pub fn claims(&self) -> &[Contract] {
        &self.claims
    }
    pub fn origin(&self) -> Option<&GraphOrigin> {
        self.origin.as_ref()
    }
}
impl fmt::Debug for FlatProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlatProcess")
            .field("path", &self.path)
            .field("interface", &self.interface)
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatConnection {
    pub(crate) from: (usize, String),
    pub(crate) to: (usize, String),
    pub(crate) capacity: NonZeroUsize,
}
impl FlatConnection {
    pub fn from(&self) -> (usize, &str) {
        (self.from.0, &self.from.1)
    }
    pub fn to(&self) -> (usize, &str) {
        (self.to.0, &self.to.1)
    }
    pub fn capacity(&self) -> NonZeroUsize {
        self.capacity
    }
}
#[derive(Clone, Debug)]
pub struct CompiledNetwork {
    pub(crate) interface: Arc<Interface>,
    pub(crate) processes: Vec<FlatProcess>,
    pub(crate) connections: Vec<FlatConnection>,
    pub(crate) inputs: BTreeMap<String, Vec<(usize, String)>>,
    pub(crate) ingress_capacities: BTreeMap<String, NonZeroUsize>,
    pub(crate) outputs: BTreeMap<String, (usize, String)>,
    pub(crate) sources: Vec<usize>,
    generation: Arc<()>,
    leases: DeclarationLeases,
}

#[derive(Clone, Default)]
struct DeclarationLeases(Vec<Arc<dyn Send + Sync>>);
impl fmt::Debug for DeclarationLeases {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeclarationLeases")
            .field("count", &self.0.len())
            .finish_non_exhaustive()
    }
}
impl CompiledNetwork {
    /// Clone this generation, retaining host code/resources in every executable
    /// factory, spawned process, and session value. Existing clones are unchanged.
    pub fn with_lease(&self, lease: Arc<dyn Send + Sync>) -> Self {
        let mut compiled = self.clone();
        for process in &mut compiled.processes {
            process.factory = Arc::new(crate::process::LeasedFactory {
                inner: process.factory.clone(),
                lease: lease.clone(),
            });
        }
        compiled.leases.0.push(lease);
        compiled
    }
    pub(crate) fn execution_lease(&self) -> Option<Arc<dyn Send + Sync>> {
        (!self.leases.0.is_empty())
            .then(|| Arc::new(HandleLeases(self.leases.0.clone())) as Arc<dyn Send + Sync>)
    }
    pub fn interface(&self) -> &Arc<Interface> {
        &self.interface
    }
    pub fn processes(&self) -> &[FlatProcess] {
        &self.processes
    }
    pub fn connections(&self) -> &[FlatConnection] {
        &self.connections
    }
    pub fn inputs(&self) -> &BTreeMap<String, Vec<(usize, String)>> {
        &self.inputs
    }
    pub fn ingress_capacities(&self) -> &BTreeMap<String, NonZeroUsize> {
        &self.ingress_capacities
    }
    pub fn outputs(&self) -> &BTreeMap<String, (usize, String)> {
        &self.outputs
    }
    pub fn source_starts(&self) -> &[usize] {
        &self.sources
    }
}

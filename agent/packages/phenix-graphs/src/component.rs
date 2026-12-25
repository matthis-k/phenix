//! One reusable component definition: an interface and the factory behind it.
use crate::GraphOrigin;
use crate::contract::Contract;
use crate::interface::Interface;
use crate::interface::InterfaceError;
use crate::process::ProcessFactory;
use std::fmt;
use std::sync::Arc;

#[path = "adapters.rs"]
mod adapters;

/// Immutable reusable declaration. Claims are explicit semantic promises.
#[derive(Clone)]
pub struct ComponentDef {
    pub(crate) interface: Arc<Interface>,
    pub(crate) factory: Arc<dyn ProcessFactory>,
    pub(crate) claims: Vec<Contract>,
    pub(crate) origin: Option<GraphOrigin>,
}
impl fmt::Debug for ComponentDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComponentDef")
            .field("interface", &self.interface)
            .field("claims", &self.claims)
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}
impl ComponentDef {
    pub fn primitive(interface: Arc<Interface>, factory: Arc<dyn ProcessFactory>) -> Self {
        Self {
            interface,
            factory,
            claims: Vec::new(),
            origin: None,
        }
    }
    /// Provenance supplied by the composer, not a grant or semantic claim.
    pub(crate) fn with_origin(mut self, origin: GraphOrigin) -> Self {
        self.origin = Some(origin);
        self
    }
    pub fn interface(&self) -> &Arc<Interface> {
        &self.interface
    }
    pub fn claims(&self) -> &[Contract] {
        &self.claims
    }
    pub fn claim(mut self, contract: &Contract) -> Result<Self, InterfaceError> {
        contract.check_shape(&self.interface)?;
        crate::contract::catalog(self.claims.iter().chain(std::iter::once(contract)))?;
        if !self.claims.contains(contract) {
            self.claims.push(contract.clone());
        }
        Ok(self)
    }
}

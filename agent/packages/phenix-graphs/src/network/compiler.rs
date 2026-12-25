//! Lower a declared network to indexed processes and connections.

use super::validation::validate_network;
use super::{
    CompiledNetwork, DeclarationLeases, FlatConnection, FlatProcess, NetworkDef, NetworkError,
    PortPath,
};
use std::collections::BTreeMap;
use std::sync::Arc;

impl NetworkDef {
    /// Check the whole declaration and issue a new compilation. Handles bound
    /// against another compilation of the same network are rejected by this one.
    pub fn compile(&self) -> Result<CompiledNetwork, NetworkError> {
        validate_network(self)?;
        let indexes: BTreeMap<&str, usize> = self
            .instances
            .keys()
            .enumerate()
            .map(|(index, name)| (name.as_str(), index))
            .collect();
        let lower = |port: &PortPath| (indexes[port.process.as_str()], port.port.clone());
        let mut connections: Vec<_> = self
            .connections
            .iter()
            .map(|edge| FlatConnection {
                from: lower(&edge.from),
                to: lower(&edge.to),
                capacity: edge.capacity,
            })
            .collect();
        connections.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
        let mut sources: Vec<_> = self
            .sources
            .iter()
            .map(|name| indexes[name.as_str()])
            .collect();
        sources.sort_unstable();
        Ok(CompiledNetwork {
            interface: self.interface.clone(),
            // Ordered by path, which `CompiledNetwork::process_index` relies on.
            processes: self
                .instances
                .iter()
                .map(|(path, component)| FlatProcess {
                    path: path.clone(),
                    interface: component.interface.clone(),
                    factory: component.factory.clone(),
                    claims: component.claims.clone(),
                    origin: component.origin.clone(),
                })
                .collect(),
            connections,
            inputs: self
                .inputs
                .iter()
                .map(|(name, projection)| {
                    let mut targets: Vec<_> = projection.targets.iter().map(lower).collect();
                    targets.sort();
                    (name.clone(), targets)
                })
                .collect(),
            ingress_capacities: self
                .inputs
                .iter()
                .map(|(name, projection)| (name.clone(), projection.capacity))
                .collect(),
            outputs: self
                .outputs
                .iter()
                .map(|(name, source)| (name.clone(), lower(source)))
                .collect(),
            sources,
            generation: Arc::new(()),
            leases: DeclarationLeases::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::Contract;
    use crate::{ComponentDef, InterfaceError, NetworkBuilder};

    #[test]
    fn claims_of_one_contract_must_agree_across_the_network() {
        let numbers = Arc::new(ComponentDef::map(|n: i64| n));
        let text = Arc::new(ComponentDef::map(|s: String| s));
        let claim = |definition: &Arc<ComponentDef>| {
            let contract = Contract::new("test/shared", definition.interface().clone()).unwrap();
            Arc::new((**definition).clone().claim(&contract).unwrap())
        };
        let mut network = NetworkBuilder::new();
        network.add("numbers", claim(&numbers)).unwrap();
        network.add("text", claim(&text)).unwrap();
        assert!(matches!(
            network.build().and_then(|network| network.compile()),
            Err(NetworkError::Interface(error)) if matches!(&*error, InterfaceError { .. })
        ));
    }
}

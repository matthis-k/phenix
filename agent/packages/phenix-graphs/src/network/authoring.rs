//! Typed authoring of one network by a host that knows all its components.
//! Plugins contribute with `compose::PatchBuilder` instead.

use super::validation::{check_type, validate_claims, validate_process_name, validate_source};
use super::{ConnectionDef, InputProjection, NetworkDef, NetworkError, PortPath};
use crate::component::ComponentDef;
use crate::interface::{Interface, PortDef};
use crate::process::ProcessFactory;
use crate::{ContractValue, TypeIdentity};
use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::num::NonZeroUsize;
use std::sync::Arc;

#[derive(Clone, Debug)]
struct Endpoint {
    path: PortPath,
    value: TypeIdentity,
    scope: Arc<()>,
}

/// An input of a component in one builder.
#[derive(Debug)]
pub struct InputRef<T> {
    endpoint: Endpoint,
    marker: PhantomData<fn() -> T>,
}
/// An output of a component in one builder.
#[derive(Debug)]
pub struct OutputRef<T> {
    endpoint: Endpoint,
    marker: PhantomData<fn() -> T>,
}
impl<T> Clone for InputRef<T> {
    fn clone(&self) -> Self {
        Self {
            endpoint: self.endpoint.clone(),
            marker: PhantomData,
        }
    }
}
impl<T> Clone for OutputRef<T> {
    fn clone(&self) -> Self {
        Self {
            endpoint: self.endpoint.clone(),
            marker: PhantomData,
        }
    }
}
impl<T> InputRef<T> {
    pub fn path(&self) -> &PortPath {
        &self.endpoint.path
    }
}
impl<T> OutputRef<T> {
    pub fn path(&self) -> &PortPath {
        &self.endpoint.path
    }
}

/// A component added to one builder. Another builder rejects it.
#[derive(Clone, Debug)]
pub struct ComponentRef {
    process: String,
    interface: Arc<Interface>,
    scope: Arc<()>,
}
impl ComponentRef {
    pub fn path(&self) -> &str {
        &self.process
    }
    pub fn input<T: 'static>(&self, name: &str) -> Result<InputRef<T>, NetworkError> {
        self.typed_input(name, TypeIdentity::Local(TypeId::of::<T>()))
    }
    pub fn output<T: 'static>(&self, name: &str) -> Result<OutputRef<T>, NetworkError> {
        self.typed_output(name, TypeIdentity::Local(TypeId::of::<T>()))
    }
    pub fn wire_input<T: ContractValue>(&self, name: &str) -> Result<InputRef<T>, NetworkError> {
        self.typed_input(name, PortDef::wire::<T>(name)?.value)
    }
    pub fn wire_output<T: ContractValue>(&self, name: &str) -> Result<OutputRef<T>, NetworkError> {
        self.typed_output(name, PortDef::wire::<T>(name)?.value)
    }
    fn typed_input<T>(
        &self,
        name: &str,
        expected: TypeIdentity,
    ) -> Result<InputRef<T>, NetworkError> {
        let path = PortPath::new(&self.process, name);
        let port = self
            .interface
            .input(name)
            .ok_or_else(|| NetworkError::UnknownInput(path.clone()))?;
        Ok(InputRef {
            endpoint: self.endpoint(path, port, expected)?,
            marker: PhantomData,
        })
    }
    fn typed_output<T>(
        &self,
        name: &str,
        expected: TypeIdentity,
    ) -> Result<OutputRef<T>, NetworkError> {
        let path = PortPath::new(&self.process, name);
        let port = self
            .interface
            .output(name)
            .ok_or_else(|| NetworkError::UnknownOutput(path.clone()))?;
        Ok(OutputRef {
            endpoint: self.endpoint(path, port, expected)?,
            marker: PhantomData,
        })
    }
    fn endpoint(
        &self,
        path: PortPath,
        port: &PortDef,
        expected: TypeIdentity,
    ) -> Result<Endpoint, NetworkError> {
        check_type(&path, &expected, &port.value)?;
        Ok(Endpoint {
            path,
            value: expected,
            scope: self.scope.clone(),
        })
    }
}

#[derive(Default)]
pub struct NetworkBuilder {
    scope: Arc<()>,
    instances: BTreeMap<String, Arc<ComponentDef>>,
    connections: Vec<ConnectionDef>,
    inputs: BTreeMap<String, (PortDef, InputProjection)>,
    outputs: BTreeMap<String, (PortDef, PortPath)>,
    sources: BTreeSet<String>,
}
impl NetworkBuilder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add(
        &mut self,
        name: impl Into<String>,
        definition: Arc<ComponentDef>,
    ) -> Result<ComponentRef, NetworkError> {
        let name = name.into();
        validate_process_name(&name)?;
        if self.instances.contains_key(&name) {
            return Err(NetworkError::DuplicateInstance(name));
        }
        validate_claims(&definition.interface, &definition.claims, &name)?;
        let component = ComponentRef {
            process: name.clone(),
            interface: definition.interface.clone(),
            scope: self.scope.clone(),
        };
        self.instances.insert(name, definition);
        Ok(component)
    }
    pub fn node(
        &mut self,
        name: impl Into<String>,
        interface: Arc<Interface>,
        factory: Arc<dyn ProcessFactory>,
    ) -> Result<ComponentRef, NetworkError> {
        self.add(name, Arc::new(ComponentDef::primitive(interface, factory)))
    }
    pub fn connect<T>(
        &mut self,
        from: OutputRef<T>,
        to: InputRef<T>,
        capacity: NonZeroUsize,
    ) -> Result<(), NetworkError> {
        let (from, to) = (from.endpoint, to.endpoint);
        self.check_scope(&from.scope)?;
        self.check_scope(&to.scope)?;
        // One Rust type can name both a local and a wire port.
        check_type(&to.path, &from.value, &to.value)?;
        if self
            .connections
            .iter()
            .any(|edge| edge.from == from.path && edge.to == to.path)
        {
            return Err(NetworkError::DuplicateConnection {
                from: from.path,
                to: to.path,
            });
        }
        self.connections.push(ConnectionDef {
            from: from.path,
            to: to.path,
            capacity,
        });
        Ok(())
    }
    /// Repeating a public input name adds another target. Its type and capacity
    /// must agree; duplicate targets are rejected.
    pub fn expose_input<T>(
        &mut self,
        name: impl Into<String>,
        to: InputRef<T>,
        capacity: NonZeroUsize,
    ) -> Result<(), NetworkError> {
        let to = to.endpoint;
        self.check_scope(&to.scope)?;
        let name = name.into();
        let port = PortDef {
            name: name.clone(),
            value: to.value,
        };
        Interface::new([port.clone()], [])?;
        if let Some((declared, projection)) = self.inputs.get_mut(&name) {
            if declared != &port
                || projection.capacity != capacity
                || projection.targets.contains(&to.path)
            {
                return Err(NetworkError::InvalidProjection(name));
            }
            projection.targets.push(to.path);
        } else {
            let projection = InputProjection {
                targets: vec![to.path],
                capacity,
            };
            self.inputs.insert(name, (port, projection));
        }
        Ok(())
    }
    pub fn expose_output<T>(
        &mut self,
        name: impl Into<String>,
        from: OutputRef<T>,
    ) -> Result<(), NetworkError> {
        let from = from.endpoint;
        self.check_scope(&from.scope)?;
        let name = name.into();
        let port = PortDef {
            name: name.clone(),
            value: from.value,
        };
        Interface::new([], [port.clone()])?;
        if self.outputs.contains_key(&name) {
            return Err(NetworkError::InvalidProjection(name));
        }
        self.outputs.insert(name, (port, from.path));
        Ok(())
    }
    /// Run a component without inputs when the session starts.
    pub fn start(&mut self, component: &ComponentRef) -> Result<(), NetworkError> {
        self.check_scope(&component.scope)?;
        validate_source(&component.process, &self.instances[&component.process])?;
        if !self.sources.insert(component.process.clone()) {
            return Err(NetworkError::InvalidSource(component.process.clone()));
        }
        Ok(())
    }
    pub fn build(self) -> Result<NetworkDef, NetworkError> {
        let interface = Arc::new(Interface::new(
            self.inputs.values().map(|(port, _)| port.clone()),
            self.outputs.values().map(|(port, _)| port.clone()),
        )?);
        Ok(NetworkDef {
            interface,
            instances: self.instances,
            connections: self.connections,
            inputs: self
                .inputs
                .into_iter()
                .map(|(name, (_, projection))| (name, projection))
                .collect(),
            outputs: self
                .outputs
                .into_iter()
                .map(|(name, (_, path))| (name, path))
                .collect(),
            sources: self.sources.into_iter().collect(),
        })
    }
    fn check_scope(&self, scope: &Arc<()>) -> Result<(), NetworkError> {
        if Arc::ptr_eq(&self.scope, scope) {
            Ok(())
        } else {
            Err(NetworkError::ForeignScope)
        }
    }
}

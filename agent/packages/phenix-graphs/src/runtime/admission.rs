//! Public inputs and captures.
use super::*;

impl NetworkSession {
    /// Convert a typed public input name and payload, then use ordinary admission.
    /// Actual exported name, type/schema, closure and credit checks still apply.
    /// Conversion precedes those checks; errors return the constructed Value.
    /// ```
    /// use phenix_graph::{InputKey, runtime::NetworkSession};
    /// fn admit(session: &mut NetworkSession) {
    ///     let _ = session.inject_key(InputKey::<i64>::new("input"), 7);
    /// }
    /// ```
    /// ```compile_fail,E0308
    /// use phenix_graph::{InputKey, runtime::NetworkSession};
    /// fn wrong(session: &mut NetworkSession) {
    ///     session.inject_key(InputKey::<i64>::new("input"), String::new());
    /// }
    /// ```
    /// ```compile_fail,E0308
    /// use phenix_graph::{OutputKey, runtime::NetworkSession};
    /// fn wrong(session: &mut NetworkSession) {
    ///     session.inject_key(OutputKey::<i64>::new("input"), 7);
    /// }
    /// ```
    pub fn inject_key<T: Send + Sync + 'static>(
        &mut self,
        key: crate::InputKey<T>,
        payload: T,
    ) -> Result<(), InjectionError> {
        self.inject(key.name(), key.value(payload))
    }

    pub fn inject_local<T: Send + Sync + 'static>(
        &mut self,
        name: &str,
        value: T,
    ) -> Result<(), InjectionError> {
        self.inject(name, Value::local(value))
    }
    pub fn inject(&mut self, name: &str, value: Value) -> Result<(), InjectionError> {
        self.inject_scoped(name, value, None)
    }
    pub(super) fn inject_scoped(
        &mut self,
        name: &str,
        value: Value,
        request: Option<RequestId>,
    ) -> Result<(), InjectionError> {
        let attempt = (|| {
            if self.terminal.is_some() {
                return Err(ConnectionError::Cancelled);
            }
            let targets = self
                .ingress
                .get(name)
                .ok_or(ConnectionError::InvalidDestination)?;
            if value.identity() != self.compiled.interface().inputs()[name].value {
                return Err(ConnectionError::WrongType);
            }
            let mut packet = Packet::new(value.clone());
            if let Some(lease) = &self.lease {
                packet = packet.with_lease(lease.clone());
            }
            packet.metadata = Some(Arc::new(CaptureMetadata {
                session: self.session_id,
                process: None,
                output: name.into(),
                activation: 0,
                request,
                capture: None,
            }));
            let mut transaction = self.transport.prepare(&packet, targets)?;
            self.transport.commit(&mut transaction)
        })();
        match attempt {
            Ok(()) => {
                self.refresh();
                Ok(())
            }
            Err(reason) => Err(InjectionError { reason, value }),
        }
    }
    pub fn close_input(&mut self, name: &str) -> Result<(), ConnectionError> {
        let queues = self
            .ingress
            .get(name)
            .ok_or(ConnectionError::InvalidDestination)?
            .clone();
        for queue in queues {
            self.transport.close_writer(queue)?;
        }
        self.refresh();
        Ok(())
    }
    /// Take the oldest packet of this output, whichever request it belongs to.
    pub fn take_output(&mut self, name: &str) -> Result<Option<Packet>, ConnectionError> {
        let index = *self
            .captures
            .get(name)
            .ok_or(ConnectionError::InvalidDestination)?;
        let packet = self.transport.pop(index);
        if let Some(packet) = &packet {
            self.observe_capture(name, packet);
        }
        self.refresh();
        Ok(packet)
    }
}

//! Authenticated front doors to the canonical runtime.
use super::*;
use crate::network::{CaptureHandle, IngressHandle};

impl NetworkSession {
    pub fn inject_bound<T: Send + Sync + 'static>(
        &mut self,
        ingress: &IngressHandle<T>,
        payload: T,
    ) -> Result<(), InjectionError> {
        self.inject_bound_value(ingress, ingress.value(payload))
    }
    pub fn inject_bound_value<T>(
        &mut self,
        ingress: &IngressHandle<T>,
        value: Value,
    ) -> Result<(), InjectionError> {
        let value = ingress.retain_value(value);
        if ingress.validate(&self.compiled).is_err() {
            return Err(InjectionError {
                reason: ConnectionError::ForeignTopology,
                value,
            });
        }
        self.inject(ingress.name(), value)
    }
    pub fn close_bound_input<T>(
        &mut self,
        ingress: &IngressHandle<T>,
    ) -> Result<(), ConnectionError> {
        ingress
            .validate(&self.compiled)
            .map_err(|_| ConnectionError::ForeignTopology)?;
        self.close_input(ingress.name())
    }
    /// An exact capture, `Some(capture)`, or `None` uses canonical request counts.
    pub fn begin_bound_request<'a>(
        &mut self,
        exact_output: impl Into<Option<&'a CaptureHandle>>,
    ) -> Result<RequestId, RequestError> {
        let exact_output = exact_output.into();
        if let Some(capture) = exact_output {
            capture
                .validate(&self.compiled)
                .map_err(|_| RequestError::Foreign)?;
        }
        self.begin_request(exact_output.map(CaptureHandle::name))
    }
    pub fn inject_bound_request<T: Send + Sync + 'static>(
        &mut self,
        id: RequestId,
        ingress: &IngressHandle<T>,
        payload: T,
    ) -> Result<(), RequestInjectionError> {
        self.inject_bound_request_value(id, ingress, ingress.value(payload))
    }
    pub fn inject_bound_request_value<T>(
        &mut self,
        id: RequestId,
        ingress: &IngressHandle<T>,
        value: Value,
    ) -> Result<(), RequestInjectionError> {
        let value = ingress.retain_value(value);
        let validation = ingress
            .validate(&self.compiled)
            .map_err(|_| RequestError::Foreign)
            .and_then(|()| self.check_request_admission(id).map(|_| ()));
        if let Err(reason) = validation {
            return Err(RequestInjectionError { reason, value });
        }
        self.inject_request(id, ingress.name(), value)
    }
    pub fn take_bound_output(
        &mut self,
        capture: &CaptureHandle,
    ) -> Result<Option<Packet>, ConnectionError> {
        capture
            .validate(&self.compiled)
            .map_err(|_| ConnectionError::ForeignTopology)?;
        self.take_output(capture.name())
            .map(|packet| packet.map(|packet| capture.retain_packet(packet)))
    }
    pub fn take_bound_request_output(
        &mut self,
        id: RequestId,
        capture: &CaptureHandle,
    ) -> Result<Option<Packet>, RequestError> {
        capture
            .validate(&self.compiled)
            .map_err(|_| RequestError::Foreign)?;
        self.check_request_capture(id)?;
        self.take_request_output(id, capture.name())
            .map(|packet| packet.map(|packet| capture.retain_packet(packet)))
    }
    pub fn validate_bound_capture(
        &self,
        id: RequestId,
        capture: &CaptureHandle,
        packet: &Packet,
    ) -> Result<(), RequestError> {
        capture
            .validate(&self.compiled)
            .map_err(|_| RequestError::Foreign)?;
        self.validate_capture(id, capture.name(), packet)
    }
    pub fn bound_output_closed(&self, capture: &CaptureHandle) -> Result<bool, ConnectionError> {
        capture
            .validate(&self.compiled)
            .map_err(|_| ConnectionError::ForeignTopology)?;
        self.output_closed(capture.name())
    }
}

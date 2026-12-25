//! Typed names, not authority or owner proofs. A key can be used with any erased
//! `ComponentRef`; normal lookup and builder validation still check the actual
//! interface, direction, identity and scope.
//!
//! Payload mismatch is rejected before a graph can be constructed:
//! ```compile_fail,E0308
//! use phenix_graph::{ComponentRef, NetworkBuilder, InputKey, OutputKey};
//! fn connect(builder: &mut NetworkBuilder, a: &ComponentRef, b: &ComponentRef) {
//!     builder.connect(a.output_key(OutputKey::<i64>::new("out")).unwrap(),
//!         b.input_key(InputKey::<String>::new("in")).unwrap(),
//!         std::num::NonZeroUsize::new(1).unwrap()).unwrap();
//! }
//! ```
//! Direction is part of the key type:
//! ```compile_fail,E0308
//! use phenix_graph::{ComponentRef, OutputKey};
//! fn wrong(component: &ComponentRef) {
//!     component.input_key(OutputKey::<i64>::new("value"));
//! }
//! ```
use crate::network::{ComponentRef, InputRef, NetworkError, OutputRef};
use crate::{ContractValue, InterfaceError, PortDef, Value};

enum Mode<R> {
    Local,
    Encoded {
        lookup: fn(&ComponentRef, &str) -> Result<R, NetworkError>,
        definition: fn(&str) -> Result<PortDef, InterfaceError>,
    },
}
impl<R> Copy for Mode<R> {}
impl<R> Clone for Mode<R> {
    fn clone(&self) -> Self {
        *self
    }
}

/// A typed input name. `new` describes a local port; `encoded` uses the complete
/// `ContractValue::schema()` identity. Neither constructor grants access.
pub struct InputKey<T> {
    name: &'static str,
    mode: Mode<InputRef<T>>,
    encode: Option<fn(T) -> Value>,
}
impl<T> Copy for InputKey<T> {}
impl<T> Clone for InputKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: 'static> InputKey<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            mode: Mode::Local,
            encode: None,
        }
    }
    pub const fn name(&self) -> &'static str {
        self.name
    }
    pub fn definition(&self) -> Result<PortDef, InterfaceError> {
        match self.mode {
            Mode::Local => Ok(PortDef::local::<T>(self.name)),
            Mode::Encoded { definition, .. } => definition(self.name),
        }
    }
}
impl<T: ContractValue> InputKey<T> {
    pub const fn encoded(name: &'static str) -> Self {
        Self {
            name,
            mode: Mode::Encoded {
                lookup: ComponentRef::wire_input::<T>,
                definition: wire_definition::<T>,
            },
            encode: Some(Value::of::<T>),
        }
    }
}

/// A typed output name, distinct from an input key even for the same payload.
pub struct OutputKey<T> {
    name: &'static str,
    mode: Mode<OutputRef<T>>,
}
impl<T> Copy for OutputKey<T> {}
impl<T> Clone for OutputKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: 'static> OutputKey<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            mode: Mode::Local,
        }
    }
    pub const fn name(&self) -> &'static str {
        self.name
    }
    pub fn definition(&self) -> Result<PortDef, InterfaceError> {
        match self.mode {
            Mode::Local => Ok(PortDef::local::<T>(self.name)),
            Mode::Encoded { definition, .. } => definition(self.name),
        }
    }
}
impl<T: ContractValue> OutputKey<T> {
    pub const fn encoded(name: &'static str) -> Self {
        Self {
            name,
            mode: Mode::Encoded {
                lookup: ComponentRef::wire_output::<T>,
                definition: wire_definition::<T>,
            },
        }
    }
}

impl ComponentRef {
    pub fn input_key<T: 'static>(&self, key: InputKey<T>) -> Result<InputRef<T>, NetworkError> {
        match key.mode {
            Mode::Local => self.input::<T>(key.name),
            Mode::Encoded { lookup, .. } => lookup(self, key.name),
        }
    }
    pub fn output_key<T: 'static>(&self, key: OutputKey<T>) -> Result<OutputRef<T>, NetworkError> {
        match key.mode {
            Mode::Local => self.output::<T>(key.name),
            Mode::Encoded { lookup, .. } => lookup(self, key.name),
        }
    }
}

fn wire_definition<T: ContractValue>(name: &str) -> Result<PortDef, InterfaceError> {
    PortDef::wire::<T>(name)
}

impl<T: Send + Sync + 'static> InputKey<T> {
    /// Construct a local value for `new`, or the canonical wire envelope for
    /// `encoded`. Local payloads require neither Clone nor a codec.
    ///
    /// Conversion runs before admission and may panic, block or reenter through
    /// application codec code. Rejection returns this Value, not the original T.
    /// Keys grant no authority and infer no code/resource lease. To attach one,
    /// use `key.value(payload).with_lease(lease)` with raw admission.
    /// ```
    /// use phenix_graph::InputKey;
    /// struct MoveOnly(String);
    /// let value = InputKey::<MoveOnly>::new("input").value(MoveOnly("hello".into()));
    /// assert_eq!(value.borrow::<MoveOnly>().unwrap().0, "hello");
    /// let wire = InputKey::<i64>::encoded("input").value(7);
    /// assert_eq!(wire.bytes(), 7_i64.to_le_bytes());
    /// ```
    pub fn value(&self, payload: T) -> Value {
        match self.encode {
            Some(encode) => encode(payload),
            None => Value::local(payload),
        }
    }
}

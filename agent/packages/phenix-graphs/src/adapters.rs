//! Small local function adapters on the ordinary bounded process path.
use super::ComponentDef;
use crate::{
    Failure, Value, ValueError,
    interface::{Interface, InterfaceError, PortDef},
    process::{Process, ProcessContext, ProcessEmission, Step},
};
use std::{collections::BTreeMap, sync::Arc};

struct Adapter<F>(F);
impl<F> Process for Adapter<F>
where
    F: FnMut(&mut ProcessContext) -> Result<Step, Failure> + Send + 'static,
{
    fn step(&mut self, context: &mut ProcessContext) -> Result<Step, Failure> {
        (self.0)(context)
    }
}

impl ComponentDef {
    /// Transform local `input` into local `output`, once per activation.
    /// Cloning through the borrowed input is explicit application ownership;
    /// callers must ensure `T::clone` is safe under the input's lease contract.
    /// Captured capabilities in `handler` are explicitly shared between spawns.
    pub fn map<T, U, F>(handler: F) -> Self
    where
        T: Clone + Send + Sync + 'static,
        U: Send + Sync + 'static,
        F: Fn(T) -> U + Send + Sync + 'static,
    {
        Self::map_context_state(|| (), move |_, _, input| handler(input))
    }

    /// Transform with process-private state and the process's granted resources.
    /// Each spawn initializes fresh state; requests in the same process share it.
    /// The callback cannot retain a borrowed capability outside the activation.
    pub fn map_context_state<T, U, S, F>(
        initialize: impl Fn() -> S + Send + Sync + 'static,
        handler: F,
    ) -> Self
    where
        T: Clone + Send + Sync + 'static,
        U: Send + Sync + 'static,
        S: Send + 'static,
        F: Fn(&mut S, &ProcessContext, T) -> U + Send + Sync + 'static,
    {
        Self::filter_map_context_state(initialize, move |state, context, input| {
            Some(handler(state, context, input))
        })
    }

    /// Transform or intentionally suppress an input in the ordinary map path.
    pub fn filter_map<T, U, F>(handler: F) -> Self
    where
        T: Clone + Send + Sync + 'static,
        U: Send + Sync + 'static,
        F: Fn(T) -> Option<U> + Send + Sync + 'static,
    {
        Self::filter_map_context_state(|| (), move |_, _, input| handler(input))
    }

    fn filter_map_context_state<T, U, S, F>(
        initialize: impl Fn() -> S + Send + Sync + 'static,
        handler: F,
    ) -> Self
    where
        T: Clone + Send + Sync + 'static,
        U: Send + Sync + 'static,
        S: Send + 'static,
        F: Fn(&mut S, &ProcessContext, T) -> Option<U> + Send + Sync + 'static,
    {
        let handler = Arc::new(handler);
        Self::primitive(
            Arc::new(
                Interface::new(
                    [PortDef::local::<T>("input")],
                    [PortDef::local::<U>("output")],
                )
                .unwrap(),
            ),
            Arc::new(move || {
                let handler = handler.clone();
                let mut state = initialize();
                let mut emitted = false;
                Adapter(move |cx: &mut ProcessContext| {
                    if emitted {
                        emitted = false;
                        return Ok(Step::Complete);
                    }
                    let Some(value) = cx.take("input") else {
                        return Ok(if cx.is_eos("input") {
                            Step::Finished
                        } else {
                            Step::Complete
                        });
                    };
                    let mut suppressed = false;
                    let output = value.map_callback(|| {
                        let input = value
                            .borrow::<T>()
                            .ok_or_else(|| {
                                ValueError::LocalType {
                                    expected: std::any::type_name::<T>(),
                                    actual: value.identity(),
                                }
                                .failure()
                            })?
                            .clone();
                        Ok(match handler(&mut state, cx, input) {
                            Some(output) => Value::local(output),
                            None => {
                                suppressed = true;
                                Value::local(())
                            }
                        })
                    });
                    let output = value.finish_owned(output)?;
                    if suppressed {
                        return Ok(Step::Complete);
                    }
                    emitted = true;
                    Ok(Step::Emit(ProcessEmission::new("output", output)))
                })
            }),
        )
    }

    /// Route a local value to exactly one named output, or transform it into
    /// a separately typed fallback. Keys and port names are ordinary data.
    /// The finite route table is validated once, before any process runs.
    /// All publication, failure and lease handling use the normal runtime.
    pub fn route<T, U>(
        routes: BTreeMap<String, String>,
        fallback_port: impl Into<String>,
        select: impl Fn(&T) -> &str + Send + Sync + 'static,
        fallback: impl Fn(T) -> U + Send + Sync + 'static,
    ) -> Result<Self, InterfaceError>
    where
        T: Clone + Send + Sync + 'static,
        U: Send + Sync + 'static,
    {
        let fallback_port = fallback_port.into();
        let interface = Interface::new(
            [PortDef::local::<T>("input")],
            routes
                .values()
                .map(|port| PortDef::local::<T>(port))
                .chain([PortDef::local::<U>(&fallback_port)]),
        )?;
        let routes = Arc::new(routes);
        let select = Arc::new(select);
        let fallback = Arc::new(fallback);
        Ok(Self::primitive(
            Arc::new(interface),
            Arc::new(move || {
                let routes = routes.clone();
                let select = select.clone();
                let fallback = fallback.clone();
                let fallback_port = fallback_port.clone();
                let mut emitted = false;
                Adapter(move |cx: &mut ProcessContext| {
                    if emitted {
                        emitted = false;
                        return Ok(Step::Complete);
                    }
                    let Some(value) = cx.take("input") else {
                        return Ok(if cx.is_eos("input") {
                            Step::Finished
                        } else {
                            Step::Complete
                        });
                    };
                    let mut port = fallback_port.clone();
                    let output = value.map_callback(|| {
                        let input = value
                            .borrow::<T>()
                            .ok_or_else(|| {
                                ValueError::LocalType {
                                    expected: std::any::type_name::<T>(),
                                    actual: value.identity(),
                                }
                                .failure()
                            })?
                            .clone();
                        Ok(if let Some(selected) = routes.get(select(&input)) {
                            port.clone_from(selected);
                            Value::local(input)
                        } else {
                            Value::local(fallback(input))
                        })
                    });
                    let output = value.finish_owned(output)?;
                    emitted = true;
                    Ok(Step::Emit(ProcessEmission::new(port, output)))
                })
            }),
        ))
    }

    /// Consume borrowed local `input`, with no outputs or bare lease extraction.
    /// Captured capabilities in `handler` are explicitly shared between spawns.
    pub fn sink<T, F>(handler: F) -> Self
    where
        T: Send + Sync + 'static,
        F: Fn(&T) + Send + Sync + 'static,
    {
        let handler = Arc::new(handler);
        Self::primitive(
            Arc::new(Interface::new([PortDef::local::<T>("input")], []).unwrap()),
            Arc::new(move || {
                let handler = handler.clone();
                Adapter(move |cx: &mut ProcessContext| {
                    let Some(value) = cx.take("input") else {
                        return Ok(if cx.is_eos("input") {
                            Step::Finished
                        } else {
                            Step::Complete
                        });
                    };
                    let result = value.map_callback(|| {
                        handler(value.borrow::<T>().ok_or_else(|| {
                            ValueError::LocalType {
                                expected: std::any::type_name::<T>(),
                                actual: value.identity(),
                            }
                            .failure()
                        })?);
                        Ok(Value::local(()))
                    });
                    value.finish_owned(result)?;
                    Ok(Step::Complete)
                })
            }),
        )
    }
}

#[cfg(test)]
mod route_tests {
    use super::*;

    #[test]
    fn named_routes_are_validated_before_execution() {
        let invalid = ComponentDef::route(
            [("a".into(), "otherwise".into())].into(),
            "otherwise",
            |text: &String| text.as_str(),
            |text: String| text.len(),
        );
        assert!(invalid.is_err());
        let definition = ComponentDef::route(
            [("a".into(), "selected".into())].into(),
            "otherwise",
            |text: &String| text.as_str(),
            |text: String| text.len(),
        )
        .unwrap();
        assert_eq!(
            definition.interface().output("selected").unwrap(),
            &PortDef::local::<String>("selected")
        );
        assert_eq!(
            definition.interface().output("otherwise").unwrap(),
            &PortDef::local::<usize>("otherwise")
        );
    }
}

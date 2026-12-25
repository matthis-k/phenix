use phenix_graph::component::ComponentDef;
use phenix_graph::contract::Contract;
use phenix_graph::interface::{InterfacePhase, InterfaceReason, PortableSchemaField};
use phenix_graph::network::{NetworkBuilder, NetworkError};
use phenix_graph::process::{Process, ProcessContext, ProcessFactory, Step};
use phenix_graph::{ContractValue, Interface, PortDef, Schema};
use std::sync::Arc;

struct Noop;
impl Process for Noop {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        Ok(Step::Finished)
    }
}
fn factory() -> Arc<dyn ProcessFactory> {
    Arc::new(|| Noop)
}
fn io() -> Arc<Interface> {
    Arc::new(
        Interface::new(
            [PortDef::local::<i64>("in")],
            [PortDef::local::<i64>("out")],
        )
        .unwrap(),
    )
}
fn contract() -> Contract {
    Contract::new("test/worker", io()).unwrap()
}
fn leaf(claimed: bool) -> Arc<ComponentDef> {
    let definition = ComponentDef::primitive(io(), factory());
    Arc::new(if claimed {
        definition.claim(&contract()).unwrap()
    } else {
        definition
    })
}
#[test]
fn definition_equality_is_exact_and_shape_never_infers_semantics() {
    let c = contract();
    assert_eq!(c, Contract::new("test/worker", io()).unwrap());
    c.check_shape(&io()).unwrap();
    assert_eq!(
        *c.check_implementation(&leaf(false)).unwrap_err().reason,
        InterfaceReason::MissingExplicitClaim {
            contract: c.id().into(),
        }
    );
    c.check_implementation(&leaf(true)).unwrap();
    let extra = Arc::new(
        Interface::new(
            [PortDef::local::<i64>("in")],
            [
                PortDef::local::<i64>("out"),
                PortDef::local::<bool>("private"),
            ],
        )
        .unwrap(),
    );
    assert!(c.check_shape(&extra).is_err());
    let other = Contract::new(c.id(), extra.clone()).unwrap();
    assert_ne!(c, other);
    assert_eq!(
        *c.check_definition(&other).unwrap_err().reason,
        InterfaceReason::DifferingContractDefinition {
            expected: c.clone(),
            actual: other.clone(),
        }
    );
    assert!(
        ComponentDef::primitive(io(), factory())
            .claim(&c)
            .unwrap()
            .claim(&other)
            .is_err()
    );
    assert!(
        ComponentDef::primitive(Arc::new(Interface::default()), factory())
            .claim(&c)
            .is_err()
    );
}

#[test]
fn definition_errors_own_invalid_data_and_preserve_validation_order() {
    for (field, message) in [
        (PortableSchemaField::Name, "invalid portable schema name"),
        (
            PortableSchemaField::Structure,
            "invalid portable schema structure",
        ),
        (PortableSchemaField::Codec, "invalid portable schema codec"),
    ] {
        for invalid in ["", " \t", "bad\nvalue"] {
            let mut schema = Wire::schema();
            match field {
                PortableSchemaField::Name => schema.name = invalid.into(),
                PortableSchemaField::Structure => schema.structure = invalid.into(),
                PortableSchemaField::Codec => schema.codec = invalid.into(),
            }
            // Schema checks precede the invalid port name check.
            let error = PortDef::portable("", &schema).unwrap_err();
            assert_eq!(
                *error.reason,
                InterfaceReason::InvalidPortableSchema {
                    field,
                    value: invalid.into(),
                }
            );
            assert_eq!(error.phase, InterfacePhase::Definition);
            assert_eq!(
                error.to_string(),
                format!("Definition interface at \"\": {message}")
            );
        }
    }
    let schema = Schema {
        name: "".into(),
        structure: "".into(),
        codec: "".into(),
        revision: 0,
    };
    assert!(matches!(
        *PortDef::portable("", &schema).unwrap_err().reason,
        InterfaceReason::InvalidPortableSchema {
            field: PortableSchemaField::Name,
            ..
        }
    ));
    let mut schema = Wire::schema();
    schema.revision = 0;
    PortDef::portable("value", &schema).unwrap();

    for name in [
        String::new(),
        "bad\nname".into(),
        "x".repeat(phenix_graph::MAX_IDENTIFIER_BYTES + 1),
    ] {
        let error = Interface::new([PortDef::local::<i64>(&name)], []).unwrap_err();
        assert_eq!(
            *error.reason,
            InterfaceReason::InvalidPortName {
                name: name.clone().into()
            }
        );
        assert_eq!(PortDef::portable(&name, &schema).unwrap_err(), error);
    }
    for output in [false, true] {
        let ports = [
            PortDef::local::<i64>("value"),
            PortDef::local::<bool>("value"),
        ];
        let error = if output {
            Interface::new([], ports)
        } else {
            Interface::new(ports, [])
        }
        .unwrap_err();
        assert_eq!(
            *error.reason,
            InterfaceReason::DuplicatePort {
                name: "value".into()
            }
        );
        assert!(error.to_string().contains("duplicate port name \"value\""));
    }
    // Input validation still precedes output validation.
    assert!(matches!(
        *Interface::new([PortDef::local::<i64>("")], [PortDef::local::<i64>("bad\n")]).unwrap_err().reason,
        InterfaceReason::InvalidPortName { name } if name.is_empty()
    ));
    for id in [
        String::new(),
        "bad//id".into(),
        "bad id".into(),
        "x".repeat(phenix_graph::MAX_IDENTIFIER_BYTES + 1),
    ] {
        let error = Contract::new(&id, io()).unwrap_err();
        assert_eq!(
            *error.reason,
            InterfaceReason::InvalidContractIdentity { id: id.into() }
        );
        assert_eq!(error.reason.to_string(), "invalid contract identity");
    }
    let expected = contract();
    let actual = Contract::new("test/other", io()).unwrap();
    assert_eq!(
        *expected.check_definition(&actual).unwrap_err().reason,
        InterfaceReason::DifferingContractDefinition { expected, actual }
    );
}

#[test]
fn exact_shape_errors_preserve_direction_endpoint_and_type_context() {
    for output in [false, true] {
        let port = PortDef::local::<i64>("value");
        let shape = if output {
            Interface::new([], [port.clone()])
        } else {
            Interface::new([port.clone()], [])
        }
        .unwrap();
        let c = Contract::new("test/shape", Arc::new(shape.clone())).unwrap();
        shape.check_shape(&shape).unwrap();
        let wrong_type = PortDef::local::<bool>("value");
        let mistyped = if output {
            Interface::new([], [wrong_type.clone()])
        } else {
            Interface::new([wrong_type.clone()], [])
        }
        .unwrap();
        let reversed = if output {
            Interface::new([port.clone()], [])
        } else {
            Interface::new([], [port.clone()])
        }
        .unwrap();
        let empty = Interface::default();
        for (expected, actual, reason, message, expected_type, actual_type) in [
            (
                &shape,
                &empty,
                InterfaceReason::MissingPort,
                "missing port",
                Some(port.value.clone()),
                None,
            ),
            (
                &empty,
                &shape,
                InterfaceReason::ExtraPort,
                "extra port",
                None,
                Some(port.value.clone()),
            ),
            (
                &shape,
                &mistyped,
                InterfaceReason::IncompatibleType,
                "incompatible port type",
                Some(port.value.clone()),
                Some(wrong_type.value),
            ),
            (
                &shape,
                &reversed,
                InterfaceReason::WrongDirection,
                "port has wrong direction",
                Some(port.value.clone()),
                Some(port.value.clone()),
            ),
        ] {
            let error = expected.check_shape(actual).unwrap_err();
            assert_eq!(error.contract, None);
            assert_eq!(
                error.endpoint.as_deref(),
                Some(if output {
                    "output value"
                } else {
                    "input value"
                })
            );
            assert_eq!(*error.reason, reason);
            assert_eq!(error.reason.to_string(), message);
            assert_eq!(error.phase, InterfacePhase::Definition);
            assert_eq!(error.expected, expected_type);
            assert_eq!(error.actual, actual_type);
            if expected == &shape {
                let mut contextual = error;
                contextual.contract = Some(c.id().into());
                assert_eq!(c.check_shape(actual).unwrap_err(), contextual);
            }
        }
    }
}

#[test]
fn compiled_binding_restricts_ports_types_and_generation() {
    let promised = Contract::new(
        "test/output",
        Arc::new(Interface::new([], [PortDef::local::<i64>("out")]).unwrap()),
    )
    .unwrap();
    let mut builder = NetworkBuilder::new();
    builder
        .add(
            "worker",
            Arc::new(
                ComponentDef::primitive(promised.required().clone(), factory())
                    .claim(&promised)
                    .unwrap(),
            ),
        )
        .unwrap();
    let network = builder.build().unwrap();
    let a = network.compile().unwrap();
    let b = network.compile().unwrap();
    let bound = a.bind("worker", &promised).unwrap();
    assert!(bound.input::<i64>("in").is_err());
    assert!(bound.output::<bool>("out").is_err());
    let output = bound.output::<i64>("out").unwrap();
    assert_eq!(output.resolve(&a).unwrap(), (0, "out"));
    assert!(matches!(
        output.resolve(&b),
        Err(NetworkError::ForeignScope)
    ));
}

struct Wire;
impl ContractValue for Wire {
    fn schema() -> Schema {
        Schema {
            name: "contract.packet".into(),
            revision: 1,
            structure: "unit".into(),
            codec: "unit-v1".into(),
        }
    }
    fn encode(&self) -> Vec<u8> {
        vec![]
    }
    fn decode(_: &[u8]) -> Result<Self, phenix_graph::Failure> {
        Ok(Self)
    }
}

#[test]
fn wire_bindings_use_complete_schema_and_never_local_type_identity() {
    let interface = Arc::new(
        Interface::new(
            [PortDef::wire::<Wire>("in").unwrap()],
            [PortDef::wire::<Wire>("out").unwrap()],
        )
        .unwrap(),
    );
    let contract = Contract::new("test/wire", interface.clone()).unwrap();
    let mut builder = NetworkBuilder::new();
    builder
        .add(
            "wire",
            Arc::new(
                ComponentDef::primitive(interface, factory())
                    .claim(&contract)
                    .unwrap(),
            ),
        )
        .unwrap();
    let compiled = builder.build().unwrap().compile().unwrap();
    let bound = compiled.bind("wire", &contract).unwrap();
    assert!(bound.input::<Wire>("in").is_err());
    assert!(bound.output::<Wire>("out").is_err());
    assert_eq!(
        bound
            .wire_input::<Wire>("in")
            .unwrap()
            .resolve(&compiled)
            .unwrap(),
        [(0, "in".into())]
    );
    assert_eq!(
        bound
            .wire_output::<Wire>("out")
            .unwrap()
            .resolve(&compiled)
            .unwrap(),
        (0, "out")
    );
    let mut changed = Wire::schema();
    changed.revision += 1;
    let conflict = Contract::new(
        "test/wire",
        Arc::new(
            Interface::new(
                [PortDef::portable("in", &changed).unwrap()],
                [PortDef::wire::<Wire>("out").unwrap()],
            )
            .unwrap(),
        ),
    )
    .unwrap();
    assert!(contract.check_shape(conflict.required()).is_err());
    assert!(compiled.check_contract_catalog([&conflict]).is_err());
}

#[test]
fn claims_and_registered_definitions_share_one_namespace() {
    let conflict = Contract::new(contract().id(), Arc::new(Interface::default())).unwrap();
    let mut builder = NetworkBuilder::new();
    builder.add("worker", leaf(true)).unwrap();
    let compiled = builder.build().unwrap().compile().unwrap();
    compiled.check_contract_catalog([&contract()]).unwrap();
    assert!(compiled.check_contract_catalog([&conflict]).is_err());
}

#[test]
fn only_a_claim_implements_a_contract() {
    let mut builder = NetworkBuilder::new();
    builder.add("claimed", leaf(true)).unwrap();
    builder.add("same-shape", leaf(false)).unwrap();
    let compiled = builder.build().unwrap().compile().unwrap();
    compiled
        .check_implementation("claimed", &contract())
        .unwrap();
    for path in ["same-shape", "absent"] {
        assert!(compiled.check_implementation(path, &contract()).is_err());
        assert!(compiled.bind(path, &contract()).is_err());
    }
    let claims = compiled.inspect("claimed").unwrap().claims();
    assert_eq!(claims, [contract()]);
}

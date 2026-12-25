use phenix_graph::process::{Process, ProcessContext, Step};
use phenix_graph::{InputKey, Interface, NetworkBuilder, NetworkError, OutputKey, PortDef};
use std::sync::Arc;

struct Noop;
impl Process for Noop {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        Ok(Step::Finished)
    }
}

#[test]
fn a_key_finds_only_a_port_of_its_own_name_type_and_encoding() {
    let interface = Interface::new(
        [
            PortDef::local::<i64>("local"),
            PortDef::wire::<i64>("wire").unwrap(),
        ],
        [
            PortDef::local::<i64>("local"),
            PortDef::wire::<i64>("wire").unwrap(),
        ],
    )
    .unwrap();
    let mut builder = NetworkBuilder::new();
    let node = builder
        .node("node", Arc::new(interface), Arc::new(|| Noop))
        .unwrap();
    assert!(node.input_key(InputKey::<i64>::new("local")).is_ok());
    assert!(node.output_key(OutputKey::<i64>::new("local")).is_ok());
    assert!(node.input_key(InputKey::<i64>::encoded("wire")).is_ok());
    assert!(node.output_key(OutputKey::<i64>::encoded("wire")).is_ok());
    for error in [
        node.input_key(InputKey::<i64>::encoded("local")).err(),
        node.input_key(InputKey::<i64>::new("wire")).err(),
        node.output_key(OutputKey::<i64>::encoded("local")).err(),
        node.output_key(OutputKey::<i64>::new("wire")).err(),
    ] {
        assert!(matches!(error, Some(NetworkError::WrongType { .. })));
    }
    assert!(matches!(
        node.input_key(InputKey::<String>::new("local")),
        Err(NetworkError::WrongType { .. })
    ));
    assert!(matches!(
        node.input_key(InputKey::<i64>::new("absent")),
        Err(NetworkError::UnknownInput(_))
    ));
}

#[cfg(feature = "derive")]
#[derive(phenix_graph::ContractValue, Debug, PartialEq)]
#[contract(schema = "ports/codec-golden")]
struct Record {
    r#type: i64,
    value: Option<()>,
}

#[cfg(feature = "derive")]
#[test]
fn contract_value_record_codec_keeps_its_length_framed_golden_bytes() {
    use phenix_graph::ContractValue;
    for tag in [0, 1] {
        let value = Record {
            r#type: 7,
            value: (tag == 1).then_some(()),
        };
        let bytes = [
            8, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, tag,
        ];
        assert_eq!(value.encode(), bytes);
        assert_eq!(Record::decode(&bytes).unwrap(), value);
        for length in 0..bytes.len() {
            assert!(Record::decode(&bytes[..length]).is_err());
        }
        let mut trailing = bytes.to_vec();
        trailing.push(0);
        assert!(Record::decode(&trailing).is_err());
    }
}

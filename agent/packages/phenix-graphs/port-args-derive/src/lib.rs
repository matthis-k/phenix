//! `#[derive(ContractValue)]`: a record codec with an explicit schema.
use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod contract_value;

#[proc_macro_derive(ContractValue, attributes(contract, slot))]
pub fn contract_value(input: TokenStream) -> TokenStream {
    contract_value::derive(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_requires_one_explicit_nonempty_schema() {
        for (input, message) in [
            (
                syn::parse_quote!(
                    struct Missing {
                        value: i64,
                    }
                ),
                "requires #[contract",
            ),
            (
                syn::parse_quote!(
                    #[contract(schema = " ")]
                    struct Empty {
                        value: i64,
                    }
                ),
                "schema must not be empty",
            ),
            (
                syn::parse_quote!(
                    #[contract(schema = "a", schema = "b")]
                    struct Duplicate {
                        value: i64,
                    }
                ),
                "duplicate contract schema",
            ),
        ] {
            assert!(
                contract_value::derive(input)
                    .unwrap_err()
                    .to_string()
                    .contains(message)
            );
        }
    }
}

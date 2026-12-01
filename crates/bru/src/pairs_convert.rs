use crate::pairs::parse_pairs;
use cottonapi_core::{Assertion, KeyValue, Variable};
use std::collections::BTreeMap;

pub(crate) fn to_key_values(body: &str) -> Vec<KeyValue> {
    parse_pairs(body)
        .into_iter()
        .map(|pair| KeyValue {
            name: pair.name,
            value: pair.value,
            enabled: pair.enabled,
            description: pair.description,
        })
        .collect()
}

pub(crate) fn to_variables(body: &str) -> Vec<Variable> {
    parse_pairs(body)
        .into_iter()
        .map(|pair| Variable {
            name: pair.name,
            value: pair.value,
            enabled: pair.enabled,
            expression: pair.expression,
            secret: false,
        })
        .collect()
}

pub(crate) fn to_assertions(body: &str) -> Vec<Assertion> {
    parse_pairs(body)
        .into_iter()
        .map(|pair| Assertion {
            expression: pair.name,
            expected: pair.value,
            enabled: pair.enabled,
        })
        .collect()
}

pub(crate) fn to_settings(body: &str) -> BTreeMap<String, String> {
    parse_pairs(body)
        .into_iter()
        .filter(|pair| pair.enabled)
        .map(|pair| (pair.name, pair.value))
        .collect()
}

//! The weather widget's params migrator.
//! Version 0.2.0 empties the location's default from "Prague",
//! so the Deck asks a new widget's owner where they are.
//! A widget saved before then without a location of its own showed Prague
//! and keeps it: params are stored sparse, so the old default is written out.

use std::io::{Read, Write};

use serde::Deserialize;
use serde_json::{Map, Value, json};

const LOCATION: &str = "location";
const OLD_DEFAULT_LOCATION: &str = "Prague";
const DEFAULT_EMPTIED_IN: semver::Version = semver::Version::new(0, 2, 0);

#[derive(Debug, Deserialize)]
struct Input {
    params_version: Option<semver::Version>,
    params: Map<String, Value>,
}

/// Read one protocol-0 input from `input` and write its overlay to `output`.
pub fn run(input: impl Read, mut output: impl Write) -> std::io::Result<()> {
    let input: Input = serde_json::from_reader(input)?;
    serde_json::to_writer(&mut output, &overlay(&input))?;
    writeln!(output)
}

fn overlay(input: &Input) -> Value {
    let relied_on_old_default = input
        .params_version
        .as_ref()
        .is_none_or(|stamp| *stamp < DEFAULT_EMPTIED_IN)
        && !input.params.contains_key(LOCATION);
    if relied_on_old_default {
        json!({ LOCATION: OLD_DEFAULT_LOCATION })
    } else {
        json!({})
    }
}

#[cfg(test)]
mod tests;

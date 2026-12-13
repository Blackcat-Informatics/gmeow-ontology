// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! File boundary for the witnessed blood pressure projection.

use std::path::{Path, PathBuf};

use gmeow_cli_core::Reporter;
use gmeow_errors::Result;
use gmeow_logic_compile::blood_pressure::{Blutdruck, Carrier, Witness};

use super::fail;
use crate::output::{resolve_path, write_bytes};
use crate::{BloodPressureCommands, WitnessLocation};

const CODE: &str = "gmeow-cli.correspondence.blood-pressure";

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|error| {
        gmeow_errors::Diag::modeling_error(CODE, format!("cannot read {}: {error}", path.display()))
    })
}

fn destination(output: &Path, inputs: &[&Path]) -> Result<PathBuf> {
    let resolved = resolve_path(output)?;
    for input in inputs {
        if resolve_path(input)? == resolved {
            return Err(gmeow_errors::Diag::modeling_error(
                CODE,
                format!("{} collides with another input or output", output.display()),
            ));
        }
    }
    Ok(resolved)
}

fn open_witness<'a>(location: &WitnessLocation, bytes: Option<&'a [u8]>) -> Result<Witness<'a>> {
    match (location.embedded, bytes) {
        (true, None) => Ok(Witness::Embedded),
        (false, Some(bytes)) => Ok(Witness::Sidecar(bytes)),
        _ => Err(gmeow_errors::Diag::modeling_error(
            CODE,
            "select exactly one witness location",
        )),
    }
}

fn execute(template: &Path, operation: &BloodPressureCommands) -> Result<()> {
    use BloodPressureCommands::{Get, Put, Recover};
    let projection = Blutdruck::from_opt(&read(template)?)?;
    let (composition, output, witness) = match operation {
        Get {
            source,
            prior,
            output,
            witness,
        } => {
            let output = destination(output, &[source, prior, template])?;
            let sidecar = witness
                .sidecar
                .as_deref()
                .map(|path| destination(path, &[source, prior, template, &output]))
                .transpose()?;
            let carrier = match (witness.embedded, sidecar.as_ref()) {
                (true, None) => Carrier::Embedded,
                (false, Some(_)) => Carrier::Sidecar,
                _ => {
                    return Err(gmeow_errors::Diag::modeling_error(
                        CODE,
                        "select exactly one witness location",
                    ));
                }
            };
            let result = projection.get(&read(source)?, &read(prior)?, carrier)?;
            let evidence = serde_json::to_string_pretty(&result.evidence).map_err(|error| {
                gmeow_errors::Diag::modeling_error(CODE, format!("cannot render evidence: {error}"))
            })?;
            match (sidecar, result.sidecar) {
                (Some(path), Some(bytes)) => write_bytes(&path, &bytes)?,
                (None, None) => {}
                _ => {
                    return Err(gmeow_errors::Diag::modeling_error(
                        CODE,
                        "projection changed the selected witness carrier",
                    ));
                }
            }
            write_bytes(&output, &result.composition)?;
            println!("{evidence}");
            return Ok(());
        }
        Recover {
            composition,
            output,
            witness,
        }
        | Put {
            composition,
            output,
            witness,
            ..
        } => (composition, output, witness),
    };
    let mut inputs = vec![template, composition.as_path()];
    if let Put { source, edited, .. } = operation {
        inputs.extend([source.as_path(), edited.as_path()]);
    }
    inputs.extend(witness.sidecar.as_deref());
    let output = destination(output, &inputs)?;
    let sidecar = witness.sidecar.as_deref().map(read).transpose()?;
    let witness = open_witness(witness, sidecar.as_deref())?;
    let original = read(composition)?;
    let turtle = if let Put { source, edited, .. } = operation {
        projection.put(&read(source)?, &original, witness, &read(edited)?)?
    } else {
        projection.recover(&original, witness)?
    };
    write_bytes(&output, &turtle)
}

pub(crate) fn blood_pressure(
    reporter: &dyn Reporter,
    template: &Path,
    operation: &BloodPressureCommands,
) -> i32 {
    match execute(template, operation) {
        Ok(()) => 0,
        Err(error) => fail(reporter, CODE, error.to_string()),
    }
}

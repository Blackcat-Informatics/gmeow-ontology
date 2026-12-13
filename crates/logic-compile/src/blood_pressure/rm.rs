// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Resolve the complete RM coordinates before reading or changing a quantity.

use gmeow_errors::Result;
use purrdf::xsd::exact::Decimal;
use purrdf_lex::json::{self, Number, Value};

use super::{ROLES, Role, cause, invalid};

const ROOT: &str = "openEHR-EHR-COMPOSITION.registereintrag.v1";
const OBS: &str = "openEHR-EHR-OBSERVATION.blood_pressure.v2";

impl Role {
    pub(super) fn path(self) -> String {
        format!(
            "/content[{OBS}]/data[at0001]/events[at0006]/data[at0003]/items[{}]/value",
            self.node()
        )
    }
}

/// Preserve all number lexemes and reject duplicate keys even in feeder metadata.
pub(super) fn read(bytes: &[u8]) -> Result<Value> {
    json::read_slice(
        bytes,
        json::Limits {
            unique_members: true,
            ..json::Limits::DEFAULT
        },
    )
    .map_err(cause)
}

/// The common lexical domain is an XSD decimal written as a JSON number.
/// Preserve trailing zeroes without rounding through floating point.
pub(super) fn magnitude(lexical: &str) -> Result<Number> {
    let number = Number::from_lexeme(lexical).map_err(cause)?;
    let decimal = lexical.parse::<Decimal>().map_err(cause)?;
    if decimal < Decimal::ZERO || decimal >= "1000".parse::<Decimal>().map_err(cause)? {
        return Err(invalid("Blutdruck magnitude outside [0, 1000) mm[Hg]"));
    }
    Ok(number)
}

fn require(value: &Value, path: &str, expected: &str) -> Result<()> {
    if value.pointer(path).and_then(Value::as_str) != Some(expected) {
        return Err(invalid(format!("expected {expected} at RM path {path}")));
    }
    Ok(())
}

fn index(array: &Value, id: &str) -> Result<usize> {
    let mut matches = array
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, item)| item["archetype_node_id"].as_str() == Some(id));
    match (matches.next(), matches.next()) {
        (Some((index, _)), None) => Ok(index),
        _ => Err(invalid(format!(
            "expected exactly one RM child with archetype_node_id {id}"
        ))),
    }
}

#[derive(Clone)]
pub(super) struct Composition {
    rm: Value,
    systolic: String,
    diastolic: String,
    pub(super) time: String,
}

impl Composition {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self> {
        let rm = read(bytes)?;
        require(&rm, "/_type", "COMPOSITION")?;
        require(&rm, "/archetype_node_id", ROOT)?;
        require(&rm, "/archetype_details/archetype_id/value", ROOT)?;
        require(&rm, "/archetype_details/template_id/value", "Blutdruck")?;
        require(&rm, "/feeder_audit/_type", "FEEDER_AUDIT")?;
        let observation_index = index(&rm["content"], OBS)?;
        let obs = &rm["content"][observation_index];
        require(obs, "/_type", "OBSERVATION")?;
        require(obs, "/archetype_details/archetype_id/value", OBS)?;
        require(obs, "/archetype_details/template_id/value", "Blutdruck")?;
        require(obs, "/language/code_string", "de")?;
        require(obs, "/subject/_type", "PARTY_SELF")?;
        require(obs, "/data/archetype_node_id", "at0001")?;
        let events = &obs["data"]["events"];
        let event_index = index(events, "at0006")?;
        let event = &events[event_index];
        require(event, "/_type", "POINT_EVENT")?;
        require(event, "/time/_type", "DV_DATE_TIME")?;
        require(event, "/data/_type", "ITEM_TREE")?;
        require(event, "/data/archetype_node_id", "at0003")?;
        let time = event["time"]["value"]
            .as_str()
            .ok_or_else(|| invalid("missing POINT_EVENT time"))?
            .to_owned();
        require(&rm, "/context/start_time/value", &time)?;
        let items = &event["data"]["items"];
        let coordinate = |role: Role| -> Result<String> {
            let i = index(items, role.node())?;
            let item = &items[i];
            require(item, "/_type", "ELEMENT")?;
            require(item, "/name/value", role.label())?;
            require(item, "/value/_type", "DV_QUANTITY")?;
            require(item, "/value/units", "mm[Hg]")?;
            let value = item["value"]["magnitude"].as_number().ok_or_else(|| {
                invalid(format!("expected a numeric DV_QUANTITY at {}", role.path()))
            })?;
            magnitude(value.lexeme())?;
            Ok(format!(
                "/content/{observation_index}/data/events/{event_index}/data/items/{i}/value/magnitude"
            ))
        };
        let systolic = coordinate(Role::Systolic)?;
        let diastolic = coordinate(Role::Diastolic)?;
        Ok(Self {
            rm,
            systolic,
            diastolic,
            time,
        })
    }

    fn pointer(&self, role: Role) -> &str {
        match role {
            Role::Systolic => &self.systolic,
            Role::Diastolic => &self.diastolic,
        }
    }

    pub(super) fn value(&self, role: Role) -> Result<&str> {
        self.rm
            .pointer(self.pointer(role))
            .and_then(Value::as_number)
            .map(Number::lexeme)
            .ok_or_else(|| invalid("missing bound magnitude"))
    }

    pub(super) fn set(&mut self, role: Role, value: Number) -> Result<()> {
        let pointer = self.pointer(role).to_owned();
        let target = self
            .rm
            .pointer_mut(&pointer)
            .ok_or_else(|| invalid("missing bound magnitude"))?;
        *target = Value::Number(value);
        Ok(())
    }

    pub(super) fn require_magnitude_edit(&self, edited: &Self) -> Result<()> {
        let mut permitted = self.clone();
        for role in ROLES {
            permitted.set(role, magnitude(edited.value(role)?)?)?;
        }
        let mut actual = edited.rm.clone();
        actual.sort_keys();
        permitted.rm.sort_keys();
        if json::write_compact(&actual) != json::write_compact(&permitted.rm) {
            return Err(invalid(
                "only the selected DV_QUANTITY magnitudes are editable",
            ));
        }
        Ok(())
    }

    pub(super) fn require_lineage(&self, fhir: &str, composer: &str) -> Result<()> {
        let ids = &self.rm["feeder_audit"]["originating_system_item_ids"];
        let fhir_id = fhir
            .strip_prefix("fhir:")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| invalid("expected a FHIR logical identifier"))?;
        if !ids.as_array().into_iter().flatten().any(|id| {
            id["type"].as_str() == Some("fhir_logical_id") && id["id"].as_str() == Some(fhir_id)
        }) || !self.rm["composer"]["identifiers"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|id| id["id"].as_str() == Some(composer))
        {
            return Err(invalid(
                "RDF authority or attribution differs from RM feeder lineage or composer",
            ));
        }
        Ok(())
    }

    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut document = json::write_pretty(&self.rm);
        document.push('\n');
        document.into_bytes()
    }

    pub(super) fn embed(&mut self, payload: String) -> Result<()> {
        let audit = self
            .rm
            .get_mut("feeder_audit")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| invalid("missing feeder audit"))?;
        if audit.contains_key("original_content") {
            return Err(invalid(
                "occupied feeder_audit.original_content, select sidecar explicitly",
            ));
        }
        audit.push(
            "original_content",
            Value::object([
                ("_type", "DV_PARSABLE"),
                ("formalism", "text/turtle"),
                ("value", payload.as_str()),
            ]),
        );
        Ok(())
    }

    pub(super) fn extract(&self) -> Result<(&str, Vec<u8>)> {
        let content = &self.rm["feeder_audit"]["original_content"];
        require(content, "/_type", "DV_PARSABLE")?;
        require(content, "/formalism", "text/turtle")?;
        if content.as_object().map(|object| object.len()) != Some(3) {
            return Err(invalid("malformed DV_PARSABLE witness"));
        }
        let payload = content["value"]
            .as_str()
            .ok_or_else(|| invalid("missing embedded Turtle"))?;
        let mut bare = self.clone();
        bare.rm
            .get_mut("feeder_audit")
            .and_then(Value::as_object_mut)
            .and_then(|audit| audit.remove("original_content"))
            .ok_or_else(|| invalid("missing original content"))?;
        Ok((payload, bare.bytes()))
    }
}

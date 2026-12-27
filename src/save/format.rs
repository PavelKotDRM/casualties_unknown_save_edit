use std::io::{Read, Write};

use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde_json::Value;

use super::SaveError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFormat {
    Gzip,
    PlainJson,
}

/// Decodes JSON, recognizing gzip and an optional UTF-8 BOM.
pub fn decode(bytes: &[u8]) -> Result<(Value, SaveFormat), SaveError> {
    let (text, format) = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut text = Vec::new();
        GzDecoder::new(bytes)
            .read_to_end(&mut text)
            .map_err(SaveError::Decompress)?;
        (text, SaveFormat::Gzip)
    } else {
        (bytes.to_vec(), SaveFormat::PlainJson)
    };
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&text);
    let value = serde_json::from_slice(text).map_err(SaveError::Json)?;
    validate_structure(&value)?;
    Ok((value, format))
}

/// A format check only; unfamiliar fields and game versions are preserved.
pub fn validate(value: &Value) -> Result<(), SaveError> {
    validate_structure(value)?;
    super::inspect::check_types(value)
}

fn validate_structure(value: &Value) -> Result<(), SaveError> {
    let object = value
        .as_object()
        .ok_or_else(|| SaveError::NotASave("the root is not a JSON object".into()))?;
    if !object.get("body").is_some_and(Value::is_object) {
        return Err(SaveError::NotASave("expected a \"body\" object".into()));
    }
    for (key, components) in [("limbs", "limbComponents"), ("items", "itemComponents")] {
        let array = object
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| SaveError::NotASave(format!("expected a \"{key}\" array")))?;
        if let Some(values) = object.get(components)
            && !values
                .as_array()
                .is_some_and(|values| values.len() == array.len())
        {
            return Err(SaveError::NotASave(format!(
                "\"{components}\" must have one entry per element of \"{key}\""
            )));
        }
    }
    Ok(())
}

pub fn encode(value: &Value, format: SaveFormat) -> Vec<u8> {
    let text = crate::json::to_ascii_json(value);
    match format {
        SaveFormat::PlainJson => text.into_bytes(),
        SaveFormat::Gzip => {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
            encoder
                .write_all(text.as_bytes())
                .expect("writing to a Vec cannot fail");
            encoder.finish().expect("writing to a Vec cannot fail")
        }
    }
}

pub fn to_pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).expect("serialising a Value cannot fail")
}

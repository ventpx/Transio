//! Vapor content negotiation and keyed request decoding. Keep numeric tokens
//! intact until validation and report the original Swift coding paths.
use super::{ApiError, Translation, errors, multipart::Parts};
use axum::{
    body::Bytes,
    extract::{FromRequest, Request},
    http::{StatusCode, header},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use std::{collections::HashMap, fmt};

type Object = HashMap<String, Box<RawValue>>;

pub(super) enum Content {
    Json(Object),
    Multipart(Parts),
    Form(HashMap<String, Vec<String>>),
}

impl<S: Send + Sync> FromRequest<S> for Content {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let mime = request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .trim()
            .to_owned();
        let media = mime.split(';').next().unwrap_or_default().trim();
        if !matches!(
            media,
            "application/json"
                | "application/vnd.api+json"
                | "text/plain"
                | "application/x-www-form-urlencoded"
                | "multipart/form-data"
        ) {
            let detail = if media.contains('/') {
                format!("Support for reading media type '{mime}' has not been configured.")
            } else {
                "Can't decode data without a content type".to_string()
            };
            return Err(ApiError(StatusCode::UNSUPPORTED_MEDIA_TYPE, detail));
        }
        let bytes = Bytes::from_request(request, state)
            .await
            .map_err(|e| ApiError(e.status(), e.body_text()))?;
        if bytes.is_empty() {
            return Err(ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Unprocessable Entity".into(),
            ));
        }
        match media {
            "text/plain" => Err(ApiError::bad(
                "Value was not of type 'Dictionary<String, Decodable>' at path ''. Plaintext decoding does not support dictionaries.",
            )),
            "application/x-www-form-urlencoded" => Self::form(&bytes),
            "multipart/form-data" => Parts::parse(&mime, bytes).await.map(Self::Multipart),
            _ => Self::json(&bytes),
        }
    }
}

struct Keyed;
impl<'de> Visitor<'de> for Keyed {
    type Value = Object;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Object, M::Error> {
        let mut values = Object::new();
        while let Some((key, value)) = map.next_entry()? {
            // Foundation keeps the first occurrence of a repeated key.
            values.entry(key).or_insert(value);
        }
        Ok(values)
    }
}

fn actual(value: &RawValue) -> &'static str {
    match value.get().as_bytes()[0] {
        b'"' => "a string",
        b'[' => "an array",
        b'{' => "a dictionary",
        b't' | b'f' => "bool",
        b'n' => "null",
        _ => "number",
    }
}

fn string(field: &str, value: &RawValue) -> Result<String, ApiError> {
    if value.get() == "null" {
        return Err(errors::null(
            field,
            if field == "imageData" {
                "Data"
            } else {
                "String"
            },
        ));
    }
    serde_json::from_str(value.get())
        .map_err(|_| ApiError::bad(errors::wrong_type(field, "String", actual(value))))
}

// JSONDecoder permits a trailing comma. Retry malformed input only, skipping
// quoted text, and preserve byte offsets for diagnostics.
fn without_trailing_commas(bytes: &[u8]) -> Vec<u8> {
    let mut result = bytes.to_vec();
    let mut quoted = false;
    let mut escape = false;
    let mut comma = None;
    let mut previous = None;
    for (i, &byte) in bytes.iter().enumerate() {
        if quoted {
            if escape {
                escape = false;
            } else if byte == b'\\' {
                escape = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else if !byte.is_ascii_whitespace() {
            if matches!(byte, b']' | b'}')
                && let Some(index) = comma
            {
                result[index] = b' ';
            }
            quoted = byte == b'"';
            comma = (byte == b',' && !matches!(previous, Some(b'[' | b'{' | b','))).then_some(i);
            previous = Some(byte);
        }
    }
    result
}

impl Content {
    fn json(bytes: &[u8]) -> Result<Self, ApiError> {
        let cleaned;
        let raw: &RawValue = match serde_json::from_slice(bytes) {
            Ok(raw) => raw,
            Err(_) if bytes.contains(&b',') => {
                cleaned = without_trailing_commas(bytes);
                serde_json::from_slice(&cleaned).map_err(|e| errors::malformed_json(bytes, e))?
            }
            Err(error) => return Err(errors::malformed_json(bytes, error)),
        };
        let expected = "Dictionary<String, Any>";
        if raw.get() == "null" {
            return Err(errors::null("", expected));
        }
        if !raw.get().starts_with('{') {
            return Err(ApiError::bad(errors::wrong_type("", expected, actual(raw))));
        }
        serde_json::Deserializer::from_str(raw.get())
            .deserialize_map(Keyed)
            .map(Self::Json)
            .map_err(|e| errors::malformed_json(bytes, e))
    }

    fn form(bytes: &[u8]) -> Result<Self, ApiError> {
        let mut fields = HashMap::<String, Vec<String>>::new();
        for pair in bytes.split(|b| *b == b'&').filter(|p| p.contains(&b'=')) {
            let Some((name, value)) = form_urlencoded::parse(pair).next() else {
                continue;
            };
            let name = match name.strip_suffix("[]") {
                Some(field @ ("imageData" | "appleDictionaryNames")) => field,
                Some(_) => continue,
                None => &name,
            };
            if pair.iter().enumerate().any(|(i, &b)| {
                b == b'%'
                    && !pair
                        .get(i + 1..i + 3)
                        .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
            }) {
                return Err(errors::form_type(name, "String"));
            }
            fields
                .entry(name.to_string())
                .or_default()
                .push(value.into_owned());
        }
        Ok(Self::Form(fields))
    }

    pub(super) fn required(&self, field: &str) -> Result<String, ApiError> {
        match self {
            Self::Multipart(parts) => parts.text(field),
            Self::Json(values) => string(field, values.get(field).ok_or_else(|| errors::missing_field(field))?),
            Self::Form(values) => values.get(field).and_then(|v| v.last()).cloned().ok_or_else(|| {
                ApiError::bad(format!("No value found (expected type 'String') at path '{field}'. No String was found at '{field}'."))
            }),
        }
    }

    pub(super) fn optional(&self, field: &str) -> Result<Option<String>, ApiError> {
        match self {
            Self::Multipart(parts) => parts.optional(field),
            Self::Json(values) => values
                .get(field)
                .filter(|v| v.get() != "null")
                .map(|value| string(field, value))
                .transpose(),
            Self::Form(values) => Ok(values.get(field).and_then(|v| v.last()).cloned()),
        }
    }

    pub(super) fn image(&self) -> Result<Bytes, ApiError> {
        match self {
            Self::Multipart(parts) => parts.image(),
            Self::Json(_) => STANDARD
                .decode(self.required("imageData")?)
                .map(Bytes::from)
                .map_err(|_| {
                    ApiError::bad(
                        "Data corrupted at path 'imageData'. Encountered Data is not valid Base64.",
                    )
                }),
            Self::Form(values) => values
                .get("imageData")
                .into_iter()
                .flatten()
                .flat_map(|v| v.split(','))
                .enumerate()
                .map(|(i, v)| {
                    v.parse()
                        .map_err(|_| errors::form_type(&format!("imageData.{i}"), "UInt8"))
                })
                .collect::<Result<Vec<u8>, _>>()
                .map(Bytes::from),
        }
    }

    fn names(&self) -> Result<Option<Vec<String>>, ApiError> {
        let field = "appleDictionaryNames";
        match self {
            Self::Multipart(parts) => parts.names(),
            Self::Json(values) => {
                let Some(raw) = values.get(field).filter(|v| v.get() != "null") else {
                    return Ok(None);
                };
                let items: Vec<&RawValue> = serde_json::from_str(raw.get()).map_err(|_| {
                    ApiError::bad(errors::wrong_type(field, "Array<Any>", actual(raw)))
                })?;
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| string(&format!("{field}.Index {i}"), v))
                    .collect::<Result<Vec<_>, _>>()
                    .map(Some)
            }
            Self::Form(values) => Ok(values.get(field).cloned()),
        }
    }

    pub(super) fn translation(&self) -> Result<Translation, ApiError> {
        let text = self.required("text")?;
        let source_language = self.optional("sourceLanguage")?;
        let target_language = self.required("targetLanguage")?;
        let service_type = self.required("serviceType")?;
        let names = self.names()?;
        #[cfg(not(target_os = "macos"))]
        let _ = names;
        let query_type = match self {
            Self::Multipart(parts) => parts.query_flags()?,
            Self::Json(values) => values
                .get("queryType")
                .filter(|v| v.get() != "null")
                .map(|v| query_flags(v))
                .transpose()?
                .unwrap_or_default(),
            Self::Form(values) => values
                .get("queryType")
                .and_then(|v| v.last())
                .map(|v| {
                    v.parse()
                        .map_err(|_| errors::form_type("queryType", "UInt"))
                })
                .transpose()?
                .unwrap_or_default(),
        };
        Ok(Translation {
            text,
            source_language,
            target_language,
            service_type,
            query_type,
            #[cfg(target_os = "macos")]
            apple_dictionary_names: names,
        })
    }
}

// JSONDecoder accepts integral decimal/exponent forms for UInt.
fn query_flags(raw: &RawValue) -> Result<u64, ApiError> {
    let value = raw.get();
    if actual(raw) != "number" {
        return Err(ApiError::bad(errors::wrong_type(
            "queryType",
            "UInt",
            actual(raw),
        )));
    }
    if let Ok(flags) = value.parse::<u64>() {
        return Ok(flags);
    }
    if let Ok(number) = value.parse::<f64>()
        && (0.0..u64::MAX as f64).contains(&number)
        && number.fract() == 0.0
    {
        return Ok(number as u64);
    }
    Err(errors::unrepresentable_number(value))
}

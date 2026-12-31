//! MultipartKit's flat request fields and bracketed arrays. Multer parses
//! boundaries, headers and file parts. File names never become local paths.
use crate::ApiError;
use axum::{body::Bytes, http::StatusCode};
use futures_util::stream;
use multer::{Constraints, Multipart, SizeLimit};
use std::{collections::HashMap, convert::Infallible};

enum Value {
    Single(Bytes),
    Array(Vec<Bytes>),
    Object,
}

#[derive(Default)]
pub(super) struct Parts(HashMap<String, Value>);

fn syntax() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "syntax".into())
}

fn invalid_number(field: &str, kind: &str) -> ApiError {
    ApiError::bad(format!(
        "Data corrupted at path '{field}'. Could not convert value at \"{field}\" to type {kind} from multipart part."
    ))
}

fn not_array(field: &str, value: &Value) -> ApiError {
    let (kind, found) = match value {
        Value::Single(_) => ("MultipartPart", "single value"),
        _ => ("OrderedDictionary<String, MultipartFormData>", "dictionary"),
    };
    ApiError::bad(format!(
        "Value was not of type '{kind}' at path '{field}'. Expected array but encountered {found}."
    ))
}

impl Parts {
    pub(super) async fn parse(mime: &str, bytes: Bytes) -> Result<Self, ApiError> {
        let boundary = multer::parse_boundary(mime)
            .ok()
            .filter(|b| !b.is_empty())
            .ok_or_else(|| {
                ApiError(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "Unsupported Media Type".into(),
                )
            })?;
        // MultipartKit reports a bare LF after the opening boundary as
        // invalid syntax. Multer groups it with an incomplete body instead.
        if bytes
            .strip_prefix(b"--")
            .and_then(|b| b.strip_prefix(boundary.as_bytes()))
            .is_some_and(|tail| tail.starts_with(b"\n"))
        {
            return Err(syntax());
        }
        // Axum's Bytes extractor has already enforced the route's body limit.
        // Bound the parser by the same received length, including MIME overhead.
        let length = bytes.len() as u64;
        let limits = SizeLimit::new().whole_stream(length).per_field(length);
        let input = stream::once(async move { Ok::<_, Infallible>(bytes) });
        let mut decoder =
            Multipart::with_constraints(input, boundary, Constraints::new().size_limit(limits));
        let mut parts = Self::default();
        let mut started = false;
        loop {
            let field = match decoder.next_field().await {
                Ok(Some(field)) => field,
                Ok(None) if !started => return Err(syntax()),
                // Vapor decodes only complete parts if the input ends before
                // a boundary. A missing required field then gets a keyed error.
                Ok(None)
                | Err(multer::Error::IncompleteStream | multer::Error::IncompleteHeaders) => break,
                Err(_) => return Err(syntax()),
            };
            started = true;
            let name = field.name().unwrap_or_default().to_owned();
            let value = match field.bytes().await {
                Ok(data) => data,
                Err(multer::Error::IncompleteFieldData { .. }) => break,
                Err(_) => return Err(syntax()),
            };
            parts.insert(&name, value);
        }
        Ok(parts)
    }

    fn insert(&mut self, name: &str, value: Bytes) {
        let (key, index) = match name.split_once('[') {
            Some((key, index)) => (key, Some(index.trim_end_matches(']'))),
            None => (name, None),
        };
        if !matches!(
            key,
            "text"
                | "sourceLanguage"
                | "targetLanguage"
                | "serviceType"
                | "queryType"
                | "appleDictionaryNames"
                | "imageData"
        ) {
            return;
        }
        let Some(index) = index else {
            self.0.insert(key.to_owned(), Value::Single(value));
            return;
        };
        let slot = self.0.entry(key.to_owned()).or_insert(Value::Object);
        let count = match slot {
            Value::Array(items) => items.len(),
            _ => 0,
        };
        let i = if index.is_empty() {
            count
        } else if let Ok(i) = index.parse::<usize>() {
            i
        } else {
            *slot = Value::Object;
            return;
        };
        // An explicit index can replace or append, never allocate a sparse array.
        if i > count {
            return;
        }
        match slot {
            Value::Array(items) if i == count => items.push(value),
            Value::Array(items) => items[i] = value,
            _ => *slot = Value::Array(vec![value]),
        }
    }

    fn required(&self, key: &str) -> Result<&Value, ApiError> {
        self.0.get(key).ok_or_else(|| {
            ApiError::bad(format!(
                "No such key '{key}' at path ''. No value associated with key \"{key}\"."
            ))
        })
    }

    pub(super) fn text(&self, key: &str) -> Result<String, ApiError> {
        match self.required(key)? {
            Value::Single(bytes) => Ok(String::from_utf8_lossy(bytes).into_owned()),
            _ => Err(ApiError::bad(format!(
                "Data corrupted at path '{key}'. Decoding caught in recursion loop."
            ))),
        }
    }

    pub(super) fn optional(&self, key: &str) -> Result<Option<String>, ApiError> {
        self.0.contains_key(key).then(|| self.text(key)).transpose()
    }

    pub(super) fn query_flags(&self) -> Result<u64, ApiError> {
        self.optional("queryType")?
            .map(|s| s.parse().map_err(|_| invalid_number("queryType", "UInt")))
            .transpose()
            .map(Option::unwrap_or_default)
    }

    pub(super) fn image(&self) -> Result<Bytes, ApiError> {
        match self.required("imageData")? {
            Value::Single(bytes) => Ok(bytes.clone()),
            Value::Array(items) => items
                .iter()
                .enumerate()
                .map(|(i, bytes)| {
                    String::from_utf8_lossy(bytes)
                        .parse()
                        .map_err(|_| invalid_number(&format!("imageData.{i}"), "UInt8"))
                })
                .collect::<Result<Vec<u8>, _>>()
                .map(Bytes::from),
            value => Err(not_array("imageData", value)),
        }
    }

    pub(super) fn names(&self) -> Result<Option<Vec<String>>, ApiError> {
        let key = "appleDictionaryNames";
        match self.0.get(key) {
            None => Ok(None),
            Some(Value::Array(items)) => Ok(Some(
                items
                    .iter()
                    .map(|s| String::from_utf8_lossy(s).into_owned())
                    .collect(),
            )),
            Some(value) => Err(not_array(key, value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Content;
    use axum::{body::Body, extract::FromRequest, http::Request};

    async fn request(mime: &str, data: impl Into<Body>) -> Result<Content, ApiError> {
        let request = Request::post("/ocr")
            .header("content-type", mime)
            .body(data.into())
            .unwrap();
        Content::from_request(request, &()).await
    }

    #[tokio::test]
    async fn binary_content_is_preserved_and_filenames_are_ignored() {
        let binary = b"\x89PNG\r\n\x1a\n\xff\0\xfe";
        let body = [
            &b"--X\r\nContent-Disposition: form-data; name=\"imageData\"; filename=\"not-a-path.png\"\r\nContent-Type: image/png\r\n\r\n"[..],
            &binary[..],
            b"\r\n--X\r\nContent-Disposition: form-data; name=\"sourceLanguage\"\r\n\r\nen\r\n--X--\r\n",
        ].concat();
        let Ok(parts) = request("multipart/form-data; boundary=\"X\"", body).await else {
            panic!("multipart request rejected");
        };
        assert_eq!(parts.image().ok().as_deref(), Some(binary.as_slice()));
        assert_eq!(parts.required("sourceLanguage").ok().as_deref(), Some("en"));
    }

    #[tokio::test]
    async fn missing_boundary_and_oversized_request_are_rejected() {
        for mime in [
            "multipart/form-data",
            "multipart/form-data; boundary=",
            "multipart/form-data; boundary=\"\"",
        ] {
            let result = request(mime, "data").await;
            assert!(matches!(
                result,
                Err(ApiError(StatusCode::UNSUPPORTED_MEDIA_TYPE, _))
            ));
        }
        // No route override is applied to this extractor. Axum's default
        // request limit must still constrain multipart requests.
        let result = request(
            "multipart/form-data; boundary=X",
            vec![0; 2 * 1024 * 1024 + 1],
        )
        .await;
        assert!(matches!(
            result,
            Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, _))
        ));
    }
}

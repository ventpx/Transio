//! Observe the UTF-8 output of the verification logger without writing to the
//! application's own stderr during the Swift comparison.
#![forbid(unsafe_code)]
use std::io::Write;

pub fn log_error(messages: Vec<String>) -> Result<Vec<i64>, String> {
    let mut sink = Vec::new();
    for message in messages {
        writeln!(&mut sink, "{message}").map_err(|e| e.to_string())?;
    }
    Ok(sink.into_iter().map(i64::from).collect())
}

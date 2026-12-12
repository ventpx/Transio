//! The MMLog facade dispatches severity and source location to the logger.
//! Debug captures verbose messages synchronously. Assertions are always synchronous.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Verbose,
    Info,
    Warn,
    Error,
    Assertion(bool),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Event<'a> {
    pub severity: &'static str,
    pub message: &'a str,
    pub asynchronous: bool,
    pub level: &'static str,
    pub file: &'a str,
    pub function: &'a str,
    pub line: u32,
}

pub fn dispatch<'a>(
    kind: Kind,
    debug: bool,
    message: &'a str,
    file: &'a str,
    function: &'a str,
    line: u32,
) -> Option<Event<'a>> {
    let severity = match kind {
        Kind::Verbose => "verbose",
        Kind::Info => "info",
        Kind::Warn => "warn",
        Kind::Error | Kind::Assertion(false) => "error",
        Kind::Assertion(true) => return None,
    };
    let synchronous = debug || matches!(kind, Kind::Assertion(_));
    Some(Event {
        severity,
        message,
        asynchronous: !synchronous,
        level: if synchronous { "all" } else { "info" },
        file,
        function,
        line,
    })
}

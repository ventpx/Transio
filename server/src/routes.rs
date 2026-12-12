//! Registration is independent of the transport so the live Axum server and
//! the route inventory use the same method, path and handler assignments.
pub(super) enum Method {
    Get,
    Post,
}

pub(super) enum Endpoint {
    Greeting,
    Translate,
    StreamTranslate,
    Ocr,
    Detect,
    SelectedText,
}

type Route = (Method, &'static str, Endpoint);

pub(super) fn routes() -> [Route; 6] {
    use Endpoint::*;
    use Method::*;

    [
        (Get, "/", Greeting),
        (Post, "/translate", Translate),
        (Post, "/streamTranslate", StreamTranslate),
        (Post, "/ocr", Ocr),
        (Post, "/detect", Detect),
        (Get, "/selectedText", SelectedText),
    ]
}

pub(super) fn configure<R>(router: R, register: impl FnMut(R, Route) -> R) -> R {
    routes().into_iter().fold(router, register)
}

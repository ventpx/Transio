//! AppleScriptTask's text template. Runtime callers always pass the fixed,
//! bundled shortcut name and percent-encoded data, never a user-supplied script.
pub(crate) fn apple_script(shortcut_name: &str, input_text: &str) -> String {
    let escaped = input_text.replace('"', "\\\"");
    format!(
        "tell application \"Shortcuts Events\"\n    run the shortcut named \"{shortcut_name}\" with input \"{escaped}\"\nend tell"
    )
}

pub(crate) const NAME: &str = "Easydict-Translate-V1.2.0";

pub(crate) fn query(from: &str, text: &str, to: &str) -> String {
    use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
    // Alamofire URLEncoding's RFC 3986 component set, including slash and '?'.
    const ENCODE: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~')
        .remove(b'/')
        .remove(b'?');
    let encode = |s: &str| utf8_percent_encode(s, ENCODE).to_string();
    format!(
        "from={}&text={}&to={}",
        encode(from),
        encode(text),
        encode(to)
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn raw_data_cannot_terminate_the_shortcut_parameter() {
        let query = super::query("en_US", "a\"\\\n&+?#%/中", "zh_CN");
        assert_eq!(
            query,
            "from=en_US&text=a%22%5C%0A%26%2B?%23%25/%E4%B8%AD&to=zh_CN"
        );
        let source = super::apple_script(super::NAME, &query);
        assert_eq!(source.lines().count(), 3);
        assert_eq!(source.matches('"').count(), 6);
    }
}

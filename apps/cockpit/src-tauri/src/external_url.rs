//! Validation for URLs the Cockpit hands to the operating system's default browser.

use url::Url;

/// Accepts only `http` and `https` URLs and returns the normalized form.
///
/// The returned string is passed verbatim to the opener plugin, never through a shell,
/// so metacharacters such as `&` stay part of the URL.
pub fn validate_external_url(raw: &str) -> Result<String, String> {
    let parsed = Url::parse(raw.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed.as_str().to_string()),
        _ => Err("only http:// or https:// URLs can be opened externally".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::validate_external_url;

    #[test]
    fn keeps_shell_metacharacters_inside_the_url() {
        assert_eq!(
            validate_external_url("https://example.com/?a=1&calc"),
            Ok("https://example.com/?a=1&calc".to_string())
        );
    }

    #[test]
    fn trims_and_normalizes() {
        assert_eq!(
            validate_external_url(" http://x.test "),
            Ok("http://x.test/".to_string())
        );
    }

    #[test]
    fn rejects_non_http_schemes_and_junk() {
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "calc.exe", ""] {
            assert!(validate_external_url(bad).is_err(), "{bad} should be rejected");
        }
    }
}

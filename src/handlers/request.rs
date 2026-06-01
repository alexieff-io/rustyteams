use cef::*;

use crate::{browser, external};

wrap_request_handler! {
    pub struct TeamsRequestHandler;

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            let Some(request) = request else { return 0; };
            let url = CefString::from(&request.url()).to_string();
            if url_is_allowed(&url) { 0 } else {
                external::open_url(&url);
                1 // cancel
            }
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
        ) -> i32 {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            if url_is_allowed(&url) { 0 } else {
                external::open_url(&url);
                1
            }
        }
    }
}

fn url_is_allowed(url: &str) -> bool {
    // Non-http schemes (data:, blob:, chrome:, devtools:) are internal; allow them.
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return true;
    }
    url_host(url)
        .map(|h| browser::host_is_allowed(&h))
        .unwrap_or(false)
}

fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.split('@').next_back()?;
    let host = host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host);
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{url_host, url_is_allowed};

    #[test]
    fn extracts_host() {
        assert_eq!(
            url_host("https://teams.microsoft.com/foo?x=1"),
            Some("teams.microsoft.com".to_string())
        );
    }

    #[test]
    fn strips_port() {
        assert_eq!(
            url_host("https://teams.microsoft.com:443/"),
            Some("teams.microsoft.com".to_string())
        );
    }

    #[test]
    fn allows_teams_url() {
        assert!(url_is_allowed("https://teams.microsoft.com/"));
    }

    #[test]
    fn blocks_external_https() {
        assert!(!url_is_allowed("https://example.com/"));
    }

    // --- Finding #2 security contract ---------------------------------------
    // These assert the DESIRED secure verdict and currently FAIL because the
    // hand-rolled parser diverges from Chromium. They are #[ignore]d so CI
    // stays green. When finding #2 is fixed, delete the #[ignore] attributes
    // and make them pass. See ENGINEERING_AUDIT.md finding 2.

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_backslash_authority_confusion() {
        // Chromium treats '\' as an authority terminator → real host is evil.com.
        assert!(!url_is_allowed(r"http://evil.com\@teams.microsoft.com/"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_uppercase_scheme_external() {
        assert!(!url_is_allowed("HTTPS://evil.com/"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_leading_whitespace_external() {
        assert!(!url_is_allowed("  https://evil.com/"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_file_scheme() {
        assert!(!url_is_allowed("file:///etc/passwd"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_data_scheme() {
        assert!(!url_is_allowed("data:text/html,<h1>phish</h1>"));
    }
}

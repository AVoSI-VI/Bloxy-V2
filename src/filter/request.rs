use adblock::request::Request;

/// Builds an adblock request, retrying with an empty source when the Referer
/// cannot be parsed. That matches adblock 0.13: the request is still filtered
/// and judged third-party.
pub(super) fn make_request(
    url: &str,
    source_url: &str,
    request_type: &str,
    method: &str,
) -> Option<Request> {
    match Request::new(url, source_url, request_type, method) {
        Ok(request) => Some(request),
        Err(adblock::request::RequestError::SourceHostnameParseError) => {
            Request::new(url, "", request_type, method).ok()
        }
        Err(_) => None,
    }
}

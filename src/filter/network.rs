use super::request::make_request;
use super::{Decision, FilterEngine};

impl FilterEngine {
    /// `source_url` is the page the request originated from, used for
    /// first/third-party and domain-scoped rules. Pass the request URL itself
    /// for top-level navigations.
    pub fn check(&self, url: &str, source_url: &str, request_type: &str, method: &str) -> Decision {
        let Some(request) = make_request(url, source_url, request_type, method) else {
            // An unparseable request URL is not something the filter lists can
            // express an opinion about.
            return Decision::Allow;
        };

        let result = self.engine.check_network_request(&request);

        if result.should_block() {
            let rule = result
                .filter
                .as_ref()
                .and_then(|info| info.raw_line.clone())
                .unwrap_or_else(|| String::from("network filter"));
            if let Some(redirect) = result.redirect.as_deref() {
                if let Some((content_type, body)) = decode_data_url(redirect) {
                    let name = self.replacement_name(&body, &rule);
                    return Decision::Redirect {
                        rule,
                        name,
                        content_type,
                        body,
                    };
                }
            }
            return Decision::Block { rule };
        }

        match result.rewritten_url {
            Some(rewritten) if rewritten != url => Decision::Rewrite { url: rewritten },
            _ => Decision::Allow,
        }
    }

    /// Extra `Content-Security-Policy` directives for a document or sub-frame.
    /// Other request types return `None`.
    pub fn csp_directives(
        &self,
        url: &str,
        source_url: &str,
        request_type: &str,
        method: &str,
    ) -> Option<String> {
        if request_type != "document" && request_type != "sub_frame" {
            return None;
        }
        let request = make_request(url, source_url, request_type, method)?;
        self.engine.get_csp_directives(&request)
    }

    fn replacement_name(&self, body: &[u8], rule: &str) -> String {
        if let Some(name) = name_from_rule(rule) {
            return name;
        }
        self.redirect_names
            .get(body)
            .cloned()
            .unwrap_or_else(|| String::from("redirect"))
    }
}

fn decode_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let mut parts = meta.split(';');
    let mime = parts
        .next()
        .filter(|value| !value.is_empty())
        .unwrap_or("text/plain");
    if !parts.any(|part| part.eq_ignore_ascii_case("base64")) {
        return None;
    }
    use base64::Engine;
    let body = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    Some((mime.to_string(), body))
}

fn name_from_rule(rule: &str) -> Option<String> {
    let options = rule.split_once('$')?.1;
    for option in options.split(',') {
        let Some(value) = option
            .strip_prefix("redirect-rule=")
            .or_else(|| option.strip_prefix("redirect="))
        else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        let name = match value.rsplit_once(':') {
            Some((resource, priority)) if priority.parse::<i32>().is_ok() => resource,
            _ => value,
        };
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

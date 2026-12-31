/// Maps an HTTP request to the resource type vocabulary the filter lists use.
///
/// `Sec-Fetch-Dest` is authoritative when present (all current browsers send
/// it); otherwise this falls back to `Accept` and the URL's file extension.
pub fn request_type_for(
    sec_fetch_dest: Option<&str>,
    accept: Option<&str>,
    is_websocket: bool,
    path: &str,
) -> &'static str {
    if is_websocket {
        return "websocket";
    }

    if let Some(dest) = sec_fetch_dest {
        let mapped = match dest {
            "document" => "document",
            "iframe" | "frame" => "sub_frame",
            "image" => "image",
            "script" | "serviceworker" | "sharedworker" | "worker" => "script",
            "style" => "stylesheet",
            "font" => "font",
            "audio" | "video" | "track" | "audioworklet" | "paintworklet" => "media",
            "object" | "embed" => "object",
            "manifest" | "report" => "other",
            "empty" => "xmlhttprequest",
            _ => "",
        };
        if !mapped.is_empty() {
            return mapped;
        }
    }

    if let Some(accept) = accept {
        if accept.starts_with("text/html") || accept.contains("application/xhtml+xml") {
            return "document";
        }
        if accept.starts_with("text/css") {
            return "stylesheet";
        }
        if accept.starts_with("image/") {
            return "image";
        }
        if accept.starts_with("font/") || accept.contains("font/woff") {
            return "font";
        }
        if accept.starts_with("audio/") || accept.starts_with("video/") {
            return "media";
        }
    }

    let extension = path
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .and_then(|segment| segment.rsplit_once('.'))
        .map(|(_, ext)| ext)
        .unwrap_or("");

    match extension.to_ascii_lowercase().as_str() {
        "js" | "mjs" => "script",
        "css" => "stylesheet",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "avif" | "bmp" => "image",
        "woff" | "woff2" | "ttf" | "otf" | "eot" => "font",
        "mp4" | "webm" | "mp3" | "ogg" | "m4a" | "m4s" | "ts" | "m3u8" => "media",
        "html" | "htm" => "document",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_type_prefers_sec_fetch_dest() {
        assert_eq!(
            request_type_for(Some("image"), Some("text/html"), false, "/a.js"),
            "image"
        );
        assert_eq!(
            request_type_for(None, Some("text/html,application/xhtml+xml"), false, "/"),
            "document"
        );
        assert_eq!(request_type_for(None, None, false, "/app.js"), "script");
        assert_eq!(
            request_type_for(None, None, false, "/style.css?v=2"),
            "stylesheet"
        );
        assert_eq!(request_type_for(None, None, true, "/socket"), "websocket");
        assert_eq!(request_type_for(None, None, false, "/api/data"), "other");
    }
}

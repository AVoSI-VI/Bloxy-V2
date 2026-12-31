//! Static files served by the admin interface.

use axum::http::header;
use axum::response::{IntoResponse, Response};

const INDEX_HTML: &str = include_str!("assets/index.html");
const APP_JS: &str = include_str!("assets/app.js");
const PANELS_JS: &str = include_str!("assets/panels.js");
const AUTH_JS: &str = include_str!("assets/auth.js");
const STYLE_CSS: &str = include_str!("assets/style.css");

struct Asset {
    path: &'static str,
    content_type: &'static str,
    body: &'static str,
}

const ASSETS: &[Asset] = &[
    Asset {
        path: "/",
        content_type: "text/html; charset=utf-8",
        body: INDEX_HTML,
    },
    Asset {
        path: "/app.js",
        content_type: "application/javascript; charset=utf-8",
        body: APP_JS,
    },
    Asset {
        path: "/panels.js",
        content_type: "application/javascript; charset=utf-8",
        body: PANELS_JS,
    },
    Asset {
        path: "/auth.js",
        content_type: "application/javascript; charset=utf-8",
        body: AUTH_JS,
    },
    Asset {
        path: "/style.css",
        content_type: "text/css; charset=utf-8",
        body: STYLE_CSS,
    },
];

pub(super) fn routes() -> axum::Router<std::sync::Arc<crate::state::AppState>> {
    let mut router = axum::Router::new();
    for asset in ASSETS {
        let content_type = asset.content_type;
        let body = asset.body;
        router = router.route(
            asset.path,
            axum::routing::get(move || async move { serve(content_type, body) }),
        );
    }
    router
}

fn serve(content_type: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type)], body).into_response()
}

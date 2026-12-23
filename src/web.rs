//! HTTP: a handful of JSON endpoints, one event stream and the page itself.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use tokio_stream::{Stream, StreamExt, wrappers::WatchStream};

use crate::engine::{Game, Refusal};

type Shared = State<Arc<Game>>;

macro_rules! asset {
    ($kind:literal, $path:literal) => {
        get(|| async {
            let headers = [
                (header::CONTENT_TYPE, $kind),
                (header::CACHE_CONTROL, "no-cache"),
            ];
            (headers, include_bytes!(concat!("../", $path)).as_slice())
        })
    };
}

pub fn router(game: Arc<Game>) -> Router {
    Router::new()
        .route("/", asset!("text/html; charset=utf-8", "web/index.html"))
        .route(
            "/style.css",
            asset!("text/css; charset=utf-8", "web/style.css"),
        )
        .route(
            "/app.js",
            asset!("text/javascript; charset=utf-8", "web/app.js"),
        )
        .route(
            "/fire.js",
            asset!("text/javascript; charset=utf-8", "web/fire.js"),
        )
        .route("/icon.svg", asset!("image/svg+xml", "web/icon.svg"))
        .route(
            "/google-sans.woff2",
            asset!("font/woff2", "web/fonts/google-sans.woff2"),
        )
        .route(
            "/record.json",
            asset!("application/json", "results/challenge-1000.json"),
        )
        .route("/og.png", asset!("image/png", "web/og.png"))
        .route("/fire.webp", asset!("image/webp", "web/fire.webp"))
        .route("/api/events", get(events))
        .route("/api/me", get(me))
        .route("/api/join", post(join))
        .route("/api/send", post(send))
        .route("/api/run", post(run))
        .layer(DefaultBodyLimit::max(4 * 1024))
        .with_state(game)
}

fn token(headers: &HeaderMap) -> &str {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default()
}

fn answer(result: Result<serde_json::Value, Refusal>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response(),
    }
}

async fn events(State(game): Shared) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = WatchStream::new(game.updates()).map(|view| Ok(Event::default().data(view)));
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

async fn me(State(game): Shared, headers: HeaderMap) -> Response {
    match game.me(token(&headers)) {
        Some(me) => Json(me).into_response(),
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

#[derive(Deserialize)]
struct Join {
    handle: String,
}

async fn join(State(game): Shared, Json(body): Json<Join>) -> Response {
    answer(
        game.join(&body.handle)
            .map(|token| json!({ "token": token })),
    )
}

#[derive(Deserialize)]
struct Send {
    to: String,
    amount: u64,
    #[serde(default)]
    message: String,
}

async fn send(State(game): Shared, headers: HeaderMap, Json(body): Json<Send>) -> Response {
    let sent = game.send(token(&headers), &body.to, body.amount, &body.message);
    answer(sent.map(|()| json!({})))
}

#[derive(Deserialize)]
struct Run {
    count: usize,
}

async fn run(State(game): Shared, Json(body): Json<Run>) -> Response {
    answer(game.run(body.count).map(|()| json!({})))
}

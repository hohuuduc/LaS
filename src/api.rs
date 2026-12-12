use std::{convert::Infallible, time::Duration};

use axum::{
    Json, Router,
    extract::{Path, Request, State as AppState},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{
        Html, IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;
use uuid::Uuid;

use crate::{
    assistant::{self, Draft},
    audio::AudioSource,
    library::Library,
    recording::{Failure, Health, Notice, Payload, Phase, State},
    settings::{AssistantProfileDraft, Settings, UiLanguage, UiTheme},
};

pub fn router(state: State, library: Library, settings: Settings, port: u16) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/app.js", get(app_js))
        .route("/vendor/markdown-it.umd.min.js", get(markdown_it_js))
        .route("/styles.css", get(styles))
        .route("/las-logo.png", get(logo))
        .route("/healthz", get(health))
        .route("/v1/sessions", post(start))
        .route("/v1/sessions/active", get(active))
        .route("/v1/sessions/{id}/capture-state", put(capture_state))
        .route(
            "/v1/sessions/{id}/archive-on-finish",
            put(archive_on_finish),
        )
        .route("/v1/sessions/{id}/events", get(events))
        .route("/v1/sessions/{id}/stop", post(stop))
        .route("/v1/sessions/{id}/result", get(result))
        .with_state(state)
        .merge(crate::library_api::router(library))
        .merge(
            Router::new()
                .route("/v1/settings", get(get_settings))
                .route("/v1/settings/ui-language", put(set_ui_language))
                .route("/v1/settings/ui-theme", put(set_ui_theme))
                .route("/v1/settings/assistant", put(set_assistant))
                .route(
                    "/v1/settings/assistant/profiles/{id}",
                    put(save_assistant_profile),
                )
                .route("/v1/settings/assistant/test", post(test_assistant))
                .route("/v1/settings/assistant/ollama/models", get(ollama_models))
                .route("/v1/assistant/analyze", post(analyze))
                .with_state(settings),
        )
        .layer(middleware::from_fn(
            move |request: Request, next: Next| async move {
                let local_host = format!("127.0.0.1:{port}");
                let named_host = format!("localhost:{port}");
                let headers = request.headers();
                let host = headers
                    .get(header::HOST)
                    .and_then(|value| value.to_str().ok());
                // A website hosted elsewhere must not be able to trigger loopback capture.
                let valid_host = host.is_some_and(|host| host == local_host || host == named_host);
                let valid_origin = headers.get(header::ORIGIN).is_none_or(|value| {
                    host.is_some_and(|host| value.as_bytes() == format!("http://{host}").as_bytes())
                });
                if valid_host && valid_origin {
                    next.run(request).await
                } else {
                    error(
                        StatusCode::FORBIDDEN,
                        Failure::new("local_origin_required", "Use a local API client"),
                    )
                }
            },
        ))
}

#[derive(Deserialize)]
struct SetUiLanguage {
    ui_language: String,
}

async fn get_settings(AppState(settings): AppState<Settings>) -> Response {
    settings_response(move || settings.public()).await
}

async fn set_ui_language(
    AppState(settings): AppState<Settings>,
    Json(request): Json<SetUiLanguage>,
) -> Response {
    let Some(language) = UiLanguage::parse(&request.ui_language) else {
        return error(
            StatusCode::BAD_REQUEST,
            Failure::new("unsupported_ui_language", "UI language must be vi or en"),
        );
    };
    settings_response(move || {
        settings
            .set_ui_language(language)
            .map(|value| json!({"ui_language": value}))
    })
    .await
}

#[derive(Deserialize)]
struct SetUiTheme {
    ui_theme: String,
}

async fn set_ui_theme(
    AppState(settings): AppState<Settings>,
    Json(request): Json<SetUiTheme>,
) -> Response {
    let Some(theme) = UiTheme::parse(&request.ui_theme) else {
        return error(
            StatusCode::BAD_REQUEST,
            Failure::new(
                "unsupported_ui_theme",
                "UI theme must be light, dark or system",
            ),
        );
    };
    settings_response(move || {
        settings
            .set_ui_theme(theme)
            .map(|value| json!({"ui_theme": value}))
    })
    .await
}

async fn set_assistant(
    AppState(settings): AppState<Settings>,
    Json(request): Json<Draft>,
) -> Response {
    let draft = match request.normalized() {
        Ok(draft) => draft,
        Err((status, failure)) => return error(status, failure),
    };
    let protected = match draft.protect_key() {
        Ok(key) => key,
        Err((status, failure)) => return error(status, failure),
    };
    settings_response(move || {
        settings
            .set_assistant(draft.settings, protected)
            .map(|value| json!({"assistant": value}))
    })
    .await
}

async fn test_assistant(
    AppState(settings): AppState<Settings>,
    Json(request): Json<Draft>,
) -> Response {
    let draft = match request.normalized() {
        Ok(draft) => draft,
        Err((status, failure)) => return error(status, failure),
    };
    assistant_response(move || {
        let saved = settings.assistant().map_err(|_| settings_error())?;
        assistant::test_connection(draft, saved)?;
        Ok(json!({"ok": true}))
    })
    .await
}

async fn save_assistant_profile(
    AppState(settings): AppState<Settings>,
    Path(id): Path<Uuid>,
    Json(request): Json<AssistantProfileDraft>,
) -> Response {
    let Some(profile) = request.normalized() else {
        return error(
            StatusCode::BAD_REQUEST,
            Failure::new(
                "assistant_profile_invalid",
                "Enter a valid assistant name and introduction.",
            ),
        );
    };
    settings_response(move || {
        settings
            .save_assistant_profile(id, profile)
            .map(|profiles| json!({"assistant_profiles": profiles}))
    })
    .await
}

async fn ollama_models() -> Response {
    assistant_response(|| assistant::ollama_models().map(|models| json!({"models": models}))).await
}

#[derive(Deserialize)]
struct Analyze {
    transcript: String,
    assistant_id: Option<Uuid>,
}

async fn analyze(AppState(settings): AppState<Settings>, Json(request): Json<Analyze>) -> Response {
    assistant_response(move || {
        let saved = settings
            .assistant_for_analysis(request.assistant_id)
            .map_err(|_| settings_error())?
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    Failure::new(
                        "assistant_profile_not_found",
                        "This assistant is no longer available.",
                    ),
                )
            })?;
        assistant::analyze(saved, &request.transcript).map(|text| json!({"text": text}))
    })
    .await
}

fn settings_error() -> assistant::Error {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Failure::new("settings_storage_error", "Could not access settings"),
    )
}

async fn assistant_response(
    operation: impl FnOnce() -> Result<Value, assistant::Error> + Send + 'static,
) -> Response {
    match tokio::task::spawn_blocking(operation).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err((status, failure))) => error(status, failure),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            Failure::new(
                "assistant_worker_error",
                "Could not complete the assistant request",
            ),
        ),
    }
}

async fn settings_response(
    operation: impl FnOnce() -> anyhow::Result<Value> + Send + 'static,
) -> Response {
    match tokio::task::spawn_blocking(operation).await {
        Ok(Ok(value)) => return Json(value).into_response(),
        Ok(Err(error)) => eprintln!("Settings: {error:#}"),
        Err(error) => eprintln!("Settings worker: {error}"),
    }
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        Failure::new("settings_storage_error", "Could not access settings"),
    )
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../ui/index.html"))
}

async fn app_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../ui/app.js"),
    )
}

async fn markdown_it_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../ui/vendor/markdown-it.umd.min.js"),
    )
}

async fn styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../ui/styles.css"),
    )
}

async fn logo() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/png")],
        include_bytes!("../assets/las-logo.png").as_slice(),
    )
}

async fn active(AppState(state): AppState<State>) -> Response {
    match state.active() {
        Some(status) => Json(status).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CaptureState {
    Recording,
    Paused,
}

#[derive(Deserialize)]
struct SetCaptureState {
    state: CaptureState,
}

async fn capture_state(
    AppState(state): AppState<State>,
    Path(id): Path<Uuid>,
    Json(request): Json<SetCaptureState>,
) -> Response {
    let Some(session) = state.session(id) else {
        return session_missing();
    };
    match session
        .set_capture_state(matches!(request.state, CaptureState::Paused))
        .await
    {
        Ok(status) => Json(status).into_response(),
        Err(failure) => error(StatusCode::CONFLICT, failure),
    }
}

#[derive(Deserialize)]
struct SetArchiveOnFinish {
    enabled: bool,
}

async fn archive_on_finish(
    AppState(state): AppState<State>,
    Path(id): Path<Uuid>,
    Json(request): Json<SetArchiveOnFinish>,
) -> Response {
    let Some(session) = state.session(id) else {
        return session_missing();
    };
    match session.set_archive_on_finish(request.enabled) {
        Ok(status) => Json(status).into_response(),
        Err(failure) => error(StatusCode::CONFLICT, failure),
    }
}

async fn health(AppState(state): AppState<State>) -> Response {
    let health = state.health();
    let status = if matches!(health, Health::Ready { .. }) {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(health)).into_response()
}

#[derive(Deserialize)]
struct Start {
    language: Option<String>,
    audio_source: Option<String>,
    #[serde(default)]
    keep_for_review: bool,
}

async fn start(AppState(state): AppState<State>, Json(request): Json<Start>) -> Response {
    let language = request.language.unwrap_or_else(|| "vi-VN".into());
    let supported = [
        "en-US", "en-GB", "es-US", "es-ES", "fr-FR", "fr-CA", "it-IT", "pt-BR", "pt-PT", "nl-NL",
        "de-DE", "tr-TR", "ru-RU", "ar-AR", "hi-IN", "ja-JP", "ko-KR", "vi-VN", "uk-UA", "pl-PL",
        "sv-SE", "cs-CZ", "nb-NO", "da-DK", "bg-BG", "fi-FI", "hr-HR", "sk-SK", "zh-CN", "hu-HU",
        "ro-RO", "et-EE",
    ];
    if !supported.contains(&language.as_str()) {
        return error(
            StatusCode::BAD_REQUEST,
            Failure::new(
                "unsupported_language",
                format!("Unsupported locale: {language}"),
            ),
        );
    }
    let audio_source = match request.audio_source.as_deref() {
        None | Some("system_audio") => AudioSource::SystemAudio,
        Some("microphone") => AudioSource::Microphone,
        Some("both") => AudioSource::Both,
        Some(source) => {
            return error(
                StatusCode::BAD_REQUEST,
                Failure::new(
                    "unsupported_audio_source",
                    format!("Unsupported audio source: {source}"),
                ),
            );
        }
    };
    match state
        .start(language, request.keep_for_review, audio_source)
        .await
    {
        Ok(session) => (StatusCode::CREATED, Json(session.capture_status())).into_response(),
        Err(failure) => {
            let status = match failure.code {
                "session_in_progress" => StatusCode::CONFLICT,
                "not_ready" => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            error(status, failure)
        }
    }
}

async fn stop(AppState(state): AppState<State>, Path(id): Path<Uuid>) -> Response {
    let Some(session) = state.session(id) else {
        return session_missing();
    };
    let phase = session.stop();
    let status = if phase.terminal() {
        StatusCode::OK
    } else {
        StatusCode::ACCEPTED
    };
    (status, Json(json!({ "id": id, "state": phase }))).into_response()
}

async fn result(AppState(state): AppState<State>, Path(id): Path<Uuid>) -> Response {
    let Some(session) = state.session(id) else {
        return session_missing();
    };
    let (phase, payload) = session.result();
    match payload {
        Some(Payload::Final(result)) => Json(result).into_response(),
        Some(Payload::Error(failure)) => error(StatusCode::INTERNAL_SERVER_ERROR, failure),
        _ => (
            StatusCode::ACCEPTED,
            Json(json!({ "id": id, "state": phase })),
        )
            .into_response(),
    }
}

async fn events(AppState(state): AppState<State>, Path(id): Path<Uuid>) -> Response {
    let Some(session) = state.session(id) else {
        return session_missing();
    };
    let mut incoming = session.subscribe();
    let stream = async_stream::stream! {
        let mut sent = 0;
        let mut pending = session.snapshot();
        loop {
            for notice in pending.drain(..) {
                if notice.seq <= sent { continue; }
                let terminal = notice.payload.terminal();
                sent = notice.seq;
                yield Ok::<_, Infallible>(wire_event(notice));
                if terminal { return; }
            }
            match incoming.recv().await {
                Ok(notice) => pending.push(notice),
                Err(RecvError::Lagged(_)) => pending = session.snapshot(),
                Err(RecvError::Closed) => return,
            }
        }
    };
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(10)))
        .into_response()
}

fn wire_event(notice: Notice) -> Event {
    let (name, data): (&str, Value) = match notice.payload {
        Payload::Partial(live) => ("partial", json!(live)),
        Payload::Utterance(live) => ("utterance", json!(live)),
        Payload::CaptureStatus(status) => ("capture_status", json!(status)),
        Payload::ArchiveError(failure) => ("archive_error", json!(failure)),
        Payload::Finalizing => ("finalizing", json!({ "state": Phase::Finalizing })),
        Payload::Final(result) => ("final", json!(result)),
        Payload::Error(failure) => ("error", json!(failure)),
    };
    Event::default()
        .id(notice.seq.to_string())
        .event(name)
        .data(data.to_string())
}

fn error(status: StatusCode, failure: Failure) -> Response {
    (status, Json(json!({ "error": failure }))).into_response()
}

fn session_missing() -> Response {
    error(
        StatusCode::NOT_FOUND,
        Failure::new("session_not_found", "Unknown or expired session"),
    )
}

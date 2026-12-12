use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::library::{DeleteRecording, Library};

pub fn router(library: Library) -> Router {
    Router::new()
        .route("/v1/recordings", get(list))
        .route("/v1/recordings/{id}", get(detail).delete(delete_recording))
        .route("/v1/recordings/{id}/audio", get(audio).head(audio))
        .route("/v1/recordings/{id}/archive", put(archive))
        .route("/v1/recordings/{id}/speakers/{speaker_id}", put(rename))
        .with_state(library)
}

#[derive(Deserialize)]
struct Filters {
    archived: Option<bool>,
    q: Option<String>,
}

async fn list(State(library): State<Library>, Query(filters): Query<Filters>) -> Response {
    run(move || {
        Ok(
            Json(library.list(filters.archived, filters.q.as_deref().unwrap_or_default())?)
                .into_response(),
        )
    })
    .await
}

async fn detail(State(library): State<Library>, Path(id): Path<Uuid>) -> Response {
    run(move || {
        Ok(library
            .detail(id)?
            .map_or_else(missing, |detail| Json(detail).into_response()))
    })
    .await
}

async fn archive(State(library): State<Library>, Path(id): Path<Uuid>) -> Response {
    run(move || {
        if !library.exists(id)? {
            return Ok(missing());
        }
        if let Err(error) = library.archive(id) {
            eprintln!("Archive {id}: {error:#}");
            return Ok(problem(
                StatusCode::INTERNAL_SERVER_ERROR,
                "archive_failed",
                "Lưu trữ thất bại",
            ));
        }
        Ok(StatusCode::NO_CONTENT.into_response())
    })
    .await
}

async fn delete_recording(State(library): State<Library>, Path(id): Path<Uuid>) -> Response {
    match tokio::task::spawn_blocking(move || library.delete_archived(id)).await {
        Ok(Ok(DeleteRecording::Deleted)) => return StatusCode::NO_CONTENT.into_response(),
        Ok(Ok(DeleteRecording::Missing)) => return missing(),
        Ok(Ok(DeleteRecording::Temporary)) => {
            return problem(
                StatusCode::CONFLICT,
                "recording_not_archived",
                "Bản ghi chưa được lưu trữ",
            );
        }
        Ok(Err(error)) => eprintln!("Delete recording {id}: {error:#}"),
        Err(error) => eprintln!("Delete recording worker {id}: {error}"),
    }
    problem(
        StatusCode::INTERNAL_SERVER_ERROR,
        "recording_delete_failed",
        "Không thể xóa bản ghi",
    )
}

#[derive(Deserialize)]
struct SpeakerName {
    name: String,
}

async fn rename(
    State(library): State<Library>,
    Path((id, speaker_id)): Path<(Uuid, String)>,
    Json(request): Json<SpeakerName>,
) -> Response {
    let name = request.name.trim().to_string();
    if name.is_empty() || name.chars().any(char::is_control) {
        return problem(
            StatusCode::BAD_REQUEST,
            "invalid_speaker_name",
            "Tên người nói không hợp lệ",
        );
    }
    run(move || {
        if library.rename_speaker(id, speaker_id, name)? {
            Ok(StatusCode::NO_CONTENT.into_response())
        } else {
            Ok(problem(
                StatusCode::NOT_FOUND,
                "speaker_not_found",
                "Không tìm thấy người nói trong bản ghi",
            ))
        }
    })
    .await
}

async fn audio(
    State(library): State<Library>,
    Path(id): Path<Uuid>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    run(move || build_audio(library, id, method, headers)).await
}

fn build_audio(
    library: Library,
    id: Uuid,
    method: Method,
    headers: HeaderMap,
) -> anyhow::Result<Response> {
    let Some(mut file) = library.audio(id)? else {
        return Ok(missing());
    };
    let length = file.metadata()?.len();
    let mut ranges = headers.get_all(header::RANGE).iter();
    let requested = ranges.next();
    let mut response = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_TYPE, "audio/wav");
    let (start, size) = if let Some(requested) = requested {
        let range = requested
            .to_str()
            .ok()
            .and_then(|value| parse_range(value, length));
        let Some((start, end)) = range.filter(|_| ranges.next().is_none()) else {
            return Ok(response
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{length}"))
                .header(header::CONTENT_LENGTH, 0)
                .body(Body::empty())?);
        };
        response = response.status(StatusCode::PARTIAL_CONTENT).header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{length}"),
        );
        (start, end - start + 1)
    } else {
        (0, length)
    };
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        file.seek(SeekFrom::Start(start))?;
        stream_audio(file, size)
    };
    Ok(response.header(header::CONTENT_LENGTH, size).body(body)?)
}

fn stream_audio(mut file: File, mut remaining: u64) -> Body {
    Body::from_stream(async_stream::stream! {
        while remaining > 0 {
            let size = remaining.min(64 * 1024) as usize;
            let read = tokio::task::spawn_blocking(move || -> io::Result<_> {
                let mut buffer = vec![0; size];
                file.read_exact(&mut buffer)?;
                Ok((file, Bytes::from(buffer)))
            }).await.map_err(io::Error::other).and_then(|read| read);
            match read {
                Ok((reader, bytes)) => {
                    file = reader;
                    remaining -= bytes.len() as u64;
                    yield Ok(bytes);
                }
                Err(error) => {
                    yield Err(error);
                    break;
                }
            }
        }
    })
}

fn parse_range(value: &str, length: u64) -> Option<(u64, u64)> {
    if length == 0 {
        return None;
    }
    let (unit, range) = value.split_once('=')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (start, end) = range.trim().split_once('-')?;
    let number = |part: &str| {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        // Values larger than u64 are necessarily beyond a file's length.
        Some(part.parse::<u64>().unwrap_or(u64::MAX))
    };
    if start.is_empty() {
        let suffix = number(end)?;
        return (suffix > 0).then(|| (length.saturating_sub(suffix), length - 1));
    }
    let start = number(start)?;
    let end = if end.is_empty() {
        length - 1
    } else {
        number(end)?.min(length - 1)
    };
    (start <= end).then_some((start, end))
}

async fn run(action: impl FnOnce() -> anyhow::Result<Response> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(action).await {
        Ok(Ok(response)) => return response,
        Ok(Err(error)) => eprintln!("Recording library: {error:#}"),
        Err(error) => eprintln!("Recording library worker: {error}"),
    }
    problem(
        StatusCode::INTERNAL_SERVER_ERROR,
        "recording_storage_error",
        "Không thể truy cập bản ghi",
    )
}

fn missing() -> Response {
    problem(
        StatusCode::NOT_FOUND,
        "recording_not_found",
        "Không tìm thấy bản ghi",
    )
}

fn problem(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": code, "message": message } })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn delete_returns_archive_status_and_errors() {
        let portable = tempfile::tempdir().unwrap();
        let library = Library::open(portable.path()).unwrap();
        let id = crate::library::tests::fixture(&library, 0, 400);
        let response = delete_recording(State(library.clone()), Path(id)).await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"]["code"], "recording_not_archived");

        library.archive(id).unwrap();
        let response = delete_recording(State(library.clone()), Path(id)).await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert!(to_bytes(response.into_body(), 0).await.unwrap().is_empty());

        let response = delete_recording(State(library), Path(id)).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"]["code"], "recording_not_found");
    }

    #[tokio::test]
    async fn audio_get_head_and_unsatisfiable_range() {
        let portable = tempfile::tempdir().unwrap();
        let library = Library::open(portable.path()).unwrap();
        let id = crate::library::tests::fixture(&library, 0, 20_000);
        let mut full = build_audio(library.clone(), id, Method::GET, HeaderMap::new()).unwrap();
        assert_eq!(full.status(), StatusCode::OK);
        assert_eq!(full.headers()[header::ACCEPT_RANGES], "bytes");
        let bytes = to_bytes(std::mem::take(full.body_mut()), 81_000)
            .await
            .unwrap();
        assert_eq!(bytes.len(), 80_056);
        assert_eq!(&bytes[..4], b"RIFF");

        let mut headers = HeaderMap::new();
        headers.insert(header::RANGE, "bytes=-8".parse().unwrap());
        let get = build_audio(library.clone(), id, Method::GET, headers.clone()).unwrap();
        let head = build_audio(library.clone(), id, Method::HEAD, headers).unwrap();
        assert_eq!(head.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(get.status(), head.status());
        assert_eq!(get.headers(), head.headers());
        assert_eq!(
            head.headers()[header::CONTENT_RANGE],
            "bytes 80048-80055/80056"
        );
        assert_eq!(head.headers()[header::CONTENT_LENGTH], "8");
        assert!(to_bytes(head.into_body(), 8).await.unwrap().is_empty());
        assert_eq!(
            &to_bytes(get.into_body(), 8).await.unwrap()[..],
            &bytes[80_048..]
        );

        let mut headers = HeaderMap::new();
        headers.insert(header::RANGE, "bytes=99999-".parse().unwrap());
        let invalid = build_audio(library, id, Method::GET, headers).unwrap();
        assert_eq!(invalid.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(invalid.headers()[header::CONTENT_RANGE], "bytes */80056");
    }

    #[test]
    fn single_byte_ranges() {
        for (part, expected) in [
            ("bytes=0-0", Some((0, 0))),
            ("bytes=10-", Some((10, 19))),
            ("bytes=-5", Some((15, 19))),
            ("bytes=-99", Some((0, 19))),
            ("bytes=10-9999999999999999999999", Some((10, 19))),
            ("bytes=20-", None),
            ("bytes=0-1,5-7", None),
            ("bytes=9-2", None),
            ("bytes=-0", None),
            ("items=0-1", None),
            ("bytes=+1-2", None),
        ] {
            assert_eq!(parse_range(part, 20), expected, "{part}");
        }
        assert_eq!(parse_range("bytes=0-", 0), None);
    }
}

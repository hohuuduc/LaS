# API cục bộ của LaS

Để chạy API độc lập, mở `LaS.exe`. API và giao diện trình duyệt chạy tại [127.0.0.1:8765](http://127.0.0.1:8765/). Dùng `LaS.exe --port 8766` để đổi cổng.

Ví dụ PowerShell mở một phiên thu tiếng Việt. Trường `audio_source` nhận `system_audio` (mặc định), `microphone` hoặc `both`.

```powershell
$api = 'http://127.0.0.1:8765'
Invoke-RestMethod "$api/healthz"
$session = Invoke-RestMethod -Method Post "$api/v1/sessions" -ContentType 'application/json' -Body '{}'
$recording = "$api/v1/sessions/$($session.id)"
Write-Output $recording
curl.exe -N "$recording/events"
```

Phát âm thanh qua loa hoặc tai nghe mặc định. Dùng một cửa sổ terminal khác để gọi `POST /v1/sessions/{id}/stop` với ID đã nhận ở trên.

| Endpoint | Phản hồi |
|---|---|
| `GET /healthz` | `200` khi hai model đã sẵn sàng, `503` trong lúc nạp hoặc khi nạp lỗi |
| `POST /v1/sessions` | `201` và ID phiên. JSON `{}` chọn `vi-VN`. Đặt `keep_for_review` là `true` để đưa phiên hoàn tất vào thư viện. |
| `GET /v1/sessions/active` | Trạng thái phiên hiện tại hoặc `204` khi rảnh |
| `PUT /v1/sessions/{id}/capture-state` | Nhận `{"state":"paused"}` hoặc `{"state":"recording"}` |
| `PUT /v1/sessions/{id}/archive-on-finish` | Nhận `{"enabled":true}` hoặc `{"enabled":false}` |
| `GET /v1/sessions/{id}/events` | SSE `capture_status`, `partial`, `utterance`, `finalizing`, `final`, `archive_error`, `error` |
| `POST /v1/sessions/{id}/stop` | `202` khi đang hoàn thiện. Có thể gọi lại cùng ID. |
| `GET /v1/sessions/{id}/result` | `202` khi đang xử lý, `200` kèm JSON khi xong |
| `GET /v1/recordings` | Danh sách bản ghi theo bộ lọc `archived` và từ khóa `q` nếu có |
| `GET /v1/recordings/{id}` | Chi tiết bản ghi, hai bản lời thoại, tên người nói và dữ liệu sóng âm |
| `GET /v1/recordings/{id}/audio` | WAV hỗ trợ yêu cầu HTTP Range để tua |
| `PUT /v1/recordings/{id}/archive` | Lưu toàn bộ phiên vào kho bản ghi |
| `PUT /v1/recordings/{id}/speakers/{speaker_id}` | Đổi tên người nói theo trường JSON `name` |

`partial` thay thế text tạm cho cùng `utterance_id`. `utterance` chốt text của lượt nói. Phiên vẫn tiếp tục thu khi SSE ngắt. Bản kết quả gồm `language`, `duration_ms`, `segments` và `formatted_text`. Mỗi segment có `start_ms`, `end_ms`, `speaker_id` và `text`. Giá trị `speaker_id: null` biểu thị từ hoặc cụm từ chưa gán được nhãn. Model diarization hỗ trợ tối đa tám người nói trong một phiên.

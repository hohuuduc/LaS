# Kiểm thử âm thanh

```powershell
.\scripts\Smoke-Test.ps1 -Fixture '.local\fixtures\fleurs-vi-aba.wav' -ExpectTwoSpeakers
```

Chạy script từ thư mục mã nguồn. Script nhận tệp WAV PCM 16-bit và phát âm thanh qua thiết bị mặc định. Truyền `-PortableRoot` để chọn thư mục portable khác. Kết quả, SSE và log của bài thử nằm trong `data\smoke-*` của thư mục đã chọn. Mẫu dùng trong dự án ghép hai trích đoạn `vi_vn_0001.wav` và `vi_vn_0002.wav` theo thứ tự A–B–A và chuẩn hóa âm lượng. [Google FLEURS, CC BY 4.0](https://huggingface.co/datasets/google/fleurs) · [Các tệp WAV được dùng](https://huggingface.co/datasets/FluidInference/fleurs-full/tree/main/vi_vn)

Bài thử Cargo `replay_thirty_minutes_on_cuda` có thể chạy riêng với `--release -- --ignored --nocapture`. Đặt `LAS_TEST_ROOT` tới thư mục portable và `LAS_TEST_PCM` tới mẫu PCM mono 16 kHz float32 little-endian. Bài thử phát lại đủ 30 phút mẫu vào SDK theo từng khối để đo thời gian ASR, p95 mỗi khối và thời gian gán nhãn.

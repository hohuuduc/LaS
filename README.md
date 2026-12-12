<img src="assets/las-logo.png" alt="LaS" width="80">

# LaS — Ghi âm và chuyển lời nói thành văn bản trên Windows

LaS hiển thị lời thoại ngay khi bạn ghi âm. Khi kết thúc, ứng dụng nhóm lời thoại theo người nói để bạn có thể đọc lại cuộc họp, đổi tên từng người và nhảy đến đúng đoạn âm thanh cần nghe.

**[Tải bản portable cho Windows x64](https://github.com/hohuuduc/LaS/releases/latest)** · [API cục bộ](docs/API.md) · [Kiểm thử âm thanh](docs/testing.md)

## Chạy lần đầu

Bạn cần **Windows x64**, GPU **NVIDIA** và trình điều khiển tương thích **CUDA 13**. Gói portable đã có Electron, thư viện chạy và hai mô hình nhận dạng giọng nói, phân biệt người nói.

1. Trong mục **Assets** của bản phát hành, tải tệp `LaS-Portable-…-win-x64.zip`.
2. Giải nén toàn bộ vào thư mục bạn có quyền ghi. Giữ nguyên các thư mục `models`, `runtime` và `resources` bên cạnh tệp thực thi.
3. Mở **LaS Desktop.exe** và đợi mô hình sẵn sàng. Trong lúc chờ, bạn có thể mở thư viện để nghe lại các phiên đã lưu.

## Ghi lại một cuộc họp

| Bạn muốn thu | Nguồn cần chọn |
| --- | --- |
| Âm thanh đang phát qua loa hoặc tai nghe mặc định | Âm thanh hệ thống (mặc định) |
| Giọng nói trong phòng | Micro |
| Cả giọng của bạn và tiếng từ ứng dụng họp | Cả hai nguồn |

Chọn nguồn trước khi bấm **Bắt đầu ghi**. Dùng **Tạm dừng** rồi **Tiếp tục** để bỏ qua phần nghỉ. Khoảng nghỉ được loại khỏi cả âm thanh và thời lượng bản ghi.

Bấm **Kết thúc** và chờ LaS gán người nói. Chọn một mốc thời gian để nghe lại đoạn tương ứng. Đổi tên người nói một lần để cập nhật mọi lượt của họ trong phiên. Dùng **Xem bản gốc** khi cần đối chiếu với bản đã định dạng.

**Bấm Lưu trữ bản ghi trước khi thoát.** Bản tạm chỉ xem lại được trong lần chạy hiện tại. LaS lưu âm thanh, hai bản lời thoại, mốc thời gian và tên người nói trong `data\recordings`. Khi nâng cấp, hãy sao lưu thư mục này trước khi thay bản portable.

## Dữ liệu và trợ lý AI

LaS thu âm, nhận dạng và phân biệt người nói trên máy. Bạn có thể dùng các chức năng này mà không cần cấu hình trợ lý AI.

Nếu muốn phân tích lời thoại, hãy chọn nhà cung cấp, mô hình và nhập hướng dẫn trong phần cài đặt trợ lý. Bạn có thể chạy thủ công hoặc bật tự động phân tích khi tạm dừng. Khi dùng dịch vụ bên ngoài, nội dung lời thoại và hướng dẫn sẽ được gửi đến dịch vụ đó. Để xử lý trên máy, chọn mô hình chạy cục bộ trong Ollama.

## Build từ mã nguồn

Cài Node.js 22.12 trở lên và Visual Studio 2022 Build Tools với C++ x64 và Windows SDK. Mở PowerShell tại thư mục gốc của dự án.

```powershell
.\scripts\Build-Desktop.ps1 -Fetch
```

Lần đầu, script tải Electron, Rust, SDK và các mô hình. Script kiểm tra SHA-256 của SDK và mô hình trước khi đóng gói vào `dist\LaS-Portable`. Những lần sau có thể bỏ `-Fetch` để dùng lại bộ nhớ đệm.

Để chạy riêng backend và giao diện web sau lần build đầu tiên, dùng các lệnh sau rồi mở [localhost trên cổng 8765](http://127.0.0.1:8765/).

```powershell
.\scripts\Build-Portable.ps1
.\dist\LaS-Portable\LaS.exe
```

Mã Rust nằm trong `src/`. Giao diện web và Electron dùng chung các tệp trong `ui/`, được nhúng khi biên dịch backend. Sau khi sửa giao diện, chạy lại script build backend để xem thay đổi. Điểm khởi động của Electron là `desktop/main.cjs`.

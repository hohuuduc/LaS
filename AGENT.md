# Định hướng phát triển LaS

## Ghi âm và lời thoại

- LaS là ứng dụng Windows dùng Electron. Luồng chính chạy trên máy: thu âm, hiển thị lời thoại trực tiếp, rồi gán người nói và định dạng sau khi kết thúc. Mặc định thu âm thanh hệ thống. Người dùng có thể chọn micro hoặc thu đồng thời cả hai nguồn trước khi ghi.
- Bắt đầu ghi ngay mà không cần đặt tiêu đề. Khi xem lại, giữ bản nhận dạng gốc để đối chiếu và gộp các đoạn liền nhau của cùng người nói trong bản định dạng. Giữ mốc thời gian đồng bộ với âm thanh. Thời lượng và bản nghe lại loại bỏ khoảng tạm dừng ghi.

## Vòng đời bản ghi

- Lưu trữ là thao tác chủ động cho cả phiên, gồm âm thanh, lời thoại gốc, bản định dạng, mốc thời gian và tên người nói. Bản tạm xem lại được trong lần chạy hiện tại. Sau khi thoát hẳn và mở lại LaS, chỉ giữ các phiên đã lưu trữ.

## Trợ lý AI

- Trợ lý AI là tính năng tùy chọn. Phân tích dùng lời thoại hiện có và hướng dẫn người dùng đã cấu hình. Chạy khi người dùng yêu cầu hoặc khi họ tạm dừng ghi nếu đã bật tự động phân tích. Người dùng chọn nhà cung cấp và mô hình, gồm các mô hình LaS phát hiện từ Ollama trên cùng máy. Cho phép mô hình Ollama hoàn tất phân tích dù phản hồi lâu.

## Quy ước giao diện và phát hành

- Ưu tiên không gian đọc lời thoại và giữ bố cục gọn trên cả giao diện sáng và tối. Nút chỉ có biểu tượng cần tên trợ năng và chú thích khi rê chuột hoặc focus bàn phím. Dùng tiếng Việt mặc định, hỗ trợ tiếng Anh và áp dụng lựa chọn này cho giao diện.
- Bản web xem trước và Electron dùng chung giao diện và cơ chế lưu cài đặt qua backend cục bộ. Giữ thiết lập qua lần khởi động lại, kể cả khi cổng localhost thay đổi. Kiểm thử giao diện trên web trước và chỉ đóng gói Electron sau khi giao diện được duyệt.

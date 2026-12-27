# ScreenShotTool

Ứng dụng Rust dành cho Windows 10/11 x64 để chụp, chỉnh sửa và chú thích ảnh màn hình.

Tải [ScreenShotTool.exe](https://github.com/btanh258/ScreenShotTool/releases/latest/download/ScreenShotTool.exe) và chạy trực tiếp. Nhấn **Alt+X** để chụp màn hình.

## Trình chỉnh sửa và giao diện theo mùa

Nhấp chuột phải vào biểu tượng khay hệ thống. Rê chuột lên bức tranh đầu menu để hiện **Mở trình chỉnh sửa**, rồi bấm vào tranh. Ứng dụng đưa cửa sổ dùng gần nhất lên trước hoặc mở một trang trống 1280 × 720 px.

- Nhấn **Ctrl+V** trên trang trống chưa chỉnh sửa để dán ảnh hoặc tệp ảnh vừa sao chép. Ảnh dán giữ kích thước gốc. Dùng **Ctrl+O** để mở tệp và **Ctrl+S** để lưu.
- Để đổi giao diện, bấm biểu tượng chủ đề trên thanh công cụ hoặc nhấp chuột phải trong trình chỉnh sửa và chọn **Giao diện**. Bấm **Áp dụng** để lưu.
- Ở chế độ tối, trang trống dùng màu nền của chủ đề. Nền này được giữ khi vẽ, lưu hoặc sao chép. Đổi chủ đề chỉ đổi màu trang trống chưa chỉnh sửa.

Thanh cuộn ngang, dọc và thanh cuộn bảng thuộc tính dùng toàn bộ chiều dài cho rãnh và tay nắm. Bấm vào rãnh để cuộn một trang hoặc kéo tay nắm để di chuyển liên tục. Khi bật chế độ tương phản cao của Windows, ứng dụng dùng thanh cuộn hệ thống.

Hai cửa sổ **Giao diện** và **Giới thiệu** luôn nổi trên cùng và có mục riêng trên thanh tác vụ.

**Tự đổi theo mùa** chọn chủ đề theo tháng trên máy. Tháng 1–2 là Tết Việt, 3–4 là Hoa ban Tây Bắc, 5–6 là Biển mùa hè, 7–8 là Thu lá vàng, 9–10 là Trung thu và 11–12 là Giáng sinh. Bạn cũng có thể giữ cố định một chủ đề. Chế độ **Theo Windows**, **Sáng** hoặc **Tối** hoạt động độc lập với lựa chọn mùa.

### Thông báo và xác nhận

Hộp thoại thông báo, xác nhận xóa lịch sử và cập nhật dùng giao diện theo mùa. Hủy là lựa chọn mặc định khi xác nhận. Esc và nút × cũng hủy thao tác. Khi mở hoặc lưu tệp, ứng dụng giữ trình duyệt tệp Windows và dùng màu thanh tiêu đề theo chủ đề trên các phiên bản Windows hỗ trợ.

### Sao chép và đóng ảnh

- Bấm **Sao chép**, nhấn **Ctrl+C** hoặc dùng menu chuột phải. Nút phản hồi trong 2 giây. Nếu nút hiện **Thử lại**, hãy bấm lại để sao chép.
- Đóng cửa sổ hoặc thoát ứng dụng sẽ bỏ thay đổi chưa lưu ngay, không hỏi xác nhận. Dùng **Ctrl+S** nếu cần giữ ảnh. Clipboard có thể bị ghi đè.
- Khi ảnh đang sửa chưa được lưu hoặc sao chép, mở ảnh khác vẫn tạo cửa sổ riêng.
- Nếu cả clipboard và lịch sử đều không nhận được ảnh chụp, trình chỉnh sửa sẽ mở để bạn lưu thủ công, kể cả khi đã tắt thông báo.
- Lịch sử tự giữ 20 ảnh chụp gần nhất theo tên do ứng dụng tạo. Lệnh xóa lịch sử sẽ hỏi lại trước khi xóa. Lưu ảnh cần giữ lâu dài ở thư mục khác.
- Nếu tệp cấu hình chính bị lỗi JSON, lần ghi cài đặt sau sẽ tạo bản sao đuôi .bak bên cạnh tệp cũ trước khi phục hồi.

## Tải và sử dụng

Để cập nhật, nhấp chuột phải vào biểu tượng ScreenShotTool trong khay hệ thống, chọn **Kiểm tra cập nhật** rồi đồng ý tải và khởi động lại. Riêng v1.6.0 cần cập nhật lên v1.6.1 trước, sau đó chọn **Kiểm tra cập nhật** lần nữa để lên bản mới nhất.

Để cài mới, tải và chạy [ScreenShotTool.exe](https://github.com/btanh258/ScreenShotTool/releases/latest/download/ScreenShotTool.exe). Nhấn **Alt+X** hoặc chọn **Chụp màn hình** từ biểu tượng trong khay hệ thống.

- Rê chuột để xem khung chọn, nhấp chuột trái để chụp hoặc kéo để tự chọn vùng.
- Cuộn xuống để mở rộng vùng chọn, cuộn lên để thu lại. Chẳng hạn, từ một nút bạn có thể chọn cả bảng chứa nút rồi đến cửa sổ. Với menu con, cuộn xuống để lấy cả cụm menu.
- Nhấn **Space** để chụp cửa sổ hoặc menu dưới con trỏ, **Enter** để chụp toàn bộ màn hình và **Esc** để hủy.

Trong menu khay hệ thống, mở **Vị trí thông báo** và tắt công tắc **Hiện thông báo sau khi chụp** để ẩn cửa sổ xem trước. Các vị trí sẽ mờ đi và dấu chọn vẫn đánh dấu vị trí đã lưu. Ảnh vẫn được sao chép vào clipboard và lưu trong **Ảnh gần đây**. Ứng dụng nhớ lựa chọn này sau khi khởi động lại. Nếu cả sao chép và lưu đều thất bại, trình chỉnh sửa sẽ mở để bạn có thể lưu ảnh thủ công.

Khi thông báo chụp màn hình xuất hiện, kéo phần thân thông báo đến vị trí mong muốn rồi thả chuột để lưu cho lần chụp sau. Trong menu khay, mở **Vị trí thông báo** để chọn một trong bốn góc màn hình hoặc chọn lại **Vị trí tùy chỉnh** đã lưu. Chọn **Góc dưới bên phải** để khôi phục vị trí mặc định.

Ứng dụng mặc định lưu cài đặt và lịch sử chụp trong `%APPDATA%\ScreenShotTool`. Nếu đang dùng v1.5.3, hãy thoát ứng dụng từ khay hệ thống, tải tệp mới và chạy từ thư mục của bản cũ để giữ cài đặt và lịch sử đã lưu tại đó.

## Chọn màu trong trình chỉnh sửa

Bấm ô màu có biểu tượng ống hút để mở **Chọn màu**. Kéo trên bảng màu và thanh sắc độ hoặc nhập HEX, RGB hay HSL. Bấm ô **Ban đầu** để lấy lại màu cũ. **Lưu màu** đưa màu đang chọn vào bảng riêng có tối đa 16 màu. Bấm **Áp dụng** để lưu các thay đổi hoặc **Hủy** để bỏ qua.

Để lấy màu từ ứng dụng khác, chọn **Lấy màu màn hình** rồi nhấn **Space** để tạm ẩn hoặc hiện lại trình chỉnh sửa. Đưa con trỏ tới điểm cần lấy, xem vùng phóng đại và mã HEX, sau đó nhấp chuột trái hoặc nhấn **Enter**. Nhấn **Esc** hoặc nhấp chuột phải để hủy lấy màu.

## Biên dịch và kiểm thử

Cần Rust stable cho MSVC, cùng Visual Studio Build Tools với workload **Desktop development with C++** và Windows SDK.

```powershell
cargo +stable test --locked --manifest-path rust/Cargo.toml
cargo +stable build --release --locked --manifest-path rust/Cargo.toml
.\rust\target\release\ScreenShotTool.exe
```

Để kiểm tra cập nhật và khôi phục EXE, chạy các lệnh sau với thanh tác vụ Explorer đang hoạt động.

```powershell
python -m pip install "pywin32>=306,<313"
python tests/verify_rust_update.py rust/target/release/ScreenShotTool.exe
```

Workflow phát hành chạy khi đẩy tag ổn định trùng với phiên bản trong `rust/Cargo.toml`. Đối chiếu mã SHA-256 của tệp tải về với `SHA256SUMS.txt` đính kèm.

Giấy phép [MIT](LICENSE). Xem thêm [thông báo bản quyền image-webp](rust/assets/image-webp-LICENSE-MIT).

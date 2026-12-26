# ScreenShotTool

Ứng dụng Rust dành cho Windows 10/11 x64 để chụp, chỉnh sửa và chú thích ảnh màn hình.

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

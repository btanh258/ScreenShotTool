# ScreenShotTool

Ứng dụng Rust dành cho Windows 10/11 x64 để chụp, chỉnh sửa và chú thích ảnh màn hình.

## Tải và sử dụng

Từ [bản phát hành mới nhất](https://github.com/btanh258/ScreenShotTool/releases/latest), tải và chạy **ScreenShotTool.exe** cho v1.6.0 hoặc **ScreenShotTool-rust.exe** cho các phiên bản mới hơn. Nhấn **Alt+X** hoặc chọn **Chụp màn hình** từ biểu tượng trong khay hệ thống. Kéo để chọn vùng chụp, nhấn **Space** để chụp cửa sổ hoặc **Enter** để chụp toàn bộ màn hình.

Ứng dụng mặc định lưu cài đặt và lịch sử chụp trong `%APPDATA%\ScreenShotTool`. Nếu đang dùng v1.5.3, hãy thoát ứng dụng từ khay hệ thống, tải tệp mới và chạy từ thư mục của bản cũ để giữ cài đặt và lịch sử đã lưu tại đó. Từ v1.6.0, chọn **Kiểm tra cập nhật** trong menu khay để cập nhật.

## Biên dịch và kiểm thử

Cần Rust stable cho MSVC, cùng Visual Studio Build Tools với workload **Desktop development with C++** và Windows SDK.

```powershell
cargo +stable test --locked --manifest-path rust/Cargo.toml
cargo +stable build --release --locked --manifest-path rust/Cargo.toml
.\rust\target\release\ScreenShotTool-rust.exe
```

Để kiểm tra cập nhật và khôi phục EXE, chạy các lệnh sau với thanh tác vụ Explorer đang hoạt động.

```powershell
python -m pip install "pywin32>=306,<313"
python tests/verify_rust_update.py rust/target/release/ScreenShotTool-rust.exe
```

Workflow phát hành chạy khi đẩy tag ổn định trùng với phiên bản trong `rust/Cargo.toml`. Đối chiếu mã SHA-256 của tệp tải về với `SHA256SUMS.txt` đính kèm.

Giấy phép [MIT](LICENSE). Xem thêm [thông báo bản quyền image-webp](rust/assets/image-webp-LICENSE-MIT).

# ScreenShotTool

Chụp màn hình, chú thích và ghim ảnh trên **Windows 10/11 x64**. Ứng dụng viết bằng Rust, chạy trực tiếp từ một tệp EXE và có giao diện tiếng Việt.

**[Tải ScreenShotTool.exe](https://github.com/btanh258/ScreenShotTool/releases/latest/download/ScreenShotTool.exe)** · [Bản phát hành mới nhất](https://github.com/btanh258/ScreenShotTool/releases/latest) · [Lịch sử phiên bản](https://github.com/btanh258/ScreenShotTool/releases)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-dark.png">
  <img src="docs/images/editor-light.png" alt="Trình chỉnh sửa ScreenShotTool với chủ đề Tết Việt và bảng chọn sáu giao diện theo mùa" width="100%">
</picture>

**Tết Việt** · [Xem chế độ sáng](docs/images/editor-light.png) · [Xem chế độ tối](docs/images/editor-dark.png)

## Chụp ảnh đầu tiên

1. Mở **ScreenShotTool.exe**. Ứng dụng chạy trong khay hệ thống. Nhấn **Alt+X** hoặc nhấp chuột phải vào biểu tượng khay và chọn **Chụp màn hình**.
2. Rê chuột để xem khung chọn. Bấm để chụp phần đang được viền hoặc kéo để chọn vùng tùy ý.
3. Ảnh được sao chép vào clipboard và lưu trong **Ảnh gần đây**. Dán ảnh vào ứng dụng khác hoặc chọn **Chỉnh sửa** hay **Ghim** ngay trên thông báo.

| Khi đang chọn vùng | Thao tác |
| --- | --- |
| Mở rộng khung từ một nút ra cả bảng hoặc cửa sổ | Cuộn xuống |
| Thu hẹp khung chọn | Cuộn lên |
| Chụp cửa sổ hoặc menu dưới con trỏ | **Space** |
| Chụp toàn bộ màn hình | **Enter** |
| Hủy chụp | **Esc** |

Để chụp menu đang mở, chọn **Chụp sau** trong menu khay rồi chọn 3, 5 hoặc 10 giây. Để thay **Alt+X**, vào **Giới thiệu → Gán phím tắt**.

## Chỉnh sửa và lưu ảnh

Bấm vào bức tranh ở đầu menu khay để **Mở trình chỉnh sửa**. Nếu có nhiều cửa sổ, ứng dụng đưa cửa sổ vừa dùng lên trước. Nếu chưa có cửa sổ nào, bạn sẽ thấy trang trống 1280 × 720 px.

- **Ctrl+V** dán ảnh hoặc tệp ảnh đã sao chép vào trang trống chưa chỉnh sửa. Ảnh giữ kích thước gốc. **Ctrl+O** mở ảnh từ máy.
- Dùng bút, dạ quang, mũi tên, hình chữ nhật, hình oval và văn bản để chú thích. Bạn cũng có thể cắt, làm mờ, lật hoặc xoay ảnh.
- **Ctrl+C** sao chép ảnh. Nút **Sao chép** hiển thị kết quả trong hai giây. Nếu sao chép thất bại, bấm **Thử lại** ngay trên nút.
- **Ctrl+S** lưu ảnh dưới dạng PNG, WebP, JPEG hoặc BMP.

> **Lưu ý**
>
> Đóng trình chỉnh sửa hoặc thoát ứng dụng sẽ bỏ thay đổi chưa lưu mà không hỏi lại. Hãy nhấn **Ctrl+S** để giữ bản chỉnh sửa. Mở tệp khác khi ảnh hiện tại chưa được lưu hoặc sao chép sẽ tạo cửa sổ riêng.

## Sáu giao diện theo mùa

Trong trình chỉnh sửa, bấm biểu tượng chủ đề trên thanh công cụ hoặc nhấp chuột phải và chọn **Giao diện**. Chọn một chủ đề để dùng quanh năm hoặc bật **Tự đổi theo mùa** theo tháng trên máy. Chọn **Theo Windows**, **Sáng** hoặc **Tối** rồi bấm **Áp dụng**.

| Tháng | Chủ đề | Tháng | Chủ đề |
| --- | --- | --- | --- |
| 1–2 | Tết Việt | 7–8 | Thu lá vàng |
| 3–4 | Hoa ban Tây Bắc | 9–10 | Trung thu |
| 5–6 | Biển mùa hè | 11–12 | Giáng sinh |

Chủ đề áp dụng cho biểu tượng khay, menu chuột phải, thanh tiêu đề, công cụ, thông báo và hộp thoại của ứng dụng. Hai cửa sổ **Giao diện** và **Giới thiệu** luôn nổi trên cùng.

- Trong chế độ tối, nền trang trống dùng màu của chủ đề. Khi vẽ lên trang, màu nền này sẽ được lưu và sao chép cùng ảnh. Đổi giao diện chỉ đổi nền trang trống chưa chỉnh sửa.
- Bấm vào rãnh thanh cuộn để cuộn một trang hoặc kéo tay nắm để di chuyển liên tục. Khi bật tương phản cao, ứng dụng dùng thanh cuộn hệ thống.
- Hộp thoại mở và lưu tệp dùng trình duyệt tệp của Windows.

## Thông báo và lịch sử

Kéo phần thân thông báo sau khi chụp để lưu vị trí mới. Trong menu khay, chọn **Vị trí thông báo** để đặt lại một trong bốn góc, chọn **Vị trí tùy chỉnh** hoặc tắt **Hiện thông báo sau khi chụp**. Khi tắt thông báo, ứng dụng vẫn sao chép ảnh và lưu lịch sử.

**Ảnh gần đây** giữ 20 ảnh chụp gần nhất. Ứng dụng hỏi trước khi xóa lịch sử. Nếu cả clipboard và lịch sử đều không nhận được ảnh, trình chỉnh sửa sẽ mở để bạn lưu thủ công.

Mặc định, cài đặt và lịch sử nằm trong `%APPDATA%\ScreenShotTool`. Nếu tệp cấu hình bị lỗi JSON, lần ghi cài đặt sau sẽ tạo bản sao `.bak` trước khi phục hồi.

## Cập nhật

Nhấp chuột phải vào biểu tượng khay, chọn **Kiểm tra cập nhật** rồi xác nhận tải và khởi động lại. Nếu tải thủ công, bạn có thể đối chiếu mã SHA-256 của EXE với [SHA256SUMS.txt](https://github.com/btanh258/ScreenShotTool/releases/latest/download/SHA256SUMS.txt).

<details>
<summary>Nâng cấp từ v1.6.0 hoặc v1.5.3</summary>

- **v1.6.0** cần cập nhật lên v1.6.1 trước, sau đó chọn **Kiểm tra cập nhật** lần nữa.
- **v1.5.3** cần thoát ứng dụng từ khay hệ thống, tải EXE mới và chạy từ thư mục của bản cũ để giữ cài đặt và lịch sử đã lưu tại đó.

</details>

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

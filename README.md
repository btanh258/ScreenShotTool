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
| Chuyển từ chụp thường sang tự chụp toàn trang hoặc ngược lại | **S** |
| Chụp cửa sổ hoặc menu dưới con trỏ | **Space** |
| Chụp toàn bộ màn hình | **Enter** |
| Hủy chụp | **Esc** |

Để chụp menu đang mở, chọn **Chụp sau** trong menu khay rồi chọn 3, 5 hoặc 10 giây. Để thay **Alt+X**, vào **Giới thiệu → Gán phím tắt**.

**Alt+Shift+X** hoặc **Chụp lại vùng gần nhất** trong menu khay chụp nội dung mới ở đúng tọa độ cũ, không mở lại khung chọn. Sau khi chụp cuộn, thao tác này chỉ chụp phần đang nhìn thấy. Ứng dụng chỉ nhớ tọa độ trong phiên và quên vùng khi cấu hình màn hình thay đổi. Nếu phím tắt bị trùng, hãy dùng menu khay.

## Chụp cuộn trang

Nhấn **Alt+Shift+S** hoặc chọn **Chụp cuộn trang → Tự chụp toàn trang** trong menu khay. Nếu đã mở màn hình chọn vùng bằng **Alt+X**, nhấn **S** trước khi kéo. Con lăn ở chế độ chụp thường chỉ đổi kích thước vùng gợi ý, không cuộn nội dung bên dưới.

Kéo chọn phần nội dung đang hiển thị của trang web hoặc ứng dụng (ít nhất 64 × 96 px). Đặt tâm vùng trong phần cần cuộn, tránh thanh địa chỉ, thanh bên, video và quảng cáo động. Vùng chọn quyết định chiều rộng và phần nhìn thấy mỗi lần chụp, không giới hạn chiều dài trang.

Ảnh ghim của ScreenShotTool tạm ẩn khi chọn vùng chụp cuộn và tự hiện lại khi hoàn tất hoặc hủy. Nếu có thông báo nhỏ che một phần trang, ứng dụng đối chiếu các dải ảnh còn nhìn thấy. Thông báo bên ngoài vẫn có thể lọt vào ảnh. Hãy đóng hộp thoại lớn hoặc cửa sổ chiếm tiêu điểm trước khi chụp.

- **Tự chụp toàn trang:** kể cả khi đang ở giữa trang, ứng dụng sẽ cuộn lên tìm đầu trang, sau đó cuộn xuống và ghép ảnh cho đến khi nội dung ngừng thay đổi. Không di chuyển hoặc che cửa sổ khi đang chụp. Nhấn **Enter** để kết thúc sớm hoặc **Esc** để hủy. Sau khi chụp, trang ở vị trí cuối cùng, không tự trở lại chỗ cũ.
- **Cuộn tay từ vị trí hiện tại:** chọn mục này trong menu **Chụp cuộn trang** nếu ứng dụng không nhận lệnh tự cuộn. Đưa chuột vào vùng đã chọn, cuộn xuống từng đoạn để hai khung liên tiếp còn phần trùng. Nhấn **Enter** để hoàn tất hoặc **Esc** để hủy. Phiên dừng sau 90 giây không có nội dung mới.
- Khi không ghép được, cửa sổ thay đổi hoặc ảnh vượt giới hạn 24 triệu điểm ảnh, bạn có thể giữ phần đã ghép. Ứng dụng chỉ lấy mẫu trong phiên cuộn, không giữ toàn bộ chuỗi khung hình.

## Chỉnh sửa và lưu ảnh

Bấm vào bức tranh ở đầu menu khay để **Mở trình chỉnh sửa**. Nếu có nhiều cửa sổ, ứng dụng đưa cửa sổ vừa dùng lên trước. Nếu chưa có cửa sổ nào, bạn sẽ thấy trang trống 1280 × 720 px.

- **Ctrl+V** dán ảnh hoặc tệp ảnh đã sao chép vào trang trống chưa chỉnh sửa. Ảnh giữ kích thước gốc. **Ctrl+O** mở ảnh từ máy.
- Dùng bút, dạ quang, mũi tên, hình chữ nhật, hình oval và văn bản để chú thích. Bạn cũng có thể cắt, làm mờ, lật hoặc xoay ảnh.
- **N → Đánh số**: bấm lần lượt để đặt các số 1, 2, 3… Chọn màu và độ dày để thay đổi kiểu số, dùng công cụ chọn để di chuyển.
- **Ctrl+B → Làm đẹp ảnh**: xem trước rồi chọn **Áp dụng**. Mở lại để thay hiệu ứng, không lồng thêm khung. **Bỏ hiệu ứng** khôi phục phần nội dung và giữ chú thích. **Hủy** không thay đổi ảnh. Có thể hoàn tác và làm lại trong trình chỉnh sửa.
  - Chọn trong 13 mẫu có sẵn: Đại dương, Hoàng hôn, Sáng, bốn mẫu thiết bị và sáu mẫu có tranh nền của ứng dụng: Tết Việt, Hoa ban Tây Bắc, Biển mùa hè, Thu lá vàng, Trung thu, Giáng sinh.
  - Trong mục **Nền**, chọn bản **Sáng** hoặc **Tối** của mỗi mùa để đổi tranh mà vẫn giữ khung, tỷ lệ và watermark. Tăng **Đệm** để thấy rõ tranh ở mép dưới. **Lưu mẫu** ghi nhớ cả mùa và phiên bản sáng/tối, không cần tệp ảnh bên ngoài.
  - Chỉnh khoảng đệm (0–512 px), bo góc (0–256 px), bóng (0–100%), nền chuyển màu, màu đơn hoặc ảnh trên máy. Chọn không khung hoặc khung mô phỏng Windows 11, macOS, iPhone, Android. Nhập watermark văn bản tối đa 80 ký tự hoặc để trống để tắt.
  - Khi có khung, cạnh trên ảnh nối thẳng với thanh tiêu đề hoặc thanh trạng thái. Khung điện thoại hiển thị sóng di động, 5G, Wi-Fi và pin mô phỏng nếu đủ chỗ. Để bo cả bốn góc ảnh, chọn không khung.
  - Chọn tỷ lệ tự động, **16:9**, **4:3**, **1:1** hoặc **9:16**. Ảnh nằm trọn trong nền, không kéo méo hay cắt theo tỷ lệ. Ảnh rất dài có thể được thu nhỏ để giữ đúng tỷ lệ trong giới hạn bộ nhớ. Tỷ lệ áp dụng cho cả lưu, sao chép và ghim.
  - Nhập tên rồi bấm **Lưu mẫu** để dùng lại sau khi mở ứng dụng. Chọn mẫu cá nhân, sửa và lưu cùng tên để cập nhật có xác nhận. Mẫu lưu thông số, chữ ký và đường dẫn hình nền, không sao chép tệp nền. Nếu di chuyển tệp, hãy chọn lại ảnh. Tệp ảnh đã xuất là ảnh phẳng, không chứa các lớp chỉnh sửa.
- **Ctrl+C** sao chép ảnh. Nút **Sao chép** hiển thị kết quả trong hai giây. Nếu sao chép thất bại, bấm **Thử lại** ngay trên nút.
- **Ctrl+S** lưu ảnh dưới dạng PNG, WebP, JPEG hoặc BMP.
- Khi lưu ảnh chụp mới, tên gợi ý có dạng `Screenshot_chrome_2027-01-02_110347.png`. Tên lấy từ tiến trình tại tâm vùng chọn (không dùng tiêu đề cửa sổ), kèm giờ địa phương lúc chụp. Nếu không đọc được tên, dùng `Desktop`. Có thể đổi tên và định dạng trước khi lưu. Ảnh mở từ tệp thông thường giữ tên gốc.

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

Để ứng dụng tự tìm phiên bản mới, bật **Tự kiểm tra cập nhật** trong menu khay (mặc định tắt). Ứng dụng kiểm tra sau khoảng một phút khi bật hoặc khởi động và sau đó mỗi 24 giờ khi đang chạy. Không hiện hộp thoại nếu không có bản mới hoặc không kết nối được. Khi có bản mới, hãy lưu các chỉnh sửa trước khi đồng ý tải, kiểm tra và cài đặt. Chọn **Không** để hoãn.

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

### Phát hành từ nhánh main

Trong kho chính `btanh258/ScreenShotTool`, **Rust release** đối chiếu `rust/` và `LICENSE` với nguồn bản ổn định gần nhất sau mỗi lần đẩy hoặc gộp vào `main`. Chỉ sửa tài liệu, kiểm thử bên ngoài `rust/` hoặc workflow không tạo bản trùng. PR và fork không phát hành. Khi nhiều lần đẩy liên tiếp, ưu tiên trạng thái mới nhất của `main`.

- Nếu phiên bản trong `rust/Cargo.toml` và `rust/Cargo.lock` mới hơn bản đã phát hành, dùng số đó. Nếu không, tự tăng số cuối, ví dụ `v1.9.0` → `v1.9.1`. Để chọn phiên bản lớn hơn, cập nhật cả hai tệp trong PR. Khi cần, bot tạo commit chỉ dành cho tag để mã nguồn tải về và EXE cùng phiên bản; không ghi ngược vào `main`.
- Ưu tiên ghi chú tiếng Việt trong `docs/releases/vX.Y.Z.md`. Nếu thiếu, bot tạo ghi chú từ lịch sử thay đổi. Giữ ba tệp `ScreenShotTool.exe`, `ScreenShotTool-LICENSE.txt`, `SHA256SUMS.txt`. Chỉ đặt **Latest** sau khi kiểm tra gói và đối chiếu kích thước, SHA-256 trên GitHub.
- Cho phép GitHub Actions ghi **Contents** và tạo tag `v*` theo quy tắc của kho. Không cần PAT. Có thể vào **Actions → Rust release → Run workflow**, chọn `main` hoặc tag ổn định và giữ `validate_only` để chạy thử. Nếu lỗi sau khi tạo tag, chạy lại trên tag tương ứng, bỏ chọn `validate_only` để hoàn tất bản nháp. Không di chuyển tag. Vẫn hỗ trợ đẩy tag `vX.Y.Z` thủ công trùng phiên bản Cargo.

Giấy phép [MIT](LICENSE). Xem thêm [thông báo bản quyền image-webp](rust/assets/image-webp-LICENSE-MIT).

# Đóng góp cho ScreenShotTool

Cảm ơn bạn đã quan tâm. Dự án nhỏ, quy trình giữ đơn giản.

## Báo lỗi

Mở issue và cho biết:

- Phiên bản (xem menu khay → **Giới thiệu**, hoặc tên file Release)
- Windows phiên bản nào (10/11), độ phân giải và tỉ lệ DPI
- Các bước tái hiện, càng ngắn càng tốt
- File log: `%APPDATA%\ScreenShotTool\ScreenShotTool.log`

Nếu lỗi liên quan hình ảnh (chú thích lệch, cắt sai vùng), đính kèm ảnh chụp màn hình càng tốt.

## Gửi thay đổi

1. Fork, tạo nhánh từ `main`.
2. Chạy kiểm tra tương ứng với phần mã bạn sửa.

   **Bản native** dùng [bộ công cụ build trên Windows](README.md#bản-native).

   ```powershell
   .\native\Build.ps1 -AppSmoke -CaptureSmoke -EditorSmoke
   ```

   **Bản Python** dùng Python 3.11 và các thư viện của dự án.

   ```powershell
   python -m pip install -r requirements.txt ruff
   python -m ruff check . ScreenShotTool.pyw
   python -m unittest discover -s tests -v
   ```

3. Mở pull request vào `main`. Nêu lý do thay đổi và các bài kiểm tra đã chạy.

Workflow pull request chạy Ruff và bộ kiểm thử Python trên `windows-latest`. Workflow phát hành chạy thêm kiểm thử native, tự cập nhật và nâng cấp từ v1.4.6.

## Quy ước mã nguồn

- Khi chỉ sửa giao diện, giữ nguyên hành vi vẽ, biến đổi và xuất ảnh.
- Với bản native, xem các bài kiểm tra trong `tests/EditorSmoke.cs` và `tests/native/`. Với giao diện Python, xem `tests/test_ui_smoke.py` và `tests/test_ui_parity.py`.
- Comment viết bằng tiếng Anh, chuỗi hiển thị cho người dùng bằng tiếng Việt.
- Không dùng `except:` trần — bắt đúng exception cụ thể. `ruff check` sẽ báo nếu quên.
- Ghi cấu hình qua tệp tạm rồi thay thế tệp cũ. Xem `AppSettings.Save` trong bản native và `save_config` trong bản Python.
- Để Git chuẩn hóa dòng theo `.gitattributes`.

## Cấu trúc

| Mã nguồn | Nội dung |
|---|---|
| [`native/Program.cs`](native/Program.cs) và [`AppSettings.cs`](native/AppSettings.cs) | Điểm vào, khay hệ thống, lịch sử và cấu hình |
| [`native/CaptureService.cs`](native/CaptureService.cs) và các tệp `Capture*.cs` | Chụp ảnh, lớp phủ, clipboard, thông báo kết quả và ghim |
| [`native/EditorForm.cs`](native/EditorForm.cs) và các tệp `Editor*.cs` | Cửa sổ editor, thao tác trên ảnh, chú thích và xuất tệp |
| [`native/DesktopStyle.cs`](native/DesktopStyle.cs), [`DesktopFields.cs`](native/DesktopFields.cs) và [`DesktopIcons.cs`](native/DesktopIcons.cs) | Bảng màu, điều khiển và bộ icon native |
| [`native/NativeUpdater.cs`](native/NativeUpdater.cs) và [`LegacyUpdateMigration.cs`](native/LegacyUpdateMigration.cs) | Cập nhật bản native và chuyển dữ liệu từ bản Python |
| [`ScreenShotTool.pyw`](ScreenShotTool.pyw) và các tệp `ui_*.py` | Ứng dụng Python và trình cập nhật của bản cũ |

## Giấy phép

Khi đóng góp, bạn đồng ý phần mã của mình được phát hành theo [MIT License](LICENSE).

# ScreenShotTool

[![tests](https://github.com/btanh258/ScreenShotTool/actions/workflows/tests.yml/badge.svg)](../../actions/workflows/tests.yml)
![Release](https://img.shields.io/github/v/release/btanh258/ScreenShotTool)
![License](https://img.shields.io/github/license/btanh258/ScreenShotTool)

ScreenShotTool là công cụ chụp và chú thích ảnh cho Windows. Bản native dùng C# và WinForms, chạy nền trong khay hệ thống, chụp nhanh qua phím tắt, tự nhận diện cửa sổ và vùng giao diện, rồi sao chép ảnh vào clipboard. Bản Python/Tkinter tiếp tục có mặt để phục vụ các bản cài hiện tại.

Giao diện bản native dùng tông nâu cam ở cả chế độ sáng và tối. Menu khay, lớp phủ chụp, editor và các hộp thoại của ứng dụng dùng cùng bảng màu. Cửa sổ chọn và lưu tệp sử dụng giao diện chuẩn của Windows.

- **Tự cập nhật** từ GitHub Releases: bấm một lần là tool tải bản mới, thay thế chính nó và khởi động lại — không cần tải lại thủ công.
- **Hoàn tác 200 bước** không tốn bộ nhớ, vì các bước chỉ đổi annotation dùng chung một ảnh gốc.
- **Giao diện sáng/tối** chuyển ngay trong editor, giữ nguyên ảnh và lịch sử.
- Toàn bộ xử lý diễn ra trên máy: không có telemetry, không gọi mạng trừ khi bạn bấm **Kiểm tra cập nhật**.

![Editor với một chú thích chữ nhật đang vẽ](docs/screenshots/editor-annotated.png)

*Giao diện bản Python với thanh công cụ bên trái, bảng thuộc tính bên phải và canvas ở giữa.*

| | |
|---|---|
| ![Cửa sổ hẹp — inspector nổi thành drawer](docs/screenshots/editor-narrow.png) | ![Dialog thông tin và phím tắt](docs/screenshots/info-dialog.png) |
| *Cửa sổ hẹp: inspector nổi thành drawer, có nút đóng* | *Dialog thông tin: phím tắt dạng nhóm* |
| ![Dialog gán phím tắt](docs/screenshots/hotkey-dialog.png) | ![Editor khi chưa có chú thích](docs/screenshots/editor.png) |
| *Dialog gán phím tắt: tổ hợp phím được kiểm tra trùng ngay khi bấm* | *Editor trống, sẵn sàng chú thích* |

## Tải bản EXE

Bản đề xuất cho cài mới là `ScreenShotTool-native.exe` trong **[Releases](../../releases/latest)**. Đây là một EXE cho Windows 10/11 x64 với .NET Framework 4.8 trở lên. Bộ mã hóa WebP nằm trong EXE. Bạn cũng có thể [tự build](#đóng-gói-exe) từ mã nguồn.

Từ v1.5.1, `ScreenShotTool.exe` và `ScreenShotTool-<phiên bản>.zip` cũng chứa EXE native. Hai tên tệp này giúp trình cập nhật của bản Python tải đúng gói. Các EXE phát hành chạy trực tiếp. Windows SmartScreen có thể cảnh báo nếu EXE chưa được ký số.

Bạn **không cần tự tải lại** khi có bản mới: menu khay → **Kiểm tra cập nhật** sẽ tự tải và thay thế file đang chạy — xem mục **Tự cập nhật** bên dưới.

> Binary không được lưu trong git vì dung lượng lớn. Muốn tự build, xem mục **Đóng gói EXE** bên dưới.

## Cài đặt và chạy EXE

1. Vào tab **Releases**, tải `ScreenShotTool-native.exe`.
2. Đặt file vào một thư mục mà tài khoản người dùng có quyền ghi, ví dụ `Documents\ScreenShotTool`.
3. Double-click file EXE để chạy. Ứng dụng sẽ thu nhỏ xuống system tray thay vì mở một cửa sổ chính.
4. Nhấn `Alt+X` để bắt đầu chụp. Có thể mở menu bằng cách click phải vào biểu tượng ScreenShotTool trong system tray.
5. Thoát ứng dụng từ menu tray khi không còn sử dụng.

Hai bản dùng chung cấu hình và lịch sử trong `%APPDATA%\ScreenShotTool\` nếu không có cấu hình portable. Khi chuyển bản, hãy thoát bản cũ từ khay hệ thống để `Alt+X` được đăng ký cho bản mới. Nếu đang dùng **Khởi động cùng Windows**, bật mục này trong khay của bản native để thay đường dẫn chạy lúc đăng nhập.

## Chạy từ mã nguồn

Với bản native, [build EXE](#đóng-gói-exe) rồi chạy `dist\native\ScreenShotTool-native.exe`.

Để chạy bản Python từ mã nguồn, dùng Windows, Python 3.11+ và thư viện trong `requirements.txt`.

```powershell
py -m pip install -r requirements.txt
py ScreenShotTool.pyw
```

Biểu tượng `icon_ScreenShotTool.ico` phải nằm cạnh mã nguồn. Một số tính năng Windows như clipboard, system tray và global hotkey cần chạy trên Windows.

## Hướng dẫn sử dụng

### Chụp màn hình

- `Alt+X`: mở lớp phủ chụp toàn desktop.
- Kéo chuột để chọn một vùng; thả chuột để hoàn tất.
- Click vào một cửa sổ hoặc vùng UI được nhận diện để chụp nhanh vùng đó.
- Di chuyển chuột để xem kính lúp và đường căn chỉnh.
- `Esc`: hủy lần chụp hiện tại.
- `Enter`: chụp toàn bộ desktop ảo, kể cả khi có nhiều màn hình.
- `Space`: chụp cửa sổ dưới con trỏ. Khi con trỏ ở vùng nền, phím này chụp toàn bộ desktop ảo.
- Ảnh sau khi chụp được sao chép vào clipboard nếu clipboard khả dụng. Bấm **Ghim** để ghim ảnh ngay hoặc bấm phần còn lại của thông báo để mở editor.

#### Chụp có hẹn giờ

Menu khay → **Chụp sau** → chọn *3 giây* / *5 giây* / *10 giây*.

Hữu ích khi cần mở menu, chờ tooltip hiện, hoặc chờ animation chạy xong trước khi ảnh được "đóng băng". Phím tắt `Alt+X` luôn chụp ngay lập tức — hẹn giờ là đường chủ động.

#### Ghim ảnh lên màn hình

Bấm **Ghim** trên thông báo kết quả hoặc trong editor để giữ ảnh trong một cửa sổ không viền, luôn nổi trên các cửa sổ khác. Dùng để đối chiếu ảnh tham chiếu với nội dung đang làm.

- Kéo chuột để di chuyển.
- Lăn chuột để đổi độ mờ (25%–100%).
- Nháy đúp, `Esc`, hoặc chuột phải để đóng.

#### Ảnh gần đây

Mỗi lần chụp đều được lưu một bản PNG vào `%APPDATA%\ScreenShotTool\history\`. Menu khay → **Ảnh gần đây** liệt kê 8 ảnh mới nhất; chọn một ảnh để mở lại trong editor. Chỉ giữ **20 ảnh gần nhất** — ảnh cũ hơn tự động bị xóa, nên thư mục không phình ra.

Tính năng này cứu bạn khi lỡ tay chụp đè hoặc đóng editor trước khi lưu. Chọn **Xoá lịch sử ảnh** trong cùng menu để dọn sạch.

### Menu khay hệ thống

| Mục | Tác dụng |
|---|---|
| Chụp màn hình (`Alt+X`) | Chụp ngay |
| Chụp sau | Chụp hẹn giờ 3/5/10 giây |
| Khởi động cùng Windows | Bật/tắt tự chạy khi đăng nhập |
| Mở ảnh… (`Ctrl+O`) | Mở file ảnh có sẵn trong editor |
| Ảnh gần đây | Mở lại ảnh vừa chụp, hoặc xóa lịch sử |
| Kiểm tra cập nhật | Tự tải bản mới và thay thế bản đang chạy |
| Giới thiệu (v…) | Bảng phím tắt và phiên bản |
| Thoát | Thoát hoàn toàn |

Nếu mục khởi động đã bị tắt trong Windows, menu khay sẽ hiển thị trạng thái này. Bật ScreenShotTool trong **Cài đặt → Ứng dụng → Khởi động** để Windows chạy ứng dụng khi bạn đăng nhập. Nếu đổi tên hoặc di chuyển EXE, chọn lại **Khởi động cùng Windows** từ bản đang chạy để cập nhật đường dẫn.

**Nếu phím tắt bị ứng dụng khác chiếm:** ScreenShotTool sẽ **thông báo một lần** qua khay hệ thống và ghi vào log, thay vì im lặng để phím không hoạt động. Bạn vẫn chụp được bằng menu khay, hoặc đổi phím trong **Giới thiệu → Gán phím tắt**.

### Tự cập nhật

Menu khay → **Kiểm tra cập nhật**. Tính năng gọi API công khai của GitHub nên chỉ hoạt động khi kho mã nguồn **công khai**; với kho riêng tư, GitHub trả 404 và ứng dụng báo đúng là "không tìm thấy bản phát hành công khai" — không phải lỗi mạng.

Khi có bản mới, tool hỏi rồi tự tải, thay thế bản cũ và khởi động lại.

Bản native tìm đúng asset `ScreenShotTool-native.exe`. Trình cập nhật kiểm tra tệp tải về và chỉ dọn bản sao lưu sau khi bản mới đã hiện khay hệ thống và xử lý sự kiện. Nếu bản mới không khởi động thành công, trình cập nhật khôi phục bản trước đó. Cần có quyền ghi trong thư mục chứa EXE để cài từ khay.

Từ bản Python **v1.4.6**, chọn **Kiểm tra cập nhật** trong khay hệ thống rồi xác nhận cài đặt. Cả hai dạng cài giữ nguyên đường dẫn EXE.

- Bản EXE một tệp tải `ScreenShotTool.exe` và thay tại chỗ. Nếu thao tác thay tệp thất bại, trình cập nhật khởi động lại bản cũ. Sau khi thay tệp thành công, trình cập nhật cũ không có bản sao để khôi phục nếu EXE mới không mở được.
- Bản cài dạng thư mục tải ZIP, thay EXE và `_internal`, đồng thời giữ các tệp cạnh EXE. Trình cập nhật giữ bản cũ đến khi bản mới xác nhận khay hệ thống đã sẵn sàng. Nếu bản mới thoát trước khi xác nhận, trình cập nhật khôi phục bản cũ.

Nếu bản Python lưu cấu hình portable và lịch sử ảnh trong `_internal`, bản native chép các tệp đó ra cạnh EXE trước khi xác nhận cập nhật. Nếu dữ liệu trùng tên có nội dung khác hoặc chỉ tìm thấy lịch sử trong `_internal`, bản native lưu dữ liệu cũ vào thư mục `ScreenShotTool-legacy-data-…` cạnh EXE. Nếu bản Python dùng lịch sử trong `%APPDATA%\ScreenShotTool\history` và bản native đang dùng cấu hình cạnh EXE, có thể mở ảnh từ thư mục lịch sử cũ bằng **Mở ảnh…**.

Trình cập nhật dạng thư mục của v1.4.2–v1.4.3 đổi tên toàn bộ thư mục cài cũ thành `<thư mục cài>.old`. Nếu từng đặt dữ liệu portable hoặc tệp cá nhân trong đó, có thể tìm lại chúng trong thư mục `.old` cùng cấp.

Nếu dùng bản Python cũ hoặc đang chạy từ mã nguồn, có thể chuyển thủ công. Thoát bản đang chạy, tải `ScreenShotTool-native.exe` rồi mở bản mới. Với bản portable, đặt EXE mới cùng thư mục với `ScreenShotTool_config.json` và thư mục `history` nếu có. Nếu lần khởi động trước đây dùng đường dẫn EXE cũ, bật lại **Khởi động cùng Windows** trong khay của bản mới.

### Chỉnh sửa ảnh

Editor hỗ trợ các công cụ:

- **Chọn**: chọn, kéo di chuyển annotation; `Ctrl+click` chọn nhiều object; kéo marquee để chọn nhóm; `Ctrl+A` chọn tất cả.
- **Cắt**: kéo vùng cần giữ, nhấn `Enter` để xác nhận hoặc `Esc` để hủy.
- **Xóa**: xóa pixel nền trong vùng kéo chọn nhưng giữ annotation trong model.
- **Bút** và **Dạ quang**: vẽ tự do với độ dày và màu đang chọn. Bấm rồi thả mà không kéo sẽ để lại một chấm tròn.
- **Chữ nhật**, **Oval**, **Mũi tên**: thêm hình chú thích; giữ `Shift` khi vẽ oval để tạo hình tròn.
- **Văn bản**: click vào ảnh để nhập chữ; double-click văn bản trong chế độ Chọn để sửa.
- **Làm mờ**: kéo vùng cần làm mờ.

Trong bản native, khi trỏ lên ảnh với công cụ **Chữ nhật**, **Oval** hoặc **Mũi tên**, vòng quanh con trỏ cho thấy độ dày nét đang chọn. Công cụ **Văn bản** hiển thị khung ở vị trí sẽ đặt chữ. Khi nhập, khung điều chỉnh theo nội dung. Mục **Màu sắc** hiển thị một ô mẫu cập nhật theo màu đang chọn.

Các thao tác khác trên toolbar gồm đổi màu, đổi độ dày nét, bật nền chữ, zoom, lật ngang/dọc và xoay trái/phải 90 độ.

### Phím tắt editor

| Phím tắt | Tác vụ |
|---|---|
| `Ctrl+Z` | Hoàn tác (giữ tới **200 bước**, chỉ giới hạn bởi bộ nhớ) |
| `Ctrl+Y` | Làm lại |
| `Ctrl+C` | Sao chép ảnh kết quả vào clipboard |
| `Ctrl+S` | Lưu ảnh PNG / WebP / JPEG / BMP |
| `Ctrl+O` | Mở một file ảnh khác |
| `Ctrl+0` | Thu phóng vừa khung |
| `Delete` | Xóa annotation đang chọn |
| Mũi tên | Di chuyển object hoặc nhóm 1 pixel |
| `Shift` + Mũi tên | Di chuyển object hoặc nhóm 10 pixel |
| `Enter` | Xác nhận crop |
| `Esc` | Bỏ chọn hoặc hủy overlay/chỉnh sửa |

Có thể thay đổi phím tắt trong **Giới thiệu → Gán phím tắt**. Tổ hợp phím được kiểm tra trùng lặp trước khi lưu.

### Hoàn tác

Undo/redo dùng **copy-on-write**: mỗi bước lưu một ảnh chụp trạng thái, nhưng các bước chỉ thay đổi annotation thì dùng chung một ảnh gốc, nên một bước gần như không tốn bộ nhớ. Nhờ vậy giới hạn được nâng lên **200 bước** (trước là 50) mà dung lượng vẫn thấp — đo trên ảnh 4K, 31 bước chỉ tốn 31.6 MB thay vì 261 MB.

Hai bảo đảm quan trọng:

- **Bản gốc luôn được giữ.** Khi lịch sử đầy, tool bỏ bước cũ thứ nhì chứ không bỏ bản gốc, nên hoàn tác hết cỡ luôn quay về đúng ảnh lúc mở — không có chuyện object vẽ trước đó "biến mất".
- **Trạng thái đang hiển thị không bao giờ bị cắt.** Bộ nhớ có ngân sách riêng (192 MB); chạm ngưỡng thì bỏ bớt bước cũ chứ không bỏ bước bạn đang xem.

### Lưu và chia sẻ

- Nhấn **Copy** trong editor để đưa ảnh vào clipboard dưới dạng PNG và DIB.
- Nhấn **Lưu** để xuất **PNG**, **WebP**, **JPEG** hoặc **BMP** — đuôi file bạn chọn quyết định định dạng.
  - **WebP** lưu không mất dữ liệu và giữ trong suốt; ảnh chụp màn hình thường nhỏ hơn PNG khoảng 90%, rất tiện khi gửi qua chat hoặc email.
  - **JPEG** và **BMP** không có kênh trong suốt, nên vùng trong suốt được trộn lên nền trắng thay vì thành màu đen.
- Mở lại ảnh có sẵn bằng **Ctrl+O** hoặc menu khay → **Mở ảnh…**.
- Sau khi lật/xoay, annotation được cập nhật theo ảnh và vẫn có thể chọn/di chuyển. Text có thể được rasterize thành bitmap sau một số phép biến đổi.

Khi mở ảnh, editor tự thu phóng **vừa khung** (không bao giờ phóng to ảnh nhỏ hơn khung). Nút `⤢` hoặc `Ctrl+0` để vừa lại khung bất cứ lúc nào.

## Giao diện

Bản native dùng WinForms cho editor, hộp thoại và menu khay. Bản Python dùng bộ thành phần Tkinter tùy chỉnh trong các tệp sau.

| File | Nội dung |
|---|---|
| `ui_theme.py` | Token thiết kế (màu, khoảng cách, bo góc, font, glyph), engine style cho ttk, và hai bảng màu tối/sáng |
| `ui_widgets.py` | Bộ component tự vẽ trên Canvas: nút, segmented control, slider, switch, color swatch, status bar... để có bo tròn và trạng thái hover/pressed/disabled |
| `ui_capture.py` | Lớp phủ chụp màn hình và toast kết quả |
| `ui_dialogs.py` | Dialog thông tin, phím tắt và hướng dẫn |
| `ui_extras.py` | Lịch sử ảnh gần đây và cửa sổ ghim ảnh nổi |
| `ui_editor_io.py` | Mở/lưu/xuất ảnh của editor (mixin tách riêng) |
| `ui_updates.py` | Kiểm tra, tải và thay thế bản mới |

Editor dùng bố cục ba vùng: header (thao tác chính), rail dọc bên trái (10 công cụ, có tooltip kèm phím tắt), inspector bên phải (Lịch sử / Nét vẽ / Màu sắc / Văn bản / Thu phóng / Biến đổi), canvas ở giữa và thanh trạng thái ở dưới.

**Responsive:** ở cửa sổ hẹp (dưới 1180px) bảng thuộc tính chuyển thành drawer nổi bên phải thay vì bị ẩn, nên mọi điều khiển vẫn truy cập được ở mọi kích thước cửa sổ (tối thiểu 760×520). Đóng drawer bằng nút ×, phím `Esc`, hoặc click vào canvas; mở lại bằng nút bánh răng trên header.

**Sáng / tối:** mặc định bám theo thiết lập *Chế độ ứng dụng* của Windows. Trong editor, bấm nút **◑** ở góc phải header để đổi ngay — cửa sổ đang mở được dựng lại với bảng màu mới, ảnh, annotation, lịch sử hoàn tác và mức thu phóng đều giữ nguyên. Lựa chọn được lưu lại cho các lần mở sau, và mọi cửa sổ editor đang mở khác cũng đổi theo.

Bảng màu sáng đã được kiểm tra độ tương phản WCAG AA (chữ chính ≥ 4.5:1, chữ phụ ≥ 3:1) bằng test tự động.

## Đóng gói EXE

### Bản native

Cần Windows x64 với .NET Framework 4.8+, một .NET SDK có Roslyn, và Visual Studio Build Tools với workload **Desktop development with C++**. Lần build đầu tải và kiểm tra SHA-256 của gói libwebp chính thức.

```powershell
.\native\Build.ps1
.\dist\native\ScreenShotTool-native.exe
```

EXE chứa codec và thông báo giấy phép libwebp. Thông báo cũng được xuất thành `dist/native/ScreenShotTool-native-LICENSE.txt`. Có thể truyền `-Version 1.5.3` để đặt phiên bản.

### Bản Python

Cấu hình PyInstaller tạo hai gói Windows. Gói chứa OpenCV để nhận diện vùng ảnh và bỏ DLL video FFmpeg.

```powershell
py -3.11 -m pip install -r requirements.txt "pyinstaller>=6.9,<7"
py -3.11 -m PyInstaller --noconfirm --clean ScreenShotTool.spec
```

Bản dạng thư mục nằm trong `dist/ScreenShotTool/`. Bản một tệp nằm ở `dist/ScreenShotTool.exe`.

### Phát hành

Đẩy tag phiên bản để chạy `.github/workflows/release.yml`, hoặc chạy lại workflow từ tab **Actions** với một tag đã có. Workflow kiểm thử đúng commit của tag, build và ký EXE nếu có chứng thư, tạo các gói cập nhật và kiểm tra SHA-256 của tệp đã tải lên trước khi công bố bản phát hành.

Bật `validate_only` khi chạy workflow từ tab **Actions** để kiểm tra gói trên nhánh đã chọn mà chưa công bố.

Để tạo bộ tệp phát hành trong máy, build đúng phiên bản rồi chạy lệnh sau.

```powershell
.\native\Build.ps1 -Version 1.5.3
.\native\PackageRelease.ps1 -Tag v1.5.3
```

Các tệp nằm trong `dist/release/v1.5.3/`. EXE chính, EXE tương thích và EXE trong ZIP có cùng nội dung. `SHA256SUMS.txt` chứa mã kiểm tra của từng tệp phát hành.

## Kiểm thử

```powershell
python -m ruff check .
python -m unittest discover -s tests -v
```

Bộ test gồm **329 test**:

| File | Số test | Nội dung |
|---|---|---|
| `tests/test_transform.py` | 12 | Test gốc, **không chỉnh sửa**, kiểm tra logic biến đổi |
| `tests/test_ui_parity.py` | 86 | Hệ thống thiết kế: token, helper màu, component, hành vi widget |
| `tests/test_ui_smoke.py` | 71 | Tích hợp trên ứng dụng thật: bố cục theo kích thước, đường dẫn sự kiện, wiring dialog, template hoàn tác |
| `tests/test_runtime_paths.py` | 39 | Đường lỗi: config hỏng/thiếu, clipboard khoá, registry, thiếu icon, hotkey bị chiếm |
| `tests/test_ui_features.py` | 61 | Undo copy-on-write + ngân sách bộ nhớ, sàn hoàn tác giữ nguyên bản gốc, fit-to-window, debounce resize, 4 định dạng xuất, lịch sử ảnh, ghim ảnh, đổi theme trực tiếp trong editor + tương phản WCAG, chấm tròn cho bút/dạ quang, bố cục toast |
| `tests/test_updates.py` | 31 | So sánh phiên bản, lý do lỗi (404 / mất mạng / rate limit), callback nền, chọn asset, tải về (không để lại file dở), script thay thế bản cũ |
| `tests/test_tray_regressions.py` | 18 | Chống tái phát 3 lỗi v1.2.0: menu khay crash, "Giới thiệu" không mở, báo sai lỗi mạng |
| `tests/test_multi_monitor.py` | 11 | Toạ độ đa màn hình (gốc âm), snapping cửa sổ, DPI awareness |

Đo độ phủ:

```powershell
python -m coverage run --source=. -m unittest discover -s tests
python -m coverage report --skip-covered --omit="tests/*,_*.py"
```

Ngoài ra `tests/visual_check.py` là script (không phải unittest) chụp ảnh giao diện ở nhiều kích thước cửa sổ để kiểm tra bằng mắt.

Bản native có bài kiểm tra cài đặt, chụp và chỉnh sửa qua `.\native\Build.ps1 -AppSmoke -CaptureSmoke -EditorSmoke`. Để kiểm tra khởi động, cập nhật và khôi phục trong thư mục tạm, chạy `python tests/verify_native.py dist/native/ScreenShotTool-native.exe` trên Windows có `pywin32`. Truyền thêm `--legacy đường-dẫn-đến-EXE-Python` để đo thời gian tới khay, bộ nhớ và CPU khi chạy nền của hai bản.

`-CaptureSmoke` mô phỏng hai bố cục màn hình đặt lệch nhau với tỉ lệ 100% và 150%, 125% và 175%. Bài kiểm tra dùng cửa sổ Win32 thật để đối chiếu gốc tọa độ âm, kích thước lớp phủ khi nhận thông báo đổi DPI và từng pixel khi kéo qua ranh giới màn hình. Bài kiểm tra cũng xác nhận kết quả của Enter, Space và Esc trong hai bố cục.

Báo cáo kiểm định độc lập (đợt cải tổ giao diện, tài liệu lịch sử): [`docs/REDESIGN_VERIFICATION.md`](docs/REDESIGN_VERIFICATION.md).

## Lịch sử phiên bản

Xem [`CHANGELOG.md`](CHANGELOG.md) để có danh sách đầy đủ — mỗi bản ghi rõ phần **Thêm mới / Thay đổi / Sửa lỗi** và liên kết so sánh trên GitHub.

| Phiên bản | Thay đổi chính |
|---|---|
| **v1.4.6** | Kiểm tra tự cập nhật từ v1.4.5 |
| **v1.4.5** | Giảm bộ nhớ sau khi chụp, tăng tốc chỉnh chú thích, thu nhỏ gói tải và sửa lỗi DLL khi khởi động lại sau cập nhật |
| **v1.4.4** | Khôi phục bản cài khi cập nhật lỗi, sửa phím chụp và phím tắt khi mở nhiều ảnh |
| **v1.4.3** | Hộp thoại Giới thiệu thêm link GitHub bấm được |
| **v1.4.2** | Sửa lỗi DLL sau cập nhật bằng cách chuyển sang dạng thư mục app (onedir); file exe 1 file chỉ còn làm cầu nối cho bản cũ cập nhật lên |
| **v1.4.1** | Tone nâu theo màu icon thay cho tone xanh; sửa Ctrl+Z hoàn tác 2 bước, phím editor F/Delete làm editor không mở được, lỗi sau bước chụp kẹt chế độ chụp, chụp hẹn giờ không hủy được, tải cập nhật không kiểm tra file đủ không |
| **v1.4.0** | Toast không còn lệch nút Ghim; tự tải và thay thế bản cũ khi cập nhật; bút/dạ quang bấm một lần vẽ được chấm tròn; hoàn tác không còn mất object khi vượt giới hạn (nâng lên 200 bước và giữ bản gốc) |
| v1.3.0 | Đổi giao diện sáng/tối ngay trong editor; sửa hộp thoại Giới thiệu không hiện khi mở từ khay |
| v1.2.1 | Sửa menu khay bị lỗi, mục "Giới thiệu" không mở, và thông báo sai lỗi mạng khi kiểm tra cập nhật |
| v1.2.0 | Toast kết quả, ghim ảnh nổi, ảnh gần đây, phím tắt tuỳ chỉnh |
| v1.1.1 | Ký số tuỳ chọn trong workflow phát hành |
| v1.1.0 | Bộ widget tự vẽ, giao diện tối/sáng, inspector dạng drawer, chụp hẹn giờ, kiểm tra cập nhật |
| v1.0.0 | Bản phát hành đầu tiên |

## Phụ thuộc và giới hạn

- Bản native nhận diện cửa sổ qua API Windows và nhận diện thêm các vùng giao diện qua xử lý ảnh. Bản Python thực hiện phần nhận diện vùng giao diện bằng OpenCV và NumPy.

  Phần **số học** của snapping đa màn hình (trục toạ độ âm khi màn hình phụ nằm bên trái/trên) đã được test trong `tests/test_multi_monitor.py`. Phần **chưa ai kiểm chứng trên phần cứng thật**: hai màn hình ở tỉ lệ DPI khác nhau (ví dụ laptop 150% + màn ngoài 100%). Nếu bạn gặp lỗi lệch vùng chọn ở cấu hình đó, hãy báo kèm thông tin DPI. Clipboard bị khoá bởi ứng dụng khác, UAC và cửa sổ DRM cũng chưa được kiểm thử thủ công.
- EXE chưa được ký số, vì vậy Windows SmartScreen có thể cảnh báo. Xem mục **Chữ ký số** bên dưới để biết cách xử lý và cách bật ký tự động.
- Khi biến đổi riêng lẻ, text annotation có thể trở thành bitmap và không còn sửa nội dung như text vector.

## Cấu hình và log

| Đường dẫn | Nội dung |
|---|---|
| `%APPDATA%\ScreenShotTool\ScreenShotTool_config.json` | Cấu hình (màu, độ dày, phím tắt, giao diện sáng/tối) |
| `%APPDATA%\ScreenShotTool\ScreenShotTool.log` | Log, tự cắt vòng ở ~1 MB |
| `%APPDATA%\ScreenShotTool\history\` | 20 ảnh chụp gần nhất (tự tạo khi chụp lần đầu) |
| `.sst-native-update-…` cạnh EXE native | Tệp tạm phục vụ thay thế EXE và khôi phục khi cập nhật |

File cấu hình đọc được cả khi có BOM UTF-8 (Notepad và PowerShell đều ghi BOM), nên sửa tay bằng Notepad không làm mất cài đặt.

Menu khay → **Ảnh gần đây** → **Xoá lịch sử ảnh** để dọn thư mục `history\` bất cứ lúc nào.

Ghi cấu hình là **nguyên tử**: ghi file tạm rồi đổi tên, nên mất điện giữa lúc ghi không làm hỏng file.

**Bản portable:** nếu có file `ScreenShotTool_config.json` nằm **cạnh file EXE**, bản đó được ưu tiên và cài đặt được giữ luôn cạnh EXE — tiện mang theo USB. Không có thì dùng `%APPDATA%`. Cấu hình cũ đặt cạnh file EXE hoặc trong thư mục làm việc vẫn được đọc khi nâng cấp, nên không mất cài đặt.

## Giấy phép

[MIT](LICENSE). [Thông báo giấy phép libwebp](native/EditorWebPLicense.txt).

## Đóng góp

Xem [`CONTRIBUTING.md`](CONTRIBUTING.md). Tóm tắt: chạy `ruff` và toàn bộ test trước khi gửi PR, comment bằng tiếng Anh, chuỗi hiển thị bằng tiếng Việt. Phần logic vẽ/transform được khoá bởi `tests/test_transform.py` — không sửa test đó để code chạy qua.

## Chữ ký số và SmartScreen

### Nếu bạn tải và chạy

Bản phát hành hiện **chưa được ký số**, nên lần chạy đầu Windows SmartScreen có thể hiện: *"Windows protected your PC"*.

Cách chạy:

1. Bấm **More info**
2. Bấm **Run anyway**

Sau lần chạy đầu, Windows ghi nhớ file đó và không hỏi lại (trừ khi file thay đổi).

Muốn chắc chắn file tải về không bị chỉnh sửa trên đường truyền, mỗi Release có kèm file `SHA256SUMS.txt`:

```powershell
Get-FileHash .\ScreenShotTool.exe -Algorithm SHA256
# so với nội dung SHA256SUMS.txt trong cùng Release
```

### Bật ký số tự động

Workflow phát hành đã có bước ký sẵn. Nó **tự bỏ qua** khi chưa có chứng chỉ, và **tự bật** khi bạn thêm hai secret vào repository:

| Secret | Nội dung |
|---|---|
| `SIGNING_CERT_BASE64` | Nội dung file `.pfx` mã hoá base64 |
| `SIGNING_CERT_PASSWORD` | Mật khẩu của file `.pfx` |

Tạo chuỗi base64:

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes("chungchi.pfx")) | Set-Clipboard
```

Thêm secret bằng giao diện GitHub (Settings → Secrets and variables → Actions) hoặc:

```powershell
gh secret set SIGNING_CERT_BASE64 --repo btanh258/ScreenShotTool < cert.b64
gh secret set SIGNING_CERT_PASSWORD --repo btanh258/ScreenShotTool
```

Sau đó mọi Release đều được ký và kiểm tra chữ ký hợp lệ trước khi phát hành.

### Về việc mua chứng chỉ

Không có cách nào để bản phát hành miễn phí hết cảnh báo SmartScreen. Danh tiếng SmartScreen được tích luỹ theo **chứng chỉ**, không theo file: một chứng chỉ mới vẫn bị cảnh báo cho tới khi có đủ lượt tải. Chứng chỉ EV được nhiều nơi quảng cáo là bỏ qua giai đoạn đó, nhưng cần xác minh với nhà cung cấp tại thời điểm mua.

Chứng chỉ EV cần **xác minh doanh nghiệp** (giấy phép kinh doanh), nên cá nhân thường không mua được. Chứng chỉ OV dành cho cá nhân có thể mua nhưng đắt hơn giá trị một công cụ nội bộ nhỏ. Đây là lý do dự án chọn cách **công bố rõ là chưa ký** thay vì ký bằng chứng chỉ tự tạo — chứng chỉ tự tạo còn tệ hơn không ký, vì nó làm cảnh báo trông đáng ngại hơn.

Điều thực sự giúp người dùng tin tưởng ở đây là mã nguồn mở và CI công khai: họ đọc được code, thấy test chạy.



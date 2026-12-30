<div align="center">

<img src="assets/logo.svg" alt="Logo Gõ Rush" width="128" height="128">

# Gõ Rush

Bộ gõ tiếng Việt cho Windows và macOS, viết bằng Rust.<br>
Hỗ trợ Telex, VNI và nhận diện từ tiếng Anh theo ngữ cảnh.

![Giấy phép MIT](https://img.shields.io/badge/license-MIT-1B5FD0)
![Windows: beta](https://img.shields.io/badge/Windows-beta-E24E16)
![macOS: beta](https://img.shields.io/badge/macOS-beta-E24E16)

<img src="assets/demo.svg" alt="Gõ “mai minhf review code nhes” ra “mai mình review code nhé”" width="640">

</div>

Khi gõ Telex, nhiều từ tiếng Anh bị biến thành chữ có dấu: `this` thành "thí", `been` thành "bên". Gõ Rush dùng từ điển và các từ
đứng trước để quyết định giữ từ tiếng Anh hay chuyển thành tiếng Việt, nên ít phải chuyển chế độ khi viết lẫn hai thứ tiếng.

> [!NOTE]
> Gõ Rush đang trong giai đoạn thử nghiệm. Nếu gặp lỗi, bạn có thể [tạo issue](https://github.com/vinhhd227/go-rush/issues).

## Cài đặt

Tải bản mới nhất ở trang [Releases](https://github.com/vinhhd227/go-rush/releases). Thoát bộ gõ khác trước khi mở Gõ Rush.

### Windows 10, 11 (64-bit)

Giải nén rồi mở `GoRush.exe`, không cần cài đặt. File chưa được ký số nên SmartScreen có thể cảnh báo ở lần mở đầu tiên.

### macOS 13 trở lên (Apple silicon và Intel)

1. Mở file `.dmg`, kéo GoRush vào Applications rồi mở từ đó.
2. App chưa được Apple notarize nên macOS sẽ chặn lần mở đầu tiên. Vào **Cài đặt hệ thống > Quyền riêng tư & Bảo mật**, kéo xuống cuối trang
   và bấm **Vẫn mở** (Open Anyway).
3. Cấp quyền để Gõ Rush nhận phím và gõ chữ: bấm biểu tượng trên thanh menu, chọn **Cho phép…**

> [!IMPORTANT]
> Từ macOS 27.3, khi được hỏi hãy chọn **Ghi đè biện pháp bảo vệ hệ thống** (Override System Protections). Nếu chọn **Chọn ứng dụng**
> (Choose Apps), Gõ Rush sẽ không nhận được phím nào.

Hướng dẫn đầy đủ nằm trong file `Hướng dẫn.txt` kèm theo `.dmg`.

## Tính năng

- Kiểu gõ Telex và VNI, đặt dấu kiểu mới (hoà) hoặc kiểu cũ (hòa).
- Khôi phục từ tiếng Anh dựa trên từ điển và ngữ cảnh.
- Hoàn tác bằng Backspace ngay sau dấu cách khi nhận diện sai từ.
- Ghi nhớ chế độ Việt/Anh theo từng ứng dụng.
- Gõ tắt, nhập và xuất được bảng gõ tắt của UniKey (`ukmacro.txt`).
- Chuyển chế độ bằng `Ctrl+Space`, `Ctrl+Shift` hoặc `Alt+Z`.
- Điều chỉnh tốc độ gửi phím cho terminal, trình duyệt và ứng dụng Electron để hạn chế mất ký tự.
- Giao diện cài đặt native trên cả Windows và macOS.

<div align="center">
<img src="assets/settings-macos.png" alt="Trang Gõ tắt trong cửa sổ cài đặt trên macOS" width="440">
</div>

## Ví dụ

Cùng một chuỗi phím, kết quả tùy vào từ đứng trước:

| Phím nhập | Kết quả |
|---|---|
| `like this` | like this |
| `phongf this nghieemj` | phòng thí nghiệm |
| `I have been here` | I have been here |
| `owr been kia` | ở bên kia |

Một số trường hợp khác:

| Phím nhập | Kết quả | Ghi chú |
|---|---|---|
| `chungs ta push code leen server ddi` | chúng ta push code lên server đi | |
| `expect` | expect | |
| `mussic` | music | Gõ phím dấu hai lần để xóa dấu |
| `kh`, nhấn rồi thả Ctrl, `phas` | khphá | Ctrl dùng để ngắt từ |

Hạn chế hiện tại: từ đứng đầu câu chưa có ngữ cảnh nên vẫn có thể sai, ví dụ `This is` ra "Thí is".

## Hỗ trợ nền tảng

| | Windows | macOS |
|---|:-:|:-:|
| Gõ tiếng Việt, khôi phục tiếng Anh, gõ tắt | ✓ | ✓ |
| Ghi nhớ chế độ theo ứng dụng | ✓ | ✓ |
| Khởi động cùng máy | ✓ | Thêm thủ công trong Cài đặt hệ thống |
| Kiểm tra và cài bản cập nhật | ✓ | ✓ (từ beta 3 trở về trước phải cấp lại quyền một lần) |
| Trang chẩn đoán lỗi gõ | ✓ | Chưa có |

Bản Linux đang làm: đã gõ được qua IBus và có gói `.deb` cho Ubuntu 22.04 và Debian 12 trở lên, chưa có trong bản phát hành và chưa có cửa sổ cài đặt.

Biểu tượng trạng thái: <img src="assets/tray-vi.svg" alt="V màu cam" width="20" height="20"> đang gõ tiếng Việt, <img src="assets/tray-en.svg" alt="E màu xanh" width="20" height="20"> đang gõ tiếng Anh.

File cài đặt:

- Windows: `%APPDATA%\GoRush\settings.toml`
- macOS: `~/Library/Application Support/GoRush/settings.toml`

## Quyền riêng tư

Văn bản được xử lý hoàn toàn trên máy, Gõ Rush không gửi nội dung bạn gõ đi đâu. App chỉ dùng mạng để kiểm tra và tải bản cập nhật,
có thể tắt kiểm tra tự động trong phần cài đặt.

## Phát triển

### Build

Trên macOS và Linux chỉ cần Rust. Trên Windows cần thêm Visual Studio Build Tools (C++ và Windows SDK).

```sh
# macOS: build target/GoRush.app rồi mở
scripts/run-macos.sh
```

```powershell
# Windows: tạo target/release/GoRush.exe
cargo build --release -p gorush-windows
```

Trên macOS nên mở bằng `target/GoRush.app`. Nếu chạy trực tiếp file thực thi từ Terminal, macOS sẽ yêu cầu cấp quyền cho Terminal thay vì
Gõ Rush. Nếu keychain không có chứng chỉ code signing tên `GoRush Signing`, app được ký ad-hoc và mỗi lần build ra bản khác phải xóa Gõ Rush
khỏi danh sách quyền rồi thêm lại. Để tránh việc này, có thể tự tạo một chứng chỉ self-signed cùng tên.

### Cấu trúc dự án

| Thư mục | Nội dung |
|---|---|
| `crates/engine` | Xử lý từng từ: ghép chữ bằng bamboo-core, khôi phục tiếng Anh, gõ tắt, viết hoa đầu câu |
| `crates/app` | Logic dùng chung cho mọi nền tảng, không gọi API của hệ điều hành |
| `crates/windows` | Keyboard hook, gửi phím, khay hệ thống, cửa sổ cài đặt Win32, cập nhật |
| `crates/macos` | Event tap, gửi phím, thanh menu, cửa sổ cài đặt AppKit, cập nhật |
| `crates/linux` | Engine cho IBus |
| `scripts` | Đóng gói, kiểm thử, tạo từ điển |
| `licenses` | Phần viết tay của `THIRD-PARTY.txt` |

Phần nhận diện tiếng Anh theo ngữ cảnh nằm ở [`crates/engine/src/context.rs`](crates/engine/src/context.rs). Để hỗ trợ nền tảng mới, thêm một crate
chuyển phím của hệ điều hành thành `KeyPress` và thực hiện `Reaction` mà `crates/app` trả về.

### Kiểm thử

```sh
cargo test --workspace --exclude gorush-windows    # macOS, Linux
cargo test                                         # Windows
```

Kiểm thử end-to-end gửi phím thật qua Gõ Rush vào một ô nhập liệu. Thoát mọi bộ gõ trước khi chạy và không dùng bàn phím trong lúc đó.

```sh
# macOS
scripts/checks/typing.sh
```

```powershell
# Windows
cargo run --release -p gorush-windows --example typing_check -- target/release/GoRush.exe
```

`scripts/checks/update.sh` (macOS) và `scripts/checks/update.ps1` (Windows) thử quá trình cập nhật với một server giả trên máy.

Trên Windows có thể thêm `box options terminal edge firefox` vào cuối lệnh để chọn nơi kiểm thử. `terminal` cần Windows Terminal và PowerShell 7;
`edge` và `firefox` dùng profile tạm.

Bản Linux được gõ thử trong Docker, trên màn hình ảo X11 và Wayland. Chỉ cần Docker, chạy được từ mọi hệ điều hành:

```sh
docker build -t gorush-linux-check -f scripts/linux/Dockerfile .
docker run --rm gorush-linux-check
```

GitHub Actions chạy các bài gõ thử này trên cả ba hệ mỗi khi đẩy lên `main` và ở mỗi pull request, xem
[check.yml](.github/workflows/check.yml).

Quy trình phát hành: [RELEASING.md](RELEASING.md).

## Cảm ơn

- [bamboo-core](https://github.com/bamboo-vi/bamboo-core): thư viện ghép chữ tiếng Việt.
- [Gõ Nhanh](https://github.com/khaphanspace/gonhanh.org): ý tưởng ban đầu và nhiều test case, lấy từ các issue của người dùng. Gõ Rush là dự án riêng,
  không dùng mã nguồn của Gõ Nhanh.
- [Tatoeba](https://tatoeba.org) và [Wikipedia tiếng Việt](https://vi.wikipedia.org): dữ liệu để tạo từ điển.

## Giấy phép

Mã nguồn theo giấy phép [MIT](LICENSE). Hai file từ điển trong `crates/engine/data` theo CC BY và CC BY-SA, xem
[nguồn dữ liệu](crates/engine/data/README.md). Giấy phép của các thư viện nằm trong [THIRD-PARTY.txt](THIRD-PARTY.txt).

GÕ RUSH {version}
Bộ gõ tiếng Việt cho macOS 13 trở lên, máy Apple silicon và Intel.
Đây là bản thử.

CÀI ĐẶT

1. Thoát các bộ gõ khác (EVKey, OpenKey, Gõ Nhanh, GoTiengViet).
2. Kéo GoRush vào Applications, rồi mở từ thư mục Applications.
   Đừng mở thẳng trong cửa sổ này.
3. macOS báo không kiểm tra được ứng dụng, vì bản thử chưa đăng ký với Apple.
   Bấm Xong (Done), rồi mở Cài đặt hệ thống > Quyền riêng tư & Bảo mật, kéo
   xuống cuối trang, bấm Vẫn mở (Open Anyway). Nút này chỉ hiện khoảng một giờ
   sau lần mở bị chặn. Chỉ làm vậy khi tệp tải từ trang phát hành của Gõ Rush:
   https://github.com/vinhhd227/go-rush/releases
4. Cho phép Gõ Rush nhận phím và gõ chữ: nhấp biểu tượng Gõ Rush trên thanh
   menu, chọn Cho phép…, rồi làm theo bản macOS đang dùng:

   macOS 27.3 trở lên: mục Ghi đè biện pháp bảo vệ hệ thống & ứng dụng
   (System & App Protection Override).
     - Bấm +, chọn GoRush trong Applications.
     - Khi macOS hỏi, chọn "Ghi đè biện pháp bảo vệ hệ thống" (Override System
       Protections). ĐỪNG chọn "Chọn ứng dụng" (Choose Apps): Gõ Rush sẽ không
       nhận được phím nào.
   macOS cũ hơn: mục Trợ năng (Accessibility; macOS 27.0 đến 27.2 là Device
   Control and Data Access). Bật công tắc cạnh Gõ Rush.

   Quyền này cho Gõ Rush điều khiển cả máy. Gõ Rush chỉ dùng để nhận phím và
   gõ chữ; chữ bạn gõ không rời khỏi máy.
5. Chọn bàn phím ABC hoặc U.S. của macOS, đừng chọn bàn phím tiếng Việt.
   Gõ thử: tieengs vieetj ra "tiếng việt".

CÁCH DÙNG

Biểu tượng trên thanh menu:
     V màu cam    đang gõ tiếng Việt
     E màu xanh   đang gõ tiếng Anh
     mờ đi        chưa gõ được, nhấp vào để xem lý do

- Chuyển Việt/Anh: bấm Control+Space (đổi được trong Cài đặt), hoặc nhấp biểu
  tượng rồi chọn Gõ tiếng Việt. Nếu Control+Space lại đổi bàn phím của macOS,
  chọn phím khác trong Cài đặt của Gõ Rush.
- Đổi Telex/VNI, mở Cài đặt, thoát: nhấp biểu tượng.
- Ngắt từ, hoặc giữ nguyên chữ tắt: nhấn rồi thả Control trước khi gõ tiếp.
- App đổi nhầm chữ khi bấm dấu cách: bấm Delete ngay sau đó để lấy lại.
- Mở cùng máy: Cài đặt hệ thống > Cài đặt chung > Mục đăng nhập & Phần mở
  rộng, bấm + rồi chọn GoRush.

LÊN BẢN MỚI

Nhấp biểu tượng, chọn Kiểm tra bản mới… Gõ Rush cũng tự kiểm tra mỗi ngày
(tắt được trong Cài đặt) và luôn hỏi trước khi cập nhật. App tự tải bản mới,
thay bản cũ rồi mở lại; cài đặt của bạn được giữ nguyên.

Sau đó phải cấp lại quyền, vì macOS coi mỗi bản thử là một ứng dụng khác: xóa
Gõ Rush khỏi danh sách ở bước 4 rồi thêm lại. App sẽ nhắc và mở đúng chỗ.

GỠ BỎ

Thoát Gõ Rush, xóa GoRush khỏi Applications và khỏi danh sách quyền ở bước 4.
Cài đặt nằm ở ~/Library/Application Support/GoRush, xóa thư mục này nếu không
dùng nữa.

BÁO LỖI

https://github.com/vinhhd227/go-rush/issues
Xin ghi rõ: bản macOS, ứng dụng đang gõ, kiểu gõ (Telex hay VNI), các phím đã
bấm và chữ hiện ra.

GIẤY PHÉP

Gõ Rush theo giấy phép MIT. Giấy phép của Gõ Rush và của những phần do
người khác làm nằm trong GoRush.app/Contents/Resources: LICENSE, THIRD-PARTY.txt.

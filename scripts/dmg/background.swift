// Vẽ nền cửa sổ của tệp .dmg. Chạy lại khi đổi chữ hay chỗ đặt biểu tượng, rồi commit ảnh:
//
//     swift scripts/dmg/background.swift assets/dmg/background.tiff
//
// Tọa độ tính bằng điểm, gốc ở góc trên trái, phải khớp với scripts/dmg/layout.py.
import AppKit

let size = NSSize(width: 680, height: 500)
let stage: CGFloat = 244
let row: CGFloat = 138
let (app, applications, guide) = (CGFloat(118), CGFloat(358), CGFloat(566))

func color(_ hex: Int) -> NSColor {
    NSColor(srgbRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: 1)
}

func text(_ words: String, _ size: CGFloat, _ weight: NSFont.Weight, _ ink: NSColor, x: CGFloat, y: CGFloat, width: CGFloat, centered: Bool = false) {
    let style = NSMutableParagraphStyle()
    style.alignment = centered ? .center : .left
    (words as NSString).draw(in: NSRect(x: x, y: y, width: width, height: size * 1.5), withAttributes: [
        .font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: ink, .paragraphStyle: style,
    ])
}

/// Một phím như trong logo: mặt phím nổi trên cạnh sẫm hơn
func key(x: CGFloat, y: CGFloat, side: CGFloat, top: NSColor, edge: NSColor) {
    let face = NSRect(x: x - side / 2, y: y - side / 2, width: side, height: side)
    NSGraphicsContext.saveGraphicsState()
    let shadow = NSShadow()
    shadow.shadowColor = NSColor.black.withAlphaComponent(0.35)
    shadow.shadowBlurRadius = 5
    shadow.shadowOffset = NSSize(width: 0, height: -3)
    shadow.set()
    edge.setFill()
    NSBezierPath(roundedRect: face.offsetBy(dx: 0, dy: side * 0.14), xRadius: side * 0.24, yRadius: side * 0.24).fill()
    NSGraphicsContext.restoreGraphicsState()
    top.setFill()
    NSBezierPath(roundedRect: face, xRadius: side * 0.24, yRadius: side * 0.24).fill()
}

func arrow(x: CGFloat, y: CGFloat, side: CGFloat, ink: NSColor) {
    let path = NSBezierPath()
    path.move(to: NSPoint(x: x - side * 0.11, y: y - side * 0.21))
    path.line(to: NSPoint(x: x + side * 0.11, y: y))
    path.line(to: NSPoint(x: x - side * 0.11, y: y + side * 0.21))
    path.lineWidth = side * 0.13
    path.lineCapStyle = .round
    path.lineJoinStyle = .round
    ink.setStroke()
    path.stroke()
}

func paint() {
    color(0xF4F5F6).setFill()
    NSRect(origin: .zero, size: size).fill()
    // Finder tự chọn màu cho tên biểu tượng: macOS 27 viết màu đen, kể cả ở giao diện tối, bản khác có thể viết màu trắng.
    // Màu xanh này đủ tương phản với cả hai (khoảng 4,5), và làm nổi icon app vốn có nền xám.
    color(0x2B70DA).setFill()
    NSRect(x: 0, y: 0, width: size.width, height: stage).fill()

    let white = NSColor.white
    let middle = (app + applications) / 2
    text("Kéo GoRush vào Applications", 18, .semibold, white, x: middle - 200, y: 20, width: 400, centered: true)
    text("Drag GoRush into Applications", 12.5, .medium, white, x: middle - 200, y: 44, width: 400, centered: true)
    text("Cách dùng", 18, .semibold, white, x: guide - 100, y: 20, width: 200, centered: true)
    text("How to use", 12.5, .medium, white, x: guide - 100, y: 44, width: 200, centered: true)
    white.withAlphaComponent(0.28).setFill()
    NSRect(x: (applications + guide) / 2 + 2, y: 26, width: 1, height: stage - 52).fill()

    let (orange, orangeEdge, blue, blueEdge) = (color(0xF0692F), color(0x8E3010), color(0x3478E8), color(0x153F85))
    for i in 0..<3 {
        let x = middle + CGFloat(i - 1) * 36
        key(x: x, y: row - 4, side: 28, top: color(0xFFFDF7), edge: color(0xB4BAC1))
        arrow(x: x, y: row - 4, side: 28, ink: orange)
    }

    let (ink, soft) = (color(0x24282C), color(0x5B626A))
    text("Mở lần đầu", 14, .semibold, ink, x: 36, y: stage + 16, width: 90)
    text("First launch", 11.5, .regular, soft, x: 122, y: stage + 19, width: 200)
    let steps = [
        ("Mở GoRush trong Applications. macOS chặn vì app chưa đăng ký với Apple, bấm “Xong”.",
         "Open GoRush from Applications. macOS blocks it because it is not notarized: click “Done”."),
        ("Vào Cài đặt hệ thống → Quyền riêng tư & Bảo mật, kéo xuống cuối, bấm “Vẫn mở”.",
         "System Settings → Privacy & Security, scroll to the bottom, click “Open Anyway”."),
        ("Bấm biểu tượng Gõ Rush trên thanh menu, chọn “Cho phép…” và thêm GoRush vào danh sách.",
         "Click the Gõ Rush icon in the menu bar, choose “Cho phép…” and add GoRush to the list."),
        ("Khi được hỏi, chọn “Ghi đè biện pháp bảo vệ hệ thống”, không chọn “Chọn ứng dụng”.",
         "When asked, choose “Override System Protections”, not “Choose Apps”."),
    ]
    for (i, (vi, en)) in steps.enumerated() {
        let y = stage + 48 + CGFloat(i) * 50
        let warm = i % 2 == 0
        key(x: 50, y: y + 16, side: 26, top: warm ? orange : blue, edge: warm ? orangeEdge : blueEdge)
        text("\(i + 1)", 13.5, .bold, white, x: 37, y: y + 7, width: 26, centered: true)
        text(vi, 13, .regular, ink, x: 78, y: y, width: 590)
        text(en, 11.5, .regular, soft, x: 78, y: y + 18, width: 590)
    }
}

/// Hai cỡ trong một tệp TIFF: màn hình thường và Retina
let pages = [1, 2].map { scale -> NSBitmapImageRep in
    let page = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width) * scale, pixelsHigh: Int(size.height) * scale, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    page.size = size
    let flipped = NSGraphicsContext(cgContext: NSGraphicsContext(bitmapImageRep: page)!.cgContext, flipped: true)
    NSGraphicsContext.current = flipped
    flipped.cgContext.translateBy(x: 0, y: size.height)
    flipped.cgContext.scaleBy(x: 1, y: -1)
    paint()
    flipped.flushGraphics()
    return page.retagging(with: .sRGB)!
}
let tiff = NSBitmapImageRep.representationOfImageReps(in: pages, using: .tiff, properties: [.compressionMethod: NSBitmapImageRep.TIFFCompression.lzw.rawValue])!
try! tiff.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))

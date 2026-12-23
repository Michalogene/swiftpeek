// Core Image and Core Graphics: QR codes, the one filter apps draw themselves.

/// Pixels, one character per pixel ("1" black, "0" white), row after row.
struct CGImage: Hashable {
    var _pixels: String
    var width: Int
    var height: Int
}

struct CIImage: Hashable {
    var _pixels = ""
    var _side = 0
    var extent = CGRect.zero
    static let empty = CIImage()
    func transformed(by matrix: CGAffineTransform) -> CIImage {
        var out = self
        out.extent = extent.applying(matrix)
        return out
    }
    func transformed(by matrix: CGAffineTransform, highQualityDownsample: Bool) -> CIImage { transformed(by: matrix) }
    func samplingNearest() -> CIImage { self }
    func cropped(to rect: CGRect) -> CIImage { self }
}

class CIContext {
    init() {}
    init(options: Any?) {}
    func createCGImage(_ image: CIImage, from rect: CGRect) -> CGImage? {
        if image._side == 0 { return nil }
        return CGImage(_pixels: image._pixels, width: Int(image.extent.width), height: Int(image.extent.height))
    }
}

class CIFilter {
    var name: String
    var message = Data()
    var correctionLevel = "M"
    static func qrCodeGenerator() -> CIFilter { CIFilter(_name: "CIQRCodeGenerator") }
    init(_name: String) { name = _name }
    init?(name: String) {
        if name != "CIQRCodeGenerator" { return nil }
        self.name = name
    }
    init?(name: String, parameters: [String: Any]?) {
        if name != "CIQRCodeGenerator" { return nil }
        self.name = name
        for (key, value) in parameters ?? [:] { setValue(value, forKey: key) }
    }
    func setDefaults() {}
    func setValue(_ value: Any?, forKey key: String) {
        if key == "inputMessage", let data = value as? Data { message = data }
        if key == "inputCorrectionLevel", let level = value as? String { correctionLevel = level }
    }
    var outputImage: CIImage? {
        let pixels = _qrCode(message, correctionLevel)
        if pixels.isEmpty { return nil }
        let side = Int(Double(pixels.count).squareRoot())
        return CIImage(_pixels: pixels, _side: side, extent: CGRect(x: 0, y: 0, width: side, height: side))
    }
}

// Render the Inkwave launcher at a custom size. Use generate-icons.py for all release formats.
// Usage: swift scripts/generate-icon.swift OUTPUT.png [SIZE]
import AppKit

let arguments = CommandLine.arguments
guard arguments.count >= 2 else {
    FileHandle.standardError.write(Data("Usage: generate-icon.swift OUTPUT.png [SIZE]\n".utf8))
    exit(2)
}
let output = URL(fileURLWithPath: arguments[1])
let size = arguments.count >= 3 ? CGFloat(Double(arguments[2]) ?? 1024) : 1024

guard let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size), pixelsHigh: Int(size),
                                    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
      let context = NSGraphicsContext(bitmapImageRep: bitmap) else {
    FileHandle.standardError.write(Data("Could not create the bitmap.\n".utf8))
    exit(1)
}

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
guard let artwork = NSImage(contentsOf: root.appendingPathComponent("resources/inkwave.svg")) else {
    fatalError("Cannot load the Inkwave artwork")
}
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = context
let edge = (size * 0.82).rounded()
let inset = ((size - edge) / 2).rounded(.down)
artwork.draw(in: NSRect(x: inset, y: inset, width: edge, height: edge))

NSGraphicsContext.restoreGraphicsState()

guard let png = bitmap.representation(using: .png, properties: [:]) else {
    FileHandle.standardError.write(Data("Could not encode the PNG.\n".utf8))
    exit(1)
}
do {
    try png.write(to: output)
} catch {
    FileHandle.standardError.write(Data("Could not write \(output.path): \(error.localizedDescription)\n".utf8))
    exit(1)
}

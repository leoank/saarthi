// Prints a file with WebKit, without a window or a panel: webkit <html> <pdf> <backgrounds: 0|1>.
import AppKit
import WebKit

final class Printer: NSObject, WKNavigationDelegate {
    func webView(_ view: WKWebView, didFinish _: WKNavigation!) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            let info = NSPrintInfo(dictionary: [.jobDisposition: NSPrintInfo.JobDisposition.save, .jobSavingURL: URL(fileURLWithPath: CommandLine.arguments[2])])
            info.paperSize = NSSize(width: 595.3, height: 841.9)
            info.topMargin = 0; info.bottomMargin = 0; info.leftMargin = 0; info.rightMargin = 0
            view.configuration.preferences.shouldPrintBackgrounds = CommandLine.arguments[3] == "1"
            let job = view.printOperation(with: info)
            job.showsPrintPanel = false; job.showsProgressPanel = false
            job.view?.frame = NSRect(x: 0, y: 0, width: 595, height: 842)
            job.runModal(for: self.window, delegate: self, didRun: #selector(self.done), contextInfo: nil)
        }
    }
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 800, height: 1100), styleMask: [], backing: .buffered, defer: true)
    @objc func done(_: NSPrintOperation, ok: Bool, info _: UnsafeMutableRawPointer?) { exit(ok ? 0 : 1) }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let printer = Printer()
let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 800, height: 1100))
view.navigationDelegate = printer
printer.window.contentView = view
let file = URL(fileURLWithPath: CommandLine.arguments[1])
view.loadFileURL(file, allowingReadAccessTo: file.deletingLastPathComponent())
DispatchQueue.main.asyncAfter(deadline: .now() + 25) { exit(2) }
app.run()

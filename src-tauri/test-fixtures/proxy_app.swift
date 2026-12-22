// Standalone, windowless Launch Services probe. Query permission status only.
// No microphone access request, recording, proxy connection or real Codex session.
import AppKit
import AVFoundation

let app = NSApplication.shared
let process = ProcessInfo.processInfo
let keys = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY", "CODEX_CLI_PATH",
            "CODEX_HOME", "http_proxy", "https_proxy", "all_proxy", "no_proxy"]
let output = Bundle.main.executableURL!.deletingLastPathComponent().appendingPathComponent("probe-env.txt")
let status = AVCaptureDevice.authorizationStatus(for: .audio)
let lines = ["pid=\(process.processIdentifier)", "authorizationStatus=\(status.rawValue)"]
    + keys.map { "\($0)=\(process.environment[$0] ?? "")" }
try lines.joined(separator: "\n").write(to: output, atomically: true, encoding: .utf8)
DispatchQueue.main.asyncAfter(deadline: .now() + 20) { app.terminate(nil) }
app.run()

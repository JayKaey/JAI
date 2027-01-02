// What an alarm or a timer of his carries along, and where the app leaves what stands on the lock screen: the same in the app and in its
// second part (`Live.swift`).
import AlarmKit
import Foundation

@available(iOS 26.0, *)
struct Jai: AlarmMetadata {
    /// A timer, and no alarm; and how long it is in all (s), whatever was left of it when it was set anew.
    var timer = false
    var long: Double?
}

/// The next alarms, one after the other, as the app wrote them down last (`alarms.rs`), in the one folder both parts may open. (The signing
/// on the PC names that folder after the app.)
enum Shelf {
    static var file: URL? {
        var app = Bundle.main.bundleIdentifier ?? ""
        if Bundle.main.bundleURL.pathExtension == "appex" { app = app.split(separator: ".").dropLast().joined(separator: ".") }
        return FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: "group." + app)?.appendingPathComponent("next.json")
    }
}

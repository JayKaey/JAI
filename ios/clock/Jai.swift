// What an alarm or a timer of his carries along: the same in the app and in what stands on the lock screen (`Live.swift`).
import AlarmKit

@available(iOS 26.0, *)
struct Jai: AlarmMetadata {
    /// A timer, and no alarm.
    var timer = false
}

// Apple gives its alarms to Swift alone (AlarmKit, since iOS 26): they ring like the Clock's own, through silent mode and every Focus,
// also while the app is closed. This file only hands them on: one call with text in, one answer with text out. What is to ring when, the
// pages and the words are in Rust (`alarms.rs`).
import ActivityKit
import AlarmKit
import Foundation
import SwiftUI
import WidgetKit

private struct Asked: Decodable {
    /// "may" (is it allowed?), "ask" (Sir is asked), "set" (`off` go, `on` come), "pause", "resume", "stop", "snooze" (`id`), "shows" (`next`
    /// stands on the lock screen from now on).
    let what: String
    var next: String?
    var id: UUID?
    var off: [UUID]?
    var on: [Ring]?
}

private struct Ring: Decodable {
    let id: UUID
    let title: String
    /// A moment (s since 1970); or an hour with the days of the week it comes back on (1: Sunday); or so many seconds from now on.
    var at: Double?
    var hour: Int?
    var minute: Int?
    var days: [Int]?
    var secs: Double?
    /// Of a timer: how long it is in all (s).
    var long: Double?
    /// The file of its sound ("": Apple's own), and how long it sleeps on by its second key (s; 0: none).
    let sound: String
    let snooze: Double
    /// The colour of the theme: red, green, blue.
    let colour: [Double]
}

public typealias Told = @convention(c) (UInt, UnsafePointer<CChar>) -> Void

@_cdecl("jai_clock")
public func jaiClock(_ text: UnsafePointer<CChar>, _ to: UInt, _ told: @escaping Told) {
    let text = String(cString: text)
    Task { await answer(text).withCString { told(to, $0) } }
}

/// "rings" as long as one of them rings, "" as soon as none does any more.
@_cdecl("jai_clock_hears")
public func jaiClockHears(_ to: UInt, _ told: @escaping Told) {
    Task {
        let tells = { (all: [Alarm]) in (all.contains { $0.state == .alerting } ? "rings" : "").withCString { told(to, $0) } }
        // (The app may have been opened because one rings.)
        tells((try? AlarmManager.shared.alarms) ?? [])
        for await all in AlarmManager.shared.alarmUpdates { tells(all) }
    }
}

private func answer(_ text: String) async -> String {
    let all = AlarmManager.shared
    var why: [String] = []
    do {
        let asked = try JSONDecoder().decode(Asked.self, from: Data(text.utf8))
        switch asked.what {
        case "ask": _ = try await all.requestAuthorization()
        case "pause": try all.pause(id: asked.id ?? UUID())
        case "resume": try all.resume(id: asked.id ?? UUID())
        case "stop": try all.stop(id: asked.id ?? UUID())
        case "snooze": try all.countdown(id: asked.id ?? UUID())
        case "set":
            for id in asked.off ?? [] { do { try all.cancel(id: id) } catch { why.append("\(error)") } }
            for ring in asked.on ?? [] { do { _ = try await all.schedule(id: ring.id, configuration: made(ring)) } catch { why.append("\(error)") } }
        case "shows":
            guard let shelf = Shelf.file else { why.append("no folder for both"); break }
            try Data((asked.next ?? "[]").utf8).write(to: shelf, options: .atomic)
            WidgetCenter.shared.reloadAllTimelines()
        default: break
        }
    } catch { why.append("\(error)") }
    let may = switch all.authorizationState { case .authorized: "yes"; case .denied: "no"; default: "ask" }
    let stands = ((try? all.alarms) ?? []).map { ["id": $0.id.uuidString.lowercased(), "state": "\($0.state)"] }
    let said = try? JSONSerialization.data(withJSONObject: ["may": may, "alarms": stands, "why": why.joined(separator: "; ")])
    return said.map { String(decoding: $0, as: UTF8.self) } ?? "{}"
}

private func made(_ ring: Ring) -> AlarmManager.AlarmConfiguration<Jai> {
    let week: [Locale.Weekday] = [.sunday, .monday, .tuesday, .wednesday, .thursday, .friday, .saturday]
    let title = LocalizedStringResource(stringLiteral: ring.title)
    let again = AlarmButton(text: ring.secs == nil ? "Snooze" : "Repeat", textColor: .white, systemImageName: ring.secs == nil ? "zzz" : "repeat")
    let second = ring.snooze > 0 ? again : nil
    let alert: AlarmPresentation.Alert
    if #available(iOS 26.1, *) {
        alert = .init(title: title, secondaryButton: second, secondaryButtonBehavior: second == nil ? nil : .countdown)
    } else {
        alert = .init(title: title, stopButton: .init(text: "Stop", textColor: .white, systemImageName: "stop.fill"), secondaryButton: second, secondaryButtonBehavior: second == nil ? nil : .countdown)
    }
    let counts = ring.secs == nil && second == nil ? nil : AlarmPresentation.Countdown(title: title, pauseButton: ring.secs == nil ? nil : .init(text: "Pause", textColor: .white, systemImageName: "pause.fill"))
    let rests = ring.secs == nil ? nil : AlarmPresentation.Paused(title: title, resumeButton: .init(text: "Go on", textColor: .white, systemImageName: "play.fill"))
    let colour = ring.colour.count == 3 ? Color(red: ring.colour[0], green: ring.colour[1], blue: ring.colour[2]) : .yellow
    let attributes = AlarmAttributes(presentation: .init(alert: alert, countdown: counts, paused: rests), metadata: Jai(timer: ring.secs != nil, long: ring.long), tintColor: colour)
    var when: Alarm.Schedule?
    if let hour = ring.hour, let minute = ring.minute {
        let days = (ring.days ?? []).compactMap { (1...7).contains($0) ? week[$0 - 1] : nil }
        when = .relative(.init(time: .init(hour: hour, minute: minute), repeats: days.isEmpty ? .never : .weekly(days)))
    } else if let at = ring.at {
        when = .fixed(Date(timeIntervalSince1970: at))
    }
    return .init(
        countdownDuration: ring.secs == nil && second == nil ? nil : .init(preAlert: ring.secs, postAlert: second == nil ? nil : ring.snooze),
        schedule: when, attributes: attributes, sound: ring.sound.isEmpty ? .default : .named(ring.sound))
}

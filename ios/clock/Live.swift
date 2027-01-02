// What stands of his alarms outside the app: a timer that runs and an alarm that sleeps on, on the lock screen and in the Dynamic Island
// (his look, light drawn on black); and the next alarm as a widget for the lock screen.
import ActivityKit
import AlarmKit
import SwiftUI
import WidgetKit

@main
struct All: WidgetBundle {
    var body: some Widget {
        Live()
        Next()
    }
}

struct Live: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: AlarmAttributes<Jai>.self) { of in
            HStack(spacing: 14) {
                Ring(of: of.state, all: of.attributes.metadata?.long, tint: of.attributes.tintColor).frame(width: 46, height: 46)
                // (While it rings there is nothing left to count.)
                if case .alert = of.state.mode {
                    Text(name(of.attributes)).font(.system(size: 20, weight: .medium)).foregroundStyle(.white).lineLimit(2)
                } else {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(name(of.attributes)).font(.system(size: 13, weight: .medium)).foregroundStyle(.white.opacity(0.7)).lineLimit(1)
                        Left(of: of.state).font(.system(size: 34, weight: .light)).foregroundStyle(.white)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(16)
            .activityBackgroundTint(.black)
        } dynamicIsland: { of in
            DynamicIsland {
                DynamicIslandExpandedRegion(.leading) { Ring(of: of.state, all: of.attributes.metadata?.long, tint: of.attributes.tintColor).frame(width: 44, height: 44).padding(4) }
                DynamicIslandExpandedRegion(.center) { Text(name(of.attributes)).font(.system(size: 14, weight: .medium)).foregroundStyle(.white.opacity(0.7)).lineLimit(1) }
                DynamicIslandExpandedRegion(.trailing) { Left(of: of.state).font(.system(size: 28, weight: .light)).foregroundStyle(of.attributes.tintColor).multilineTextAlignment(.trailing).frame(width: 96, alignment: .trailing) }
            } compactLeading: {
                Image(systemName: sign(of)).foregroundStyle(of.attributes.tintColor)
            } compactTrailing: {
                Left(of: of.state).foregroundStyle(of.attributes.tintColor).multilineTextAlignment(.trailing).frame(maxWidth: 52)
            } minimal: {
                Image(systemName: sign(of)).foregroundStyle(of.attributes.tintColor)
            }
            .keylineTint(of.attributes.tintColor)
        }
    }

    /// It rings (and was only put aside), it is a timer, or an alarm that sleeps on.
    private func sign(_ of: ActivityViewContext<AlarmAttributes<Jai>>) -> String {
        if case .alert = of.state.mode { return "alarm.waves.left.and.right.fill" }
        return of.attributes.metadata?.timer == true ? "timer" : "zzz"
    }

    private func name(_ of: AlarmAttributes<Jai>) -> LocalizedStringResource {
        of.presentation.countdown?.title ?? of.presentation.alert.title
    }
}

/// How long is left, counting by itself.
private struct Left: View {
    let of: AlarmPresentationState
    var body: some View {
        switch of.mode {
        case .countdown(let now): Text(timerInterval: now.startDate...max(now.startDate, now.fireDate), countsDown: true).monospacedDigit()
        case .paused(let now): Text(Duration.seconds(max(0, now.totalCountdownDuration - now.previouslyElapsedDuration)), format: .time(pattern: .minuteSecond)).monospacedDigit()
        default: Text("")
        }
    }
}

/// … and as a ring that empties. `all`: how long the whole of it is, where that is more than what it was set with last.
private struct Ring: View {
    let of: AlarmPresentationState
    let all: Double?
    let tint: Color
    var body: some View {
        switch of.mode {
        case .countdown(let now):
            let ends = max(now.startDate, now.fireDate)
            let began = min(now.startDate.addingTimeInterval(-now.previouslyElapsedDuration), ends.addingTimeInterval(-(all ?? 0)))
            ProgressView(timerInterval: began...ends, countsDown: true, label: {}, currentValueLabel: {}).progressViewStyle(.circular).tint(tint)
        case .paused(let now):
            let left = max(0, now.totalCountdownDuration - now.previouslyElapsedDuration)
            ProgressView(value: left, total: max(1, now.totalCountdownDuration, all ?? 0)).progressViewStyle(.circular).tint(tint.opacity(0.5))
        default: Image(systemName: "alarm").font(.system(size: 26)).foregroundStyle(tint)
        }
    }
}

// ---- the next alarm ----

/// When J.A.I. rings next, below the clock of the lock screen or beside the date above it. A touch opens the page of the alarms.
struct Next: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "next", provider: Comes()) { now in
            Face(of: now.next, known: now.known, seen: now.date).containerBackground(.clear, for: .widget).widgetURL(URL(string: "jai://alarm"))
        }
        .configurationDisplayName("Next alarm")
        .description("When J.A.I. rings next, and what for.")
        .supportedFamilies([.accessoryCircular, .accessoryRectangular, .accessoryInline])
    }
}

/// An alarm that comes: when, its label, and what it rings before.
private struct Coming: Decodable {
    let at: Double
    let name: String
    let what: String
    var date: Date { Date(timeIntervalSince1970: at) }
}

private struct Moment: TimelineEntry {
    let date: Date
    let next: Coming?
    /// The app has said what is set. (Before its first word nobody knows, and "none" might be a lie.)
    var known = true
}

/// One after the other: as soon as one has rung, the next stands there, while the app sleeps. (The app tells the phone when they are others.)
private struct Comes: TimelineProvider {
    func placeholder(in _: Context) -> Moment { Moment(date: .now, next: Coming(at: Date.now.timeIntervalSince1970 + 3600, name: "", what: "")) }
    func getSnapshot(in _: Context, completion: @escaping (Moment) -> Void) { completion(all()[0]) }
    func getTimeline(in _: Context, completion: @escaping (Timeline<Moment>) -> Void) { completion(Timeline(entries: all(), policy: .never)) }

    private func all() -> [Moment] {
        guard let file = Shelf.file, let said = try? Data(contentsOf: file), let kept = try? JSONDecoder().decode([Coming].self, from: said) else {
            return [Moment(date: .now, next: nil, known: false)]
        }
        var (moments, from): ([Moment], Date) = ([], .now)
        for one in kept where one.date > from {
            moments.append(Moment(date: from, next: one))
            from = one.date
        }
        return moments + [Moment(date: from, next: nil)]
    }
}

private struct Face: View {
    let of: Coming?
    let known: Bool
    let seen: Date
    @Environment(\.widgetFamily) private var family

    var body: some View {
        switch family {
        case .accessoryInline:
            Label(of != nil ? "\(day("EEE")) \(hour)" : known ? "No alarm" : "Open J.A.I.", systemImage: "alarm")
        case .accessoryCircular:
            ZStack {
                AccessoryWidgetBackground()
                VStack(spacing: 0) {
                    Image(systemName: "alarm.fill").font(.system(size: 12, weight: .semibold)).widgetAccentable()
                    Text(of != nil ? hour : known ? "Off" : "–").font(.system(size: 17, weight: .semibold)).monospacedDigit().minimumScaleFactor(0.7)
                    if of != nil { Text(day("EEE")).font(.system(size: 10, weight: .medium)) }
                }
                .padding(4)
            }
        default:
            VStack(alignment: .leading, spacing: 1) {
                Label(of.map { $0.name.isEmpty ? "Alarm" : $0.name } ?? "Alarm", systemImage: "alarm.fill").font(.system(size: 13, weight: .semibold)).lineLimit(1).widgetAccentable()
                Text(of != nil ? "\(day("EEEE")) \(hour)" : known ? "None set" : "Open J.A.I.").font(.system(size: 17, weight: .semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
                if let what = of?.what, !what.isEmpty { Text(what).font(.system(size: 13)).lineLimit(1).privacySensitive() }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var hour: String { said("HH:mm") }

    /// The day of the week; of one that is a week away or more, the date.
    private func day(_ how: String) -> String {
        said(of.map { $0.date.timeIntervalSince(seen) > 6 * 86_400 } == true ? "d MMM" : how)
    }

    private func said(_ how: String) -> String {
        let writes = DateFormatter()
        writes.locale = Locale(identifier: "en_GB")
        writes.dateFormat = how
        return of.map { writes.string(from: $0.date) } ?? ""
    }
}

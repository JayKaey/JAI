// A timer that runs, and an alarm that sleeps on, on the lock screen and in the Dynamic Island: his look, light drawn on black.
import ActivityKit
import AlarmKit
import SwiftUI
import WidgetKit

@main
struct Live: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: AlarmAttributes<Jai>.self) { of in
            HStack(spacing: 14) {
                Ring(of: of.state, tint: of.attributes.tintColor).frame(width: 46, height: 46)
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
                DynamicIslandExpandedRegion(.leading) { Ring(of: of.state, tint: of.attributes.tintColor).frame(width: 44, height: 44).padding(4) }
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

/// … and as a ring that empties.
private struct Ring: View {
    let of: AlarmPresentationState
    let tint: Color
    var body: some View {
        switch of.mode {
        case .countdown(let now):
            ProgressView(timerInterval: now.startDate.addingTimeInterval(-now.previouslyElapsedDuration)...max(now.startDate, now.fireDate), countsDown: true, label: {}, currentValueLabel: {}).progressViewStyle(.circular).tint(tint)
        case .paused(let now):
            ProgressView(value: max(0, now.totalCountdownDuration - now.previouslyElapsedDuration), total: max(1, now.totalCountdownDuration)).progressViewStyle(.circular).tint(tint.opacity(0.5))
        default: Image(systemName: "alarm").font(.system(size: 26)).foregroundStyle(tint)
        }
    }
}

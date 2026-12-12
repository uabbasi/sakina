import AppKit
import SakinaCore
import SwiftUI

extension HermesExchange {
    @MainActor static func current(_ rhythm: RhythmStore) -> HermesBriefSnapshot? {
        guard let input = rhythm.input, input.enabled,
              let brief = rhythm.brief, brief.facts.contains(where: { $0.source != nil }) else { return nil }
        return HermesBriefSnapshot(example: input.example, prepared: brief.prepared, facts: brief.facts.map(\.sentence))
    }

    @MainActor static func verify(_ snapshot: HermesBriefSnapshot, scope: RhythmInput?, rhythm: RhythmStore, model: AppModel) async -> Bool {
        rhythm.synchronize?(false)
        guard let scope, scope == rhythm.input, snapshot == current(rhythm), let brief = rhythm.brief else { return false }
        if !scope.example {
            if scope.tasks.contains(where: { $0.source == "Sakina Tasks.md" }), !(await model.vaultTasksStillCurrent()) {
                model.refresh()
                return false
            }
            if let used = brief.facts.compactMap(\.note).first {
                let day = DailyRhythm.make(now: brief.prepared, events: scope.events, tasks: scope.tasks, calendarCovered: scope.calendarCovered)
                guard let title = day.next?.title, await model.rhythmPrep(for: title).first == used else {
                    rhythm.synchronize?(true)
                    return false
                }
            }
        }
        rhythm.synchronize?(false)
        return !Task.isCancelled && scope == rhythm.input && snapshot == current(rhythm)
    }
}

@MainActor
struct HermesSharingView: View {
    @ObservedObject var rhythm: RhythmStore
    let model: AppModel
    @State private var profile: URL?
    @State private var review: HermesBriefSnapshot?
    @State private var reviewInput: RhythmInput?
    @State private var message: String?
    @State private var connectorReady = false
    @State private var sharing = false
    @State private var savedFile: URL?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("Share a copy with Hermes Agent", systemImage: "arrow.up.forward.square")
                .font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
            Text("Choose one morning brief for Hermes to read. If Hermes uses a cloud model, its provider can receive the copy.")
                .foregroundStyle(.secondary)
            if let profile {
                LabeledContent("Hermes profile") { Text(verbatim: profile.path).textSelection(.enabled) }
                HStack {
                    Button("Change folder…", action: chooseProfile)
                    Button("Install connector", action: install).disabled(connectorReady)
                        .accessibilityIdentifier("hermes.install")
                }
                if connectorReady {
                    Label("Connector installed", systemImage: "checkmark.circle").foregroundStyle(.tint)
                    Text("Paste this command in Terminal to enable Sakina in this profile. Then start a new Hermes session.")
                    let path = "'" + profile.path.replacingOccurrences(of: "'", with: "'\\''") + "'"
                    let command = "HERMES_HOME=" + path + " hermes plugins enable sakina --no-allow-tool-override"
                    Text(verbatim: command).font(.caption.monospaced()).textSelection(.enabled)
                    Button("Copy enable command") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(command, forType: .string)
                    }.buttonStyle(.borderless)
                }
                Divider()
                if let review {
                    Label(review.example ? "Fictional example brief" : "Your personal brief",
                          systemImage: review.example ? "theatermasks" : "doc.text")
                        .font(.headline)
                    if let prepared = ISO8601DateFormatter().date(from: review.preparedAt) {
                        Text("Prepared " + prepared.formatted(date: .abbreviated, time: .shortened))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    ForEach(Array(review.facts.enumerated()), id: \.offset) { _, fact in
                        Text(verbatim: fact).textSelection(.enabled)
                    }
                    Text("Hermes may send these lines to its AI provider. The file replaces this profile’s previous brief and stays there until you replace or delete it.")
                        .font(.callout).foregroundStyle(.secondary)
                    HStack {
                        Button("Share copy with Hermes") { sharing = true }.buttonStyle(.borderedProminent).disabled(sharing)
                            .accessibilityIdentifier("hermes.share")
                        Button("Cancel") { self.review = nil }
                    }
                } else if HermesExchange.current(rhythm) != nil {
                    Button("Review brief for Hermes", action: prepare)
                        .accessibilityIdentifier("hermes.reviewShare")
                } else {
                    Text("Try the fictional example day in Today, or prepare a brief from a connected source.")
                        .font(.callout).foregroundStyle(.secondary)
                }
            } else {
                Button("Choose Hermes profile…", action: chooseProfile)
                    .accessibilityIdentifier("hermes.profile")
                Text("Choose the folder Hermes uses on this Mac. The usual folder is .hermes in your home folder.")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if let message { Text(verbatim: message).font(.callout).textSelection(.enabled) }
            if let savedFile {
                Button("Show shared copy in Finder") { NSWorkspace.shared.activateFileViewerSelecting([savedFile]) }
                    .buttonStyle(.borderless)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .task(id: sharing) {
            if sharing { await share(); sharing = false }
        }
        .onChange(of: HermesExchange.current(rhythm)) { _, current in
            if let review, review != current { invalidateReview() }
        }
        .onChange(of: rhythm.input) { _, current in
            if review != nil, reviewInput != current { invalidateReview() }
        }
    }

    private func invalidateReview() {
        review = nil
        message = "Today changed. Review the current brief before sharing."
    }

    private func chooseProfile() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.showsHiddenFiles = true
        panel.prompt = "Use This Profile"
        panel.message = "Choose your Hermes profile folder. Sakina installs its connector or saves a brief only when you ask."
        if let home = NSHomeDirectoryForUser(NSUserName()) {
            panel.directoryURL = profile ?? URL(fileURLWithPath: home).appendingPathComponent(".hermes")
        }
        #if SAKINA_UI_TESTING
        if let directory = ProcessInfo.processInfo.environment["SAKINA_HERMES_PROFILE_PARENT"] {
            panel.directoryURL = URL(fileURLWithPath: directory, isDirectory: true)
        }
        #endif
        guard panel.runModal() == .OK, let url = panel.url else { return }
        profile = url
        savedFile = nil
        review = nil
        connectorReady = false
        message = nil
    }

    private func install() {
        guard let profile else { return }
        let access = profile.startAccessingSecurityScopedResource()
        defer { if access { profile.stopAccessingSecurityScopedResource() } }
        do {
            try HermesExchange.install(in: profile)
            connectorReady = true
            message = nil
        } catch { message = error.localizedDescription }
    }

    private func prepare() {
        rhythm.synchronize?(false)
        guard let current = HermesExchange.current(rhythm) else { invalidateReview(); return }
        do {
            _ = try current.encoded()
            reviewInput = rhythm.input
            review = current
            message = nil
        } catch { message = error.localizedDescription }
    }

    private func share() async {
        guard let profile, let review else { return }
        guard await HermesExchange.verify(review, scope: reviewInput, rhythm: rhythm, model: model),
              self.review == review, self.profile == profile else {
            if !Task.isCancelled && self.review != nil { invalidateReview() }
            return
        }
        let access = profile.startAccessingSecurityScopedResource()
        defer { if access { profile.stopAccessingSecurityScopedResource() } }
        do {
            try model.activity.shareWithHermes(review, in: profile)
            self.review = nil
            savedFile = profile.appendingPathComponent(HermesExchange.briefName)
            message = "Brief saved. Once the connector is enabled, ask Hermes “What’s in my Sakina brief?”"
        } catch { message = error.localizedDescription }
    }
}

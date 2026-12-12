import AppKit
import Combine
import SakinaCore
import SwiftUI

@MainActor
struct VaultTodayView: View {
    @ObservedObject var model: AppModel

    var body: some View {
        if let location = model.vaultLocation {
            VStack(alignment: .leading, spacing: 12) {
                Text("Recently edited")
                    .font(.system(size: 25, weight: .regular, design: .serif))
                    .accessibilityAddTraits(.isHeader)
                if let notes = model.recentVaultNotes {
                    if notes.isEmpty {
                        Text("Notes you edit in this vault will appear here.").foregroundStyle(.secondary)
                    }
                    ForEach(notes) { note in
                        Button {
                            model.openRecentVaultNote(note)
                        } label: {
                            HStack(spacing: 10) {
                                Label(note.title, systemImage: "doc.text").lineLimit(1)
                                Spacer(minLength: 8)
                                Text(note.modified, style: .relative)
                                    .font(.caption).foregroundStyle(.secondary)
                                Image(systemName: "arrow.up.right")
                                    .font(.caption).foregroundStyle(.secondary).accessibilityHidden(true)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("recent-note-" + note.title)
                        Divider()
                    }
                } else {
                    ProgressView("Finding recently edited notes…").controlSize(.small)
                }
            }
            .task(id: location) { await model.refreshRecentVaultNotes() }
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
                Task { await model.refreshRecentVaultNotes() }
            }
            .accessibilityIdentifier("today.recentNotes")
        }
    }
}

import SakinaCore
import SwiftUI

struct AIActivityView: View {
    @ObservedObject var activity: AIActivity
    @State private var confirmClear = false
    @State private var inspectedID: UUID?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("AI & cloud activity").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                .accessibilityIdentifier("ai.activity.title")
            if let inspectedID, let entry = activity.entries.first(where: { $0.id == inspectedID }) {
                Button { self.inspectedID = nil } label: { Label("Back to history", systemImage: "arrow.left") }
                    .buttonStyle(.borderless).accessibilityIdentifier("ai.activity.back")
                details(entry)
            } else {
                Text("See the prompts and replies saved on this device, and which services Sakina contacted. Connection entries show the kinds of information sent. Credentials and returned records stay out of those entries.")
                    .font(.callout).foregroundStyle(.secondary)
                if let issue = activity.issue {
                    Label(issue, systemImage: "exclamationmark.triangle")
                    Button("Reload history", action: activity.reload)
                } else if activity.entries.isEmpty {
                    Text("No activity yet.").font(.callout)
                }
                if !activity.entries.isEmpty || activity.issue != nil {
                    Button("Clear activity history…") { confirmClear = true }.accessibilityIdentifier("ai.activity.clear")
                }
                LazyVStack(alignment: .leading, spacing: 8) {
                    ForEach(activity.entries) { entry in
                        Divider()
                        Button { inspectedID = entry.id } label: {
                            HStack {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(entry.purpose).fontWeight(.semibold)
                                    Text([entry.phoneReview?.deviceLabel, entry.provider, entry.model, entry.result].compactMap { $0 }.joined(separator: " · "))
                                        .font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Text(entry.time.formatted(date: .abbreviated, time: .standard))
                                    .font(.caption).foregroundStyle(.secondary)
                                Image(systemName: "doc.text.magnifyingglass")
                            }.contentShape(Rectangle())
                        }.buttonStyle(.plain).accessibilityIdentifier("ai.activity.inspect")
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onAppear { activity.reload() }
        .confirmationDialog("Clear AI and cloud activity on this device?", isPresented: $confirmClear) {
            Button("Clear history", role: .destructive) { inspectedID = nil; activity.clear() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("This removes every saved question, passage, reply and connection entry on this device.")
        }
    }

    private func details(_ entry: AIActivityEntry) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(entry.purpose).font(.headline)
            field("Time", entry.time.formatted(date: .complete, time: .complete), "time")
            field("Provider", entry.provider, "provider")
            field("Model", entry.model, "model")
            field("Duration", entry.duration.map { Duration.seconds($0).formatted(.units(allowed: [.seconds, .milliseconds], width: .abbreviated, maximumUnitCount: 2)) }, "duration")
            field("Outcome", entry.result, "outcome")
            if case .messenger = entry.kind { field("Recipient", entry.source, "recipient") }
            else if entry.source != entry.provider { field("Source", entry.source, "source") }
            if let review = entry.phoneReview {
                field("Reviewed on", review.deviceLabel + " · " + review.deviceID.uuidString.prefix(8), "phone")
                field("Reviewed recipient", review.recipient, "recipient")
                field("Permission", "The paired device confirmed this exact message.", "consent")
            } else if let consent = entry.consent {
                field("Permission", consent == .reviewed ? "You reviewed and sent this message." : "You asked using the Use my ChatGPT setting.", "consent")
            }
            if case .connection(let contact) = entry.kind {
                field("Information sent", contact.dataSent, "dataSent")
            } else if case .messenger = entry.kind {
                field("Reviewed message", entry.request, "request")
            } else if entry.kind == .hermesTool {
                field("Tool request", entry.request, "request")
                field("Tool response", entry.response, "response")
            } else if entry.kind == .hermesBriefExport {
                field("Reviewed file", entry.request, "request")
                Text("You chose this copy for Hermes. Activity inside Hermes is recorded by Hermes according to its settings.")
                    .foregroundStyle(.secondary)
            } else if case .account(let operation) = entry.kind {
                field("Information sent", operation.dataSent, "dataSent")
                Text("Account information and credentials are redacted.").foregroundStyle(.secondary)
            } else if entry.prompt == nil {
                Text("This earlier version saved activity details only.").foregroundStyle(.secondary)
            } else {
                field("Instructions", entry.instructions, "instructions")
                field("Exact prompt", entry.prompt, "prompt")
                field("Exact request body", entry.request, "request")
                field("Response", entry.response, "response")
            }
            field("Details", entry.detail, "detail")
        }.frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private func field(_ title: String, _ value: String?, _ id: String) -> some View {
        if let value {
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                Text(verbatim: value).textSelection(.enabled).accessibilityIdentifier("ai.activity." + id)
            }
        }
    }
}

private extension AIAccountContact {
    var dataSent: String {
        switch self {
        case .signIn: "App registration, requested permissions and sign-in verification"
        case .refresh: "App registration and refresh credential"
        case .models: "Access credential and a request for available models"
        case .signOut: "App registration and credential to revoke"
        }
    }
}

private extension AIActivityEntry {
    var purpose: String {
        switch kind {
        case .messenger(let channel): "Send a reviewed reply to " + channel.rawValue
        case .cloudQuestion: source == "Module help" ? "Discuss a module with ChatGPT" : "Answer a question with ChatGPT"
        case .hermesTool: "Read " + (source?.lowercased() ?? "source data") + " with Hermes"
        case .hermesBriefExport: "Share a reviewed brief with Hermes"
        case .connection(let operation): operation.purpose
        case .localGeneration:
            switch localPurpose {
            case .moduleHelp: "Discuss a Sakina module"
            case .question: "Answer a question about your notes"
            case .coach: "Answer a conversation"
            case .summary: "Summarize a connection update"
            case .welcome: "Answer a welcome question"
            case .shorterPassage: "Find a shorter passage"
            case .hermesSkill: "Run a Hermes skill on the morning brief"
            case .hermesMeeting: "Draft meeting prep with Hermes"
            case nil: "Generate text on this device"
            }
        case .account(.signIn): "Sign in to ChatGPT"
        case .account(.refresh): "Renew ChatGPT access"
        case .account(.models): "Check available models"
        case .account(.signOut): "Sign out of ChatGPT"
        }
    }

    var result: String {
        if case .messenger = kind {
            switch outcome {
            case .unconfirmed: return "Delivery unconfirmed"
            case .failed: return "Stopped before sending"
            case .completed: return "Accepted by messaging service"
            }
        }
        if case .connection = kind {
            switch outcome {
            case .unconfirmed: return "Delivery unconfirmed"
            case .failed: return "Request failed"
            case .completed: return "Response received"
            }
        }
        return switch outcome {
        case .unconfirmed: (kind == .localGeneration || kind == .hermesTool) ? "Completion unconfirmed" : "Delivery unconfirmed"
        case .failed: kind == .cloudQuestion ? "No completed answer · Delivery possible" : "Operation did not complete"
        case .completed: kind == .cloudQuestion ? "Answer received" : "Completed"
        }
    }
}

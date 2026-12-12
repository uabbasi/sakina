import SakinaCore
import SwiftUI

@MainActor
final class NewsDesk: ObservableObject {
    private struct CachedFeed: Codable {
        let headlines: [NewsHeadline]
        let fetchedAt: Date
    }

    @Published private(set) var subscribed: Set<String>
    @Published private(set) var isRefreshing = false
    @Published private(set) var failedSources = 0
    @Published private var cache: [String: CachedFeed] = [:]
    private var refreshTask: Task<Void, Never>?
    private var lastAttempt: Date?
    private let defaults = UserDefaults.standard
    private static let subscriptionsKey = "news.subscriptions"
    private static let cacheKey = "news.recentHeadlines"

    init() {
        let validIDs = NewsSource.catalog.map(\.id)
        subscribed = Set(defaults.stringArray(forKey: Self.subscriptionsKey) ?? []).intersection(validIDs)
        if let data = defaults.data(forKey: Self.cacheKey),
           let stored = try? JSONDecoder().decode([String: CachedFeed].self, from: data) {
            cache = stored.filter { subscribed.contains($0.key) }
        }
    }

    var headlines: [(source: NewsSource, headline: NewsHeadline)] { NewsReader.brief(from: cache.mapValues(\.headlines)) }
    var lastUpdated: Date? { cache.values.map(\.fetchedAt).max() }

    func save(_ selection: Set<String>) {
        let selection = selection.intersection(NewsSource.catalog.map(\.id))
        guard selection != subscribed else { return }
        refreshTask?.cancel()
        refreshTask = nil
        isRefreshing = false
        failedSources = 0
        lastAttempt = nil
        subscribed = selection
        defaults.set(selection.sorted(), forKey: Self.subscriptionsKey)
        cache = cache.filter { selection.contains($0.key) }
        persistCache()
        refreshIfNeeded()
    }

    func refreshIfNeeded() {
        let hasRecentFeeds = subscribed.allSatisfy { id in
            guard let feed = cache[id] else { return false }
            return Date().timeIntervalSince(feed.fetchedAt) < 30 * 60
        }
        guard !hasRecentFeeds, lastAttempt.map({ Date().timeIntervalSince($0) < 30 * 60 }) != true else { return }
        refresh()
    }

    func refresh() {
        guard refreshTask == nil, !subscribed.isEmpty else { return }
        let sources = NewsSource.catalog.filter { subscribed.contains($0.id) }
        isRefreshing = true
        failedSources = 0
        lastAttempt = .now
        refreshTask = Task { [weak self] in
            await withTaskGroup(of: (String, [NewsHeadline]?).self) { group in
                for source in sources {
                    group.addTask { (source.id, try? await NewsReader.fetch(source)) }
                }
                for await (id, headlines) in group {
                    guard !Task.isCancelled, let self else { return }
                    if let headlines { self.cache[id] = .init(headlines: headlines, fetchedAt: .now) }
                    else { self.failedSources += 1 }
                }
            }
            guard !Task.isCancelled, let self else { return }
            persistCache()
            isRefreshing = false
            refreshTask = nil
        }
    }

    private func persistCache() {
        if cache.isEmpty { defaults.removeObject(forKey: Self.cacheKey) }
        else if let data = try? JSONEncoder().encode(cache) { defaults.set(data, forKey: Self.cacheKey) }
    }
}

@MainActor
struct NewsSetupView: View {
    @ObservedObject var desk: NewsDesk
    @State private var isOpen = false

    var body: some View {
        Button(desk.subscribed.isEmpty ? "Choose news sources" : "Manage news sources") {
            isOpen = true
        }
        .buttonStyle(.bordered)
        .accessibilityIdentifier("news.choose-sources")
        .sheet(isPresented: $isOpen) {
            NewsSourcePicker(desk: desk)
        }
    }
}

@MainActor
struct NewsSourcePicker: View {
    @ObservedObject var desk: NewsDesk
    @Environment(\.dismiss) private var dismiss
    @State private var selection: Set<String>

    private let onClose: (() -> Void)?

    init(desk: NewsDesk, onClose: (() -> Void)? = nil) {
        self.onClose = onClose
        self.desk = desk
        _selection = State(initialValue: desk.subscribed)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Choose your news sources").font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
            Text("Pick a few sources or follow a whole topic. Sakina contacts the sources you save to get their public headlines.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            #if os(macOS)
            ModuleHelpButton(moduleID: "news")
            #endif
            Menu("Start with three sources") {
                Button("School & discovery") { selection = ["hechinger", "nasa", "bbc-world"] }
                Button("Campus & the wider world") { selection = ["hechinger", "le-monde", "ars-technica"] }
                Button("Work & the economy") { selection = ["bls", "bbc-world", "techmeme"] }
                Button("Technology in depth") { selection = ["hacker-news", "techmeme", "ars-technica"] }
            }
            .help("Replace the current selection with a mix you can edit before saving.")
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    ForEach(NewsTopic.allCases, content: section)
                }
                .padding(.trailing, 12)
            }
            HStack {
                Text(selection.isEmpty ? "News is optional" : "\(selection.count) selected")
                    .font(.callout).foregroundStyle(.secondary)
                Spacer()
                Button("Cancel") { close() }.keyboardShortcut(.cancelAction)
                Button("Save sources") {
                    desk.save(selection)
                    close()
                }
                .keyboardShortcut(.defaultAction)
                .disabled(selection == desk.subscribed)
                .accessibilityIdentifier("news.save-sources")
            }
        }
        .padding(24)
        #if os(macOS)
        .frame(maxWidth: 600, minHeight: 480, idealHeight: 538)
        #endif
    }

    private func close() {
        if let onClose { onClose() } else { dismiss() }
    }

    private func section(_ topic: NewsTopic) -> some View {
        let sources = NewsSource.catalog.filter { $0.topic == topic }
        let ids = Set(sources.map(\.id))
        let followsTopic = ids.isSubset(of: selection)
        return VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text(topic.rawValue).font(.headline).accessibilityAddTraits(.isHeader)
                Spacer()
                Button(followsTopic ? "Unfollow topic" : "Follow topic") {
                    if followsTopic { selection.subtract(ids) }
                    else { selection.formUnion(ids) }
                }
                .accessibilityLabel((followsTopic ? "Unfollow " : "Follow ") + topic.rawValue)
                .controlSize(.small)
            }
            ForEach(sources) { source in
                Toggle(isOn: Binding(get: { selection.contains(source.id) }, set: { enabled in
                    if enabled { selection.insert(source.id) }
                    else { selection.remove(source.id) }
                })) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(source.name)
                        Text(source.detail).font(.callout).foregroundStyle(.secondary)
                    }
                }
                #if os(macOS)
                .toggleStyle(.checkbox)
                #endif
                .accessibilityIdentifier("news.source." + source.id)
            }
            Divider().padding(.top, 3)
        }
    }
}

@MainActor
struct NewsTodayView: View {
    @ObservedObject var desk: NewsDesk
    let sample: Bool
    @State private var showAll = false

    var body: some View {
        VStack(alignment: .leading, spacing: 11) {
            HStack {
                Text("News brief").font(.system(size: 24, design: .serif)).accessibilityAddTraits(.isHeader)
                Spacer()
                if !desk.subscribed.isEmpty {
                    Button { desk.refresh() } label: { Label("Refresh news", systemImage: "arrow.clockwise").labelStyle(.iconOnly) }
                        .disabled(desk.isRefreshing)
                        .help("Refresh news")
                }
                NewsSetupView(desk: desk)
            }
            if desk.subscribed.isEmpty {
                if sample { example }
                else { Text("A short read from sources you choose.").font(.callout).foregroundStyle(.secondary) }
            } else {
                currentHeadlines
            }
        }
        .onAppear { desk.refreshIfNeeded() }
    }

    @ViewBuilder private var currentHeadlines: some View {
        let stories = desk.headlines
        if desk.isRefreshing {
            HStack(spacing: 7) {
                ProgressView().controlSize(.small)
                Text("Refreshing headlines…")
            }
            .font(.callout).foregroundStyle(.secondary)
        } else if desk.failedSources > 0 {
            Text(stories.isEmpty ? "Headlines couldn’t load. Refresh to try again." : "Some sources couldn’t refresh. Showing available headlines.")
                .font(.callout).foregroundStyle(.secondary)
        } else if let updated = desk.lastUpdated {
            Text(stories.isEmpty ? "No headlines yet." : "Updated \(updated.formatted(.dateTime.month(.abbreviated).day().hour().minute()))")
                .font(.callout).foregroundStyle(.secondary)
        }
        ForEach(Array(stories.prefix(showAll ? stories.count : 3)), id: \.headline.url) { story in
            Divider()
            Link(destination: story.headline.url) {
                HStack(alignment: .firstTextBaseline, spacing: 16) {
                    VStack(alignment: .leading, spacing: 5) {
                        Text(verbatim: story.source.name)
                            .font(.caption.weight(.medium)).foregroundStyle(.secondary)
                        Text(verbatim: story.headline.title)
                            .font(.system(.title3, design: .serif))
                            .foregroundStyle(.primary)
                        if !story.headline.description.isEmpty {
                            Text(verbatim: story.headline.description)
                                .font(.callout).foregroundStyle(.secondary).lineLimit(2)
                        }
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    Image(systemName: "arrow.up.right").font(.caption).foregroundStyle(.secondary)
                        .accessibilityHidden(true)
                }
                .multilineTextAlignment(.leading).padding(.vertical, 5).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(story.headline.title + ", " + story.source.name)
            .accessibilityIdentifier("news.story")
        }
        if stories.count > 3 {
            Button(showAll ? "Show fewer stories" : "Show all \(stories.count) stories") { showAll.toggle() }
                .buttonStyle(.borderless).tint(.primary)
                .accessibilityIdentifier("news.showAll")
        }
    }

    private var example: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text("Fictional headlines for this example day").font(.callout).foregroundStyle(.secondary)
            ForEach(NewsTopic.allCases) { topic in
                Divider()
                VStack(alignment: .leading, spacing: 4) {
                    Text(exampleHeadline(for: topic)).font(.system(.body, design: .serif).weight(.semibold))
                    Text(topic.rawValue).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
    }

    private func exampleHeadline(for topic: NewsTopic) -> String {
        switch topic {
        case .world: "City pilots late-night buses on three routes"
        case .technology: "Local library opens a repair café for old laptops"
        case .science: "High school students measure summer heat block by block"
        case .work: "Community colleges open registration for paid apprenticeships"
        }
    }
}

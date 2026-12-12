import Foundation
import SakinaCore
import SwiftUI

@MainActor
final class CanvasConnection: ObservableObject {
    private(set) var connectionScope = UUID()
    @Published private(set) var connected: Bool
    @Published private(set) var courses: [CanvasCourse] = []
    @Published private(set) var selectedCourse: CanvasCourse?
    @Published private(set) var assignments: [CanvasAssignment] = []
    @Published private(set) var hasLoaded = false
    @Published private(set) var needsCredentialRemoval: Bool
    @Published private(set) var busy = false
    @Published private(set) var message: String?

    private let defaults: UserDefaults
    private let load: (URL) async throws -> CanvasCalendar.Snapshot
    private let key = "canvas.calendar.feed"
    private let connectionKey = "canvas.calendar.connected"
    private let selectionKey = "canvas.calendar.course"
    private let removalKey = "canvas.calendar.pendingRemoval"
    private var snapshot: CanvasCalendar.Snapshot?
    private var loading: Task<Void, Never>?
    private var requestID = UUID()

    init(defaults: UserDefaults = .standard,
         load: @escaping (URL) async throws -> CanvasCalendar.Snapshot = { try await CanvasCalendar.fetch($0) }) {
        self.defaults = defaults
        self.load = load
        let removalPending = defaults.bool(forKey: removalKey)
        needsCredentialRemoval = removalPending
        connected = !removalPending && defaults.bool(forKey: connectionKey)
        if connected, let data = defaults.data(forKey: selectionKey) {
            selectedCourse = try? JSONDecoder().decode(CanvasCourse.self, from: data)
        }
    }

    func connect(feed: String) async {
        guard !busy, !connected, !needsCredentialRemoval, !Task.isCancelled else { return }
        let job = start(feed: feed)
        await withTaskCancellationHandler { await job.value } onCancel: { job.cancel() }
    }

    func select(_ course: CanvasCourse) {
        guard !busy, connected, courses.contains(course), let snapshot else { return }
        selectedCourse = course
        defaults.set(try? JSONEncoder().encode(course), forKey: selectionKey)
        assignments = snapshot.assignments(for: course.id)
        message = assignments.isEmpty ? "No upcoming assignments appear for this course in your Canvas feed." : nil
    }

    func refresh() {
        guard !busy, connected else { return }
        start()
    }

    func disconnect() {
        connectionScope = UUID()
        loading?.cancel()
        loading = nil
        requestID = UUID()
        defaults.set(true, forKey: removalKey)
        needsCredentialRemoval = true
        busy = false
        hasLoaded = false
        snapshot = nil
        courses = []
        assignments = []
        clearConnection()
        do {
            try LocalSecrets.remove(key)
            defaults.removeObject(forKey: removalKey)
            needsCredentialRemoval = false
            message = nil
        } catch {
            message = "Sakina couldn’t delete the saved Canvas link from Keychain. Unlock it and try disconnecting again."
        }
    }

    @discardableResult
    private func start(feed: String? = nil) -> Task<Void, Never> {
        busy = true
        hasLoaded = false
        message = nil
        snapshot = nil
        courses = []
        assignments = []
        let id = UUID()
        requestID = id
        let job = Task {
            defer {
                if requestID == id {
                    busy = false
                    loading = nil
                }
            }
            do {
                try Task.checkCancellation()
                let raw: String
                if let feed { raw = feed }
                else if let data = try LocalSecrets.read(key), let saved = String(data: data, encoding: .utf8) { raw = saved }
                else {
                    clearConnection()
                    message = "Your saved Canvas link is missing. Copy the feed link from Canvas again."
                    return
                }
                let url = try CanvasCalendar.link(raw)
                let updated = try await load(url)
                try Task.checkCancellation()
                if feed != nil {
                    try LocalSecrets.save(Data(url.absoluteString.utf8), account: key)
                    defaults.set(true, forKey: connectionKey)
                    connected = true
                }
                snapshot = updated
                courses = updated.courses
                if let selectedCourse {
                    if let current = courses.first(where: { $0.id == selectedCourse.id }) {
                        self.selectedCourse = current
                        defaults.set(try? JSONEncoder().encode(current), forKey: selectionKey)
                        assignments = updated.assignments(for: current.id)
                        if assignments.isEmpty { message = "No upcoming assignments appear for this course in your Canvas feed." }
                    } else {
                        self.selectedCourse = nil
                        defaults.removeObject(forKey: selectionKey)
                        message = "Your selected course has no assignment dates in this Canvas feed. You can select another course."
                    }
                } else if courses.isEmpty {
                    message = "No courses with dated assignments appear in this Canvas feed yet."
                }
                hasLoaded = true
            } catch {
                if Task.isCancelled { return }
                if let problem = error as? CanvasCalendar.Problem { message = problem.localizedDescription }
                else if error is LocalSecrets.Failure { message = "Sakina couldn’t access the Canvas link in Keychain. Unlock it and try again." }
                else { message = CanvasCalendar.Problem.read.localizedDescription }
            }
        }
        loading = job
        return job
    }

    private func clearConnection() {
        defaults.removeObject(forKey: connectionKey)
        defaults.removeObject(forKey: selectionKey)
        connected = false
        selectedCourse = nil
    }
}

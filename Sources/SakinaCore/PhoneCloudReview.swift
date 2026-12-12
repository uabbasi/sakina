import Foundation

/// A paired phone sees the exact message and destination before it can return this one-use review ID.
public struct PhoneCloudReview: Codable, Sendable {
    public let version: Int
    public let id: UUID
    public let recipient: String
    public let question: String
    public let excerpt: String
    public let message: String

    public init(recipient: String, question: String, excerpt: String) {
        version = 1
        id = UUID()
        self.recipient = recipient
        self.question = question
        self.excerpt = excerpt
        message = ChatGPTPlanInference.reviewedInput(question: question, excerpt: excerpt)
    }
}

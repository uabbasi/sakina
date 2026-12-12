import Foundation

@objc protocol HermesMeetingIPC {
    func perform(_ request: Data, withReply reply: @escaping (Data?) -> Void)
}

enum HermesMeetingService {
    static let identifier = "org.sakina.workspace.hermes-meeting"
    static let limit = 16 * 1024
    static let timeout: TimeInterval = 8
}

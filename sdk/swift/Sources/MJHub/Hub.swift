import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

private final class NoRedirect: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

public struct Hub {
    public enum Failure: Error { case status(Int), missingText }
    private let token: String
    private let port: UInt16
    public init(token: String, port: UInt16 = 3210) {
        self.token = token
        self.port = port
    }

    public func chat(_ model: String, _ prompt: String, allowExternal: Bool = false,
                     group: String = "", strategy: String = "cost", failover: Bool = false) async throws -> String {
        var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/v1/chat/completions")!)
        req.timeoutInterval = 130
        req.httpMethod = "POST"
        req.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let body: [String: Any] = [
            "model": model, "stream": false, "messages": [["role": "user", "content": prompt]],
            "metadata": ["policy_profile": allowExternal ? "external_allowed" : "local_only",
                         "group": group, "strategy": strategy, "failover": failover] as [String: Any]
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, response) = try await URLSession.shared.data(for: req, delegate: NoRedirect())
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else { throw Failure.status(status) }
        let object = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        let choices = object?["choices"] as? [[String: Any]]
        guard let message = choices?.first?["message"] as? [String: Any],
              let text = message["content"] as? String else { throw Failure.missingText }
        return text
    }
}

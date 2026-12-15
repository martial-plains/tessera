// Tessera client for Swift (iOS, macOS). Not compiled by the author: treat it as a starting point.
import Foundation

struct TesseraError: Error { let message: String }

final class Tessera {
    let base: String
    var token: String

    init(base: String, token: String = "") {
        self.base = base.hasSuffix("/") ? String(base.dropLast()) : base
        self.token = token
    }

    func call(_ action: String, _ args: [String: Any]? = nil) async throws -> [String: Any] {
        var req = URLRequest(url: URL(string: "\(base)/api/v1/\(action)")!)
        if !token.isEmpty { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        if let args = args {
            req.httpMethod = "POST"
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = try JSONSerialization.data(withJSONObject: args)
        }
        let (data, resp) = try await URLSession.shared.data(for: req)
        let json = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
        if let code = (resp as? HTTPURLResponse)?.statusCode, code >= 300 {
            throw TesseraError(message: json["error"] as? String ?? "HTTP \(code)")
        }
        return json
    }

    func login(username: String, password: String, name: String = "iOS app") async throws {
        let r = try await call("app_login", ["username": username, "password": password, "name": name])
        token = r["token"] as? String ?? ""
    }

    /// Give this URL to AVPlayer.
    func audioURL(_ id: Int) -> URL { URL(string: "\(base)/audio/\(id)?access_token=\(token)")! }
}

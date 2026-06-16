import Foundation

public enum TicketryMetaCLIError: Error, Equatable {
    case cliNotFound
    case processFailed(Int32)
    case invalidJSON
}

public enum TicketryMetaCLI {
    public static let envVar = "TICKETRY_META_CLI"

    public static func resolveCLIPath() -> String? {
        if let override = ProcessInfo.processInfo.environment[envVar], !override.isEmpty {
            var isDirectory: ObjCBool = false
            if FileManager.default.fileExists(atPath: override, isDirectory: &isDirectory), !isDirectory.boolValue {
                return override
            }
            return nil
        }

        let candidates = [
            "/usr/local/bin/ticketry-meta-cli",
            NSHomeDirectory() + "/.cargo/bin/ticketry-meta-cli",
            NSHomeDirectory() + "/.local/bin/ticketry-meta-cli",
        ]

        for candidate in candidates {
            var isDirectory: ObjCBool = false
            if FileManager.default.fileExists(atPath: candidate, isDirectory: &isDirectory), !isDirectory.boolValue {
                return candidate
            }
        }

        return nil
    }

    public static func readColumns(for path: String, cliPath: String? = nil) throws -> TicketryColumnValues {
        guard let cli = cliPath ?? resolveCLIPath() else {
            throw TicketryMetaCLIError.cliNotFound
        }

        let process = Process()
        process.executableURL = URL(fileURLWithPath: cli)
        process.arguments = [path]

        let stdout = Pipe()
        process.standardOutput = stdout
        process.standardError = Pipe()

        try process.run()
        process.waitUntilExit()

        guard process.terminationStatus == 0 else {
            throw TicketryMetaCLIError.processFailed(process.terminationStatus)
        }

        let data = stdout.fileHandleForReading.readDataToEndOfFile()
        guard let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw TicketryMetaCLIError.invalidJSON
        }

        return TicketryColumnValues(
            status: stringValue(json["status"]),
            assignee: stringValue(json["assignee"]),
            priority: stringValue(json["priority"]),
            labels: stringValue(json["labels"])
        )
    }

    private static func stringValue(_ value: Any?) -> String {
        guard let value else { return "" }
        if let string = value as? String { return string }
        return String(describing: value)
    }
}
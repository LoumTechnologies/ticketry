import Foundation

public enum TicketryFilename {
    public static let ticketSuffixes = [
        ".task.md",
        ".milestone.md",
        ".doc.md",
        ".decision.md",
    ]

    public static func isTicketFile(_ path: String) -> Bool {
        let name = (path as NSString).lastPathComponent
        return ticketSuffixes.contains { name.hasSuffix($0) }
    }
}
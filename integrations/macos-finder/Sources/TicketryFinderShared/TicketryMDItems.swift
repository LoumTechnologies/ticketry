import Foundation

/// Spotlight MDItem keys registered in `Schema/schema.xml`.
public enum TicketryMDItemKey {
    public static let status = "com_ticketry_status"
    public static let assignee = "com_ticketry_assignee"
    public static let priority = "com_ticketry_priority"
    public static let labels = "com_ticketry_labels"

    public static let finderColumnLabels: [String: String] = [
        status: "Ticketry Status",
        assignee: "Ticketry Assignee",
        priority: "Ticketry Priority",
        labels: "Ticketry Labels",
    ]
}

public struct TicketryColumnValues: Equatable, Codable {
    public var status: String
    public var assignee: String
    public var priority: String
    public var labels: String

    public init(status: String = "", assignee: String = "", priority: String = "", labels: String = "") {
        self.status = status
        self.assignee = assignee
        self.priority = priority
        self.labels = labels
    }

    public func asMDItemDictionary() -> [String: String] {
        [
            TicketryMDItemKey.status: status,
            TicketryMDItemKey.assignee: assignee,
            TicketryMDItemKey.priority: priority,
            TicketryMDItemKey.labels: labels,
        ]
    }
}
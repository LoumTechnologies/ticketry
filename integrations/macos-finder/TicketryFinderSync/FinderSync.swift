import Cocoa
import FinderSync
import TicketryFinderShared

/// Finder Sync extension: watches ticket directories and shows a status badge on `.task.md` files.
final class FinderSync: FIFinderSync {
    override init() {
        super.init()

        let home = FileManager.default.homeDirectoryForCurrentUser.path
        FIFinderSyncController.default().directoryURLs = [
            URL(fileURLWithPath: home + "/Documents"),
            URL(fileURLWithPath: home),
        ]
    }

    override func requestBadgeIdentifier(for url: URL) {
        guard TicketryFilename.isTicketFile(url.path) else {
            FIFinderSyncController.default().setBadgeIdentifier("", for: url)
            return
        }

        do {
            let columns = try TicketryMetaCLI.readColumns(for: url.path)
            let badge = badgeIdentifier(for: columns.status)
            FIFinderSyncController.default().setBadgeIdentifier(badge, for: url)
        } catch {
            FIFinderSyncController.default().setBadgeIdentifier("", for: url)
        }
    }

    private func badgeIdentifier(for status: String) -> String {
        switch status {
        case "done":
            return "Done"
        case "in-progress":
            return "InProgress"
        case "blocked":
            return "Blocked"
        case "todo":
            return "Todo"
        default:
            return status.isEmpty ? "" : "Ticket"
        }
    }
}
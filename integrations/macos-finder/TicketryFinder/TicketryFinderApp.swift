import SwiftUI

/// Minimal host application required to embed and sign the Finder Sync extension.
@main
struct TicketryFinderApp: App {
    var body: some Scene {
        WindowGroup {
            VStack(alignment: .leading, spacing: 12) {
                Text("Ticketry Finder Integration")
                    .font(.title2)
                Text("Install the Finder Sync and Metadata Importer bundles, then restart Finder.")
                Text("See integrations/macos-finder/README.md for build and install steps.")
                    .foregroundStyle(.secondary)
            }
            .padding(24)
            .frame(minWidth: 420, minHeight: 180)
        }
    }
}
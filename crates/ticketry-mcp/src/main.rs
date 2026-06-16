/// MCP server for ticketry — speaks JSON-RPC 2.0 over stdin/stdout.
fn main() -> anyhow::Result<()> {
    ticketry_mcp::run()
}

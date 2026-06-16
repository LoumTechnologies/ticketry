import XCTest
@testable import TicketryFinderShared

final class TicketryMetaAttributesTests: XCTestCase {
    func testRecognizesTicketExtensions() {
        XCTAssertTrue(TicketryFilename.isTicketFile("/work/task-1.task.md"))
        XCTAssertTrue(TicketryFilename.isTicketFile("/work/milestone-1.milestone.md"))
        XCTAssertTrue(TicketryFilename.isTicketFile("/work/doc-1.doc.md"))
        XCTAssertTrue(TicketryFilename.isTicketFile("/work/decision-1.decision.md"))
    }

    func testRejectsNonTicketFiles() {
        XCTAssertFalse(TicketryFilename.isTicketFile("/README.md"))
        XCTAssertFalse(TicketryFilename.isTicketFile("/work/task-1.md"))
    }

    func testMDItemMapping() {
        let values = TicketryColumnValues(
            status: "in-progress",
            assignee: "alice",
            priority: "high",
            labels: "backend, urgent"
        )
        let mditems = values.asMDItemDictionary()
        XCTAssertEqual(mditems[TicketryMDItemKey.status], "in-progress")
        XCTAssertEqual(mditems[TicketryMDItemKey.assignee], "alice")
        XCTAssertEqual(mditems[TicketryMDItemKey.priority], "high")
        XCTAssertEqual(mditems[TicketryMDItemKey.labels], "backend, urgent")
    }

    func testFinderColumnLabels() {
        XCTAssertEqual(TicketryMDItemKey.finderColumnLabels[TicketryMDItemKey.status], "Ticketry Status")
        XCTAssertEqual(TicketryMDItemKey.finderColumnLabels[TicketryMDItemKey.assignee], "Ticketry Assignee")
        XCTAssertEqual(TicketryMDItemKey.finderColumnLabels[TicketryMDItemKey.priority], "Ticketry Priority")
        XCTAssertEqual(TicketryMDItemKey.finderColumnLabels[TicketryMDItemKey.labels], "Ticketry Labels")
    }
}
import XCTest
@testable import DictationCore

final class TranscriptTextTests: XCTestCase {
    func testRemovesHesitationsAndRepairsOnlyNearbyPunctuation() {
        let examples = [
            ("Um, send, uh, the link, ooh, tomorrow.", "Send the link tomorrow."),
            ("Uhhh... umm, is it ready, erm?", "Is it ready?"),
            ("First line. Uh.\nOoh, next line.", "First line.\nNext line."),
            ("Use—uh—the café.  Keep  this spacing.", "Use the café.  Keep  this spacing."),
            ("Um, iPhone or eBay?", "iPhone or eBay?"),
            ("বলুন, uh, আবার।", "বলুন আবার।")
        ]
        for (input, expected) in examples {
            XCTAssertEqual(TranscriptText.removingFillers(from: input), expected)
        }
    }

    func testPreservesWordsCompoundsAndLiteralExamples() {
        let text = "Uh-oh. Uh huh. Uh-huh. Oh, I like this album. Say “um” or type `uh`. See um.com."
        XCTAssertEqual(TranscriptText.removingFillers(from: text), text)
    }

    func testAutomaticPasteRemovesLineBreaksAndTerminalControls() {
        let text = TranscriptText.forAutomaticPaste("List files\r\nthen explain\u{1b}the result\n")
        XCTAssertEqual(text, "List files then explain the result")
        XCTAssertTrue(text.unicodeScalars.allSatisfy { !CharacterSet.controlCharacters.contains($0) })
    }

    func testAutomaticPastePreservesPunctuationAndUnicode() {
        XCTAssertEqual(TranscriptText.forAutomaticPaste("Fix ‘café’ — please."), "Fix ‘café’ — please.")
    }
}

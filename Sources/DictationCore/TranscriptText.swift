import Foundation

public enum TranscriptText {
    // Match whole hesitation sounds. Leave compounds, identifiers, quoted
    // words, and acknowledgements such as "uh huh" intact.
    private static let hesitation: NSRegularExpression = {
        let sound = #"(?:u+h+m*|u+m+|o{2,}h+|erm+)(?!\h+(?:huh|oh)\b)(?!\.[\p{L}\p{N}])(?=$|[\s,.;:!?…—–])"#
        let pattern = #"(?<![^\s,;:!?…—–])"# + sound + #"(?:[\h,.;:!?…—–]+"# + sound + #")*"#
        return try! NSRegularExpression(pattern: pattern, options: .caseInsensitive)
    }()

    static func removingFillers(from text: String) -> String {
        let matches = hesitation.matches(in: text, range: NSRange(text.startIndex..., in: text))
        guard !matches.isEmpty else { return text }

        func isPause(_ c: Character) -> Bool {
            (c.isWhitespace && !c.isNewline) || ",…—–".contains(c)
        }

        var output = ""
        var cursor = text.startIndex
        for match in matches {
            guard let range = Range(match.range, in: text) else { continue }
            output.append(contentsOf: text[cursor..<range.lowerBound])
            while let last = output.last, isPause(last) { output.removeLast() }

            let startsSentence = output.last.map { $0.isNewline || ".!?".contains($0) } ?? true
            var rest = text[range.upperBound...]
            while let first = rest.first {
                if rest.hasPrefix("...") { rest = rest.dropFirst(3) }
                else if isPause(first) || (startsSentence && ".!?;:".contains(first)) { rest = rest.dropFirst() }
                else { break }
            }
            if let left = output.last, !left.isNewline, let right = rest.first,
               !right.isNewline, !".!?;:)]}".contains(right) {
                output.append(" ")
            }
            if startsSentence, let first = rest.first, first.isLowercase,
               rest.prefix(while: \.isLetter).allSatisfy(\.isLowercase) {
                output.append(contentsOf: first.uppercased())
                rest = rest.dropFirst()
            }
            cursor = rest.startIndex
        }
        output.append(contentsOf: text[cursor...])
        return output
    }

    public static func forAutomaticPaste(_ text: String) -> String {
        let separators = CharacterSet.controlCharacters.union(.newlines)
        return text.components(separatedBy: separators)
            .filter { !$0.isEmpty }
            .joined(separator: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

import Foundation
import Mustache

/// The generated texts of one language.
struct Texts {
    private struct File: Decodable {
        let translations: [String: Text]
    }

    private struct Text: Decodable {
        let literal: String?
        let template: String?
    }

    private let texts: [String: Text]

    init(language: String) throws {
        let file = Bundle.module.url(forResource: language, withExtension: "json")!
        texts = try JSONDecoder().decode(File.self, from: Data(contentsOf: file)).translations
    }

    /// Returns the text of a message.
    func render(_ message: Translations.Message) throws -> String {
        let text = texts[message.key]!
        guard let template = text.template else { return text.literal! }
        // The texts are not HTML, so values are inserted as they are.
        return try MustacheTemplate(string: "{{% CONTENT_TYPE:TEXT}}" + template)
            .render(message.arguments)
    }
}

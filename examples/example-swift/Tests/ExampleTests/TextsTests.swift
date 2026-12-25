import Testing

@testable import Example

@Test(arguments: [
    ("en", "Inbox", "Hello Zoë & Co, you have 3 new messages."),
    ("de", "Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten."),
    ("fr", "Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages."),
])
func rendersEveryLanguage(language: String, title: String, greeting: String) throws {
    let texts = try Texts(language: language)
    #expect(try texts.render(Translations.inboxTitle()) == title)
    #expect(try texts.render(Translations.inboxGreeting(count: 3, name: "Zoë & Co")) == greeting)
}

@Test func declaresTheArgumentTypes() {
    typealias Greeting = @Sendable (Int, String) -> Translations.Message
    #expect(type(of: Translations.inboxGreeting) == Greeting.self)
}

#include "texts.hpp"

#include <iostream>
#include <type_traits>

static_assert(std::is_same_v<decltype(translations::inbox_greeting),
                             translations::Message(std::int64_t count, std::string name)>);

int main() {
    int failures = 0;
    const auto expect = [&](const std::string& actual, const std::string& expected) {
        if (actual != expected) {
            std::cerr << "got \"" << actual << "\", want \"" << expected << "\"\n";
            ++failures;
        }
    };
    const auto test = [&](const char* language, const char* title, const char* greeting) {
        const Texts texts(language);
        expect(texts.render(translations::inbox_title()), title);
        expect(texts.render(translations::inbox_greeting(3, "Zoë & Co")), greeting);
    };
    test("en", "Inbox", "Hello Zoë & Co, you have 3 new messages.");
    test("de", "Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten.");
    test("fr", "Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages.");
    return failures;
}

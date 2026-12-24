package example

import example.generated.Translations
import kotlin.test.Test
import kotlin.test.assertEquals

class TextsTest {
    @Test
    fun rendersEveryLanguage() {
        for ((language, expected) in mapOf(
            "en" to listOf("Inbox", "Hello Zoë & Co, you have 3 new messages."),
            "de" to listOf("Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten."),
            "fr" to listOf("Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages."),
        )) {
            val messages = listOf(
                Translations.inboxTitle(),
                Translations.inboxGreeting(count = 3, name = "Zoë & Co"),
            )
            assertEquals(expected, messages.map(Texts(language)::render))
        }
    }

    /** The compiler rejects any other arguments. */
    @Test
    fun declaresTheArgumentTypes() {
        Translations::class.java.getMethod("inboxGreeting", Long::class.java, String::class.java)
    }
}

package example;

import static org.junit.jupiter.api.Assertions.assertEquals;

import example.generated.Translations;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;

class TextsTest {
    @ParameterizedTest
    @CsvSource(delimiter = '|', textBlock = """
        en | Inbox              | Hello Zoë & Co, you have 3 new messages.
        de | Posteingang        | Hallo Zoë & Co, du hast 3 neue Nachrichten.
        fr | Boîte de réception | Bonjour Zoë & Co, vous avez 3 nouveaux messages.
        """)
    void rendersEveryLanguage(String language, String title, String greeting) throws Exception {
        var texts = new Texts(language);
        assertEquals(title, texts.render(Translations.inboxTitle()));
        assertEquals(greeting, texts.render(Translations.inboxGreeting(3, "Zoë & Co")));
    }

    /** The compiler rejects any other arguments. */
    @Test
    void declaresTheArgumentTypes() throws Exception {
        Translations.class.getMethod("inboxGreeting", long.class, String.class);
    }
}

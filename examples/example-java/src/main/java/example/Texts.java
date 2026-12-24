package example;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.github.jknack.handlebars.EscapingStrategy;
import com.github.jknack.handlebars.Handlebars;
import example.generated.Translations.Message;
import java.io.IOException;

/** The generated texts of one language. */
public final class Texts {
    // The texts are not HTML, so values are inserted as they are.
    private final Handlebars handlebars = new Handlebars().with(EscapingStrategy.NOOP);
    private final JsonNode texts;

    public Texts(String language) throws IOException {
        var file = Texts.class.getResource("/translations/" + language + ".json");
        texts = new ObjectMapper().readTree(file).get("translations");
    }

    /** Returns the text of a message. */
    public String render(Message message) throws IOException {
        var text = texts.get(message.key());
        if (text.has("literal")) {
            return text.get("literal").asText();
        }
        return handlebars.compileInline(text.get("template").asText()).apply(message.arguments());
    }
}

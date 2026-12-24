package example

import com.github.jknack.handlebars.EscapingStrategy
import com.github.jknack.handlebars.Handlebars
import example.generated.Translations.Message
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** The generated texts of one [language]. */
class Texts(language: String) {
    // The texts are not HTML, so values are inserted as they are.
    private val handlebars = Handlebars().with(EscapingStrategy.NOOP)
    private val texts =
        Texts::class.java.getResource("/translations/$language.json")!!.readText()
            .let(Json::parseToJsonElement)
            .jsonObject.getValue("translations").jsonObject

    /** Returns the text of a message. */
    fun render(message: Message): String {
        val text = texts.getValue(message.key).jsonObject
        text["literal"]?.let { return it.jsonPrimitive.content }
        val template = text.getValue("template").jsonPrimitive.content
        return handlebars.compileInline(template).apply(message.arguments)
    }
}

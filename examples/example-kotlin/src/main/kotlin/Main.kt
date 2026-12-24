package example

import example.generated.Translations

fun main() {
    println(Texts("en").render(Translations.inboxGreeting(count = 3, name = "Ada")))
}

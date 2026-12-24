package example;

import example.generated.Translations;
import java.io.IOException;

public final class Main {
    public static void main(String[] arguments) throws IOException {
        System.out.println(new Texts("en").render(Translations.inboxGreeting(3, "Ada")));
    }
}

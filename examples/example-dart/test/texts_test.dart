import 'package:example/generated/translations.dart' as translations;
import 'package:example/texts.dart';
import 'package:test/test.dart';

typedef Greeting =
    translations.Message Function({required int count, required String name});

void main() {
  for (final (language, title, greeting) in [
    ('en', 'Inbox', 'Hello Zoë & Co, you have 3 new messages.'),
    ('de', 'Posteingang', 'Hallo Zoë & Co, du hast 3 neue Nachrichten.'),
    (
      'fr',
      'Boîte de réception',
      'Bonjour Zoë & Co, vous avez 3 nouveaux messages.',
    ),
  ]) {
    test('renders $language', () {
      final texts = Texts(language);
      expect(texts.render(translations.inboxTitle()), title);
      expect(
        texts.render(translations.inboxGreeting(count: 3, name: 'Zoë & Co')),
        greeting,
      );
    });
  }

  test('declares the argument types', () {
    expect(translations.inboxGreeting.runtimeType, Greeting);
  });
}

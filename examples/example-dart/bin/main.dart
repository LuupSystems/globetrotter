import 'package:example/generated/translations.dart' as translations;
import 'package:example/texts.dart';

void main() {
  print(Texts('en').render(translations.inboxGreeting(count: 3, name: 'Ada')));
}

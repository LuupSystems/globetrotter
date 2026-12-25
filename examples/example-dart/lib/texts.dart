import 'dart:convert';
import 'dart:io';

import 'package:mustache_template/mustache_template.dart';

import 'generated/translations.dart';

/// The generated texts of one language.
class Texts {
  Texts(String language)
    : _texts = jsonDecode(
        File('lib/generated/$language.json').readAsStringSync(),
      )['translations'];

  final Map<String, dynamic> _texts;

  /// Returns the text of a message.
  String render(Message message) {
    final text = _texts[message.key];
    if (text['literal'] case final String literal) return literal;
    // The texts are not HTML, so values are inserted as they are.
    return Template(
      text['template'],
      htmlEscapeValues: false,
    ).renderString(message.arguments);
  }
}

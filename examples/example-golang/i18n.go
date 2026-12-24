package main

import (
	"encoding/json"
	"fmt"
	"os"
	"strings"
	"text/template"

	"example/translations"
)

// Texts holds the texts of one language by key.
type Texts map[string]struct{ Literal, Template string }

// Load reads the generated texts of a language.
func Load(language string) (Texts, error) {
	data, err := os.ReadFile("translations/" + language + ".json")
	if err != nil {
		return nil, err
	}
	var file struct{ Translations Texts }
	err = json.Unmarshal(data, &file)
	return file.Translations, err
}

// Render returns the text of a message.
func (t Texts) Render(message translations.Message) (string, error) {
	text, ok := t[message.Key]
	if !ok {
		return "", fmt.Errorf("no text for %q", message.Key)
	}
	if text.Template == "" {
		return text.Literal, nil
	}
	parsed, err := template.New(message.Key).Option("missingkey=error").Parse(text.Template)
	if err != nil {
		return "", err
	}
	var rendered strings.Builder
	err = parsed.Execute(&rendered, message.Arguments)
	return rendered.String(), err
}

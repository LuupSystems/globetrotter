package main

import (
	"embed"
	"encoding/json"
	"fmt"

	"github.com/cbroglie/mustache"

	"example/translations"
)

//go:embed translations/*.json
var files embed.FS

func init() {
	// A missing value must not leave a gap in a text.
	mustache.AllowMissingVariables = false
}

// Translator holds the texts of one language by key.
type Translator map[string]struct{ Literal, Template string }

// Load reads the generated texts of a language.
func Load(language string) (Translator, error) {
	data, err := files.ReadFile("translations/" + language + ".json")
	if err != nil {
		return nil, err
	}
	var file struct{ Translations Translator }
	err = json.Unmarshal(data, &file)
	return file.Translations, err
}

// Text renders a message.
func (t Translator) Text(message translations.Message) (string, error) {
	text, ok := t[message.Key]
	if !ok {
		return "", fmt.Errorf("no text for %q", message.Key)
	}
	if text.Template == "" {
		return text.Literal, nil
	}
	// The texts are not HTML, so values are inserted as they are.
	template, err := mustache.ParseStringRaw(text.Template, true)
	if err != nil {
		return "", err
	}
	return template.Render(message.Arguments)
}

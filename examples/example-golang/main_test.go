package main

import (
	"testing"

	"example/translations"
)

// Fails to compile if a call could pass other arguments.
var _ func(count int64, name string) translations.Message = translations.InboxGreeting

func TestEveryLanguage(t *testing.T) {
	for language, want := range map[string][2]string{
		"en": {"Inbox", "Hello Zoë & Co, you have 3 new messages."},
		"de": {"Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten."},
		"fr": {"Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages."},
	} {
		translator, err := Load(language)
		if err != nil {
			t.Fatal(err)
		}
		for i, message := range []translations.Message{
			translations.InboxTitle(),
			translations.InboxGreeting(3, "Zoë & Co"),
		} {
			got, err := translator.Text(message)
			if err != nil || got != want[i] {
				t.Errorf("%s: got %q, %v, want %q", language, got, err, want[i])
			}
		}
	}
}

func TestMissingValue(t *testing.T) {
	translator, err := Load("en")
	if err != nil {
		t.Fatal(err)
	}
	message := translations.Message{Key: "inbox.greeting"}
	if text, err := translator.Text(message); err == nil {
		t.Errorf("got %q, want an error", text)
	}
}

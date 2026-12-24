// Command example prints messages from a generated catalog.
package main

import (
	"fmt"
	"log"

	"example/translations"
)

func main() {
	translator, err := Load("en")
	if err != nil {
		log.Fatal(err)
	}
	for _, message := range []translations.Message{
		translations.InboxTitle(),
		translations.InboxGreeting(3, "Ada"),
	} {
		text, err := translator.Text(message)
		if err != nil {
			log.Fatal(err)
		}
		fmt.Println(text)
	}
}

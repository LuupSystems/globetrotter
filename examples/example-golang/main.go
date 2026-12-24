// Command example prints messages from a generated catalog.
package main

import (
	"fmt"
	"log"

	"example/translations"
)

func main() {
	texts, err := Load("en")
	if err != nil {
		log.Fatal(err)
	}
	greeting, err := texts.Render(translations.InboxGreeting(3, "Ada"))
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println(greeting)
}

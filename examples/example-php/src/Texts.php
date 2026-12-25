<?php

declare(strict_types=1);

namespace Example;

use Example\Generated\Translations;
use Mustache\Engine;

/** The generated texts of one language. */
final readonly class Texts
{
    /** @var array<string, array{literal?: string, template?: string}> */
    private array $texts;

    private Engine $mustache;

    public function __construct(string $language)
    {
        $file = file_get_contents(__DIR__ . "/Generated/$language.json");
        $this->texts = json_decode($file, true, flags: JSON_THROW_ON_ERROR)['translations'];
        // The texts are not HTML, so values are inserted as they are.
        $this->mustache = new Engine(['escape' => strval(...)]);
    }

    /** Returns the text of a message. */
    public function render(Translations $message): string
    {
        $text = $this->texts[$message->key];

        return $text['literal'] ?? $this->mustache->render($text['template'], $message->arguments);
    }
}

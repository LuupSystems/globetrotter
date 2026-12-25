<?php

declare(strict_types=1);

namespace Example\Tests;

use Example\Generated\Translations;
use Example\Texts;
use PHPUnit\Framework\Attributes\TestWith;
use PHPUnit\Framework\TestCase;

final class TextsTest extends TestCase
{
    #[TestWith(['en', 'Inbox', 'Hello Zoë & Co, you have 3 new messages.'])]
    #[TestWith(['de', 'Posteingang', 'Hallo Zoë & Co, du hast 3 neue Nachrichten.'])]
    #[TestWith(['fr', 'Boîte de réception', 'Bonjour Zoë & Co, vous avez 3 nouveaux messages.'])]
    public function testRendersEveryLanguage(string $language, string $title, string $greeting): void
    {
        $texts = new Texts($language);
        self::assertSame($title, $texts->render(Translations::inboxTitle()));
        self::assertSame($greeting, $texts->render(Translations::inboxGreeting(count: 3, name: 'Zoë & Co')));
    }

    /** @param array<string, mixed> $arguments */
    #[TestWith([['count' => 3]])]
    #[TestWith([['count' => '3', 'name' => 'Ada']])]
    #[TestWith([['count' => 3, 'name' => 42]])]
    public function testRejectsOtherArguments(array $arguments): void
    {
        $this->expectException(\TypeError::class);
        Translations::inboxGreeting(...$arguments);
    }
}

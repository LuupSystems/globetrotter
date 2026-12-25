<?php

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use Example\Generated\Translations;
use Example\Texts;

echo (new Texts('en'))->render(Translations::inboxGreeting(count: 3, name: 'Ada')), "\n";

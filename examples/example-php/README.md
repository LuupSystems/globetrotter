### Globetrotter PHP example

This example calls the functions that the `php` output generates and renders the texts with
[Mustache](https://github.com/bobthecow/mustache.php).

With `globetrotter`, PHP 8.3 or newer and [Composer](https://getcomposer.org/) installed:

```bash
globetrotter
composer install
vendor/bin/phpunit tests
php main.php
```

In this repository, `task example:php` generates and tests it with the checked-out
`globetrotter`.

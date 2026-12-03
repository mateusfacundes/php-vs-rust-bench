<?php

// O resto vem dos padrões do framework (Laravel 11+ mescla os configs).
return [
    // Identifica a variante no /health: "php-fpm" ou "octane".
    'runtime' => env('APP_RUNTIME', 'php'),
];

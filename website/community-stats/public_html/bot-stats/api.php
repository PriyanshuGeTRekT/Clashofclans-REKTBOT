<?php
declare(strict_types=1);
ini_set('display_errors', '0');
// /home/.../domains/clashvip.io/public_html/bot-stats/api.php
// -> /home/.../domains/clashvip.io/bot-stats-private/
header('Content-Type: application/json; charset=utf-8');
header('Cache-Control: no-store');
header('X-Content-Type-Options: nosniff');
try {
    $private = dirname(__DIR__, 2) . '/bot-stats-private';
    if (!is_file($private . '/config.php')) {
        http_response_code(503);
        echo json_encode(['error' => 'not_configured']);
        exit;
    }
    $cfg = require $private . '/config.php';
    require $private . '/server.php';
    bs_dispatch($cfg);
} catch (Throwable $error) {
    // Never expose database names, credentials, SQL or stack traces publicly.
    error_log('[BotStats] ' . get_class($error));
    http_response_code(503);
    echo json_encode(['error' => 'service_unavailable']);
}

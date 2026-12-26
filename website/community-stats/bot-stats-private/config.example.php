<?php
declare(strict_types=1);
// Copy to config.php OUTSIDE public_html. Never commit that private file.
return [
    'enabled' => false, // Set true only after importing schema.sql and filling credentials.
    'db_host' => 'localhost', // Use the exact Host shown in Hostinger if different.
    'db_port' => 3306,
    'db_name' => 'YOUR_DATABASE_NAME',
    'db_user' => 'YOUR_DATABASE_USER',
    'db_password' => 'REPLACE_LOCALLY',
    // Generate locally: PHP: bin2hex(random_bytes(32)); do not use the DB password.
    'rate_secret' => 'REPLACE_WITH_A_RANDOM_SECRET_OF_AT_LEAST_32_CHARACTERS',
    'github_repo' => 'PriyanshuGeTRekT/Clashofclans-REKTBOT',
];

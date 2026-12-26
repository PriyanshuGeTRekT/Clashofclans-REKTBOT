<?php
declare(strict_types=1);
date_default_timezone_set('UTC');

function bs_reply(array $body, int $code = 200): never {
    http_response_code($code);
    echo json_encode($body, JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR);
    exit;
}
function bs_db(array $cfg): PDO {
    return new PDO('mysql:host=' . $cfg['db_host'] . ';port=' . (int)$cfg['db_port'] . ';dbname=' . $cfg['db_name'] . ';charset=utf8mb4',
        $cfg['db_user'], $cfg['db_password'], [PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION, PDO::ATTR_EMULATE_PREPARES => false]);
}
function bs_query(PDO $db, string $sql, array $params = []): PDOStatement {
    $stmt = $db->prepare($sql); $stmt->execute($params); return $stmt;
}
function bs_insert(PDO $db, string $sql, array $params): bool {
    try { bs_query($db, $sql, $params); return true; }
    catch (PDOException $error) {
        // Only duplicate-key conflicts are ignored; all other DB errors abort.
        if (($error->errorInfo[1] ?? null) === 1062 || ($db->getAttribute(PDO::ATTR_DRIVER_NAME) === 'sqlite' && ($error->errorInfo[1] ?? null) === 19)) return false;
        throw $error;
    }
}
function bs_now(): string { return gmdate('Y-m-d H:i:s'); }
function bs_day(string $value): ?string {
    if (!preg_match('/^\d{4}-\d{2}-\d{2}$/D', $value)) return null;
    $date = DateTimeImmutable::createFromFormat('!Y-m-d', $value);
    return $date && $date->format('Y-m-d') === $value ? $value : null;
}
function bs_total_day(PDO $db, string $day): void {
    bs_insert($db, 'INSERT INTO bs_daily_totals (activity_day) VALUES (?)', [$day]);
}
function bs_rate(PDO $db, array $cfg, string $identity, int $limit, int $seconds): void {
    $window = (int)floor(time() / $seconds);
    $key = hash_hmac('sha256', $identity . ':' . $window, $cfg['rate_secret']);
    bs_insert($db, 'INSERT INTO bs_rate_windows (rate_key, hits, expires_at) VALUES (?, 0, ?)', [$key, gmdate('Y-m-d H:i:s', ($window + 2) * $seconds)]);
    bs_query($db, 'UPDATE bs_rate_windows SET hits=hits+1 WHERE rate_key=?', [$key]);
    if ((int)bs_query($db, 'SELECT hits FROM bs_rate_windows WHERE rate_key=?', [$key])->fetchColumn() > $limit) bs_reply(['error' => 'rate_limited'], 429);
}
function bs_body(): array {
    if ((int)($_SERVER['CONTENT_LENGTH'] ?? 0) > 32768) bs_reply(['error' => 'body_too_large'], 413);
    $raw = file_get_contents('php://input', false, null, 0, 32769);
    if ($raw === false || strlen($raw) > 32768) bs_reply(['error' => 'body_too_large'], 413);
    try { $body = json_decode($raw, true, 32, JSON_THROW_ON_ERROR); }
    catch (JsonException $e) { bs_reply(['error' => 'invalid_json'], 400); }
    if (!is_array($body) || array_is_list($body)) bs_reply(['error' => 'invalid_body'], 400);
    return $body;
}
function bs_auth(PDO $db): string {
    $id = $_SERVER['HTTP_X_INSTALLATION_ID'] ?? '';
    $token = $_SERVER['HTTP_X_INSTALLATION_TOKEN'] ?? '';
    if (!preg_match('/^[a-f0-9]{32}$/D', $id) || !preg_match('/^[a-f0-9]{64}$/D', $token)) bs_reply(['error' => 'unauthorized'], 401);
    $hash = bs_query($db, 'SELECT token_hash FROM bs_installations WHERE id=?', [$id])->fetchColumn();
    if (!$hash || !hash_equals($hash, hash('sha256', $token))) bs_reply(['error' => 'unauthorized'], 401);
    return $id;
}
function bs_event(array $event): array {
    if (!preg_match('/^[a-f0-9-]{36}$/D', (string)($event['id'] ?? ''))) throw new InvalidArgumentException('id');
    $time = $event['at'] ?? null;
    if (!is_int($time) || $time > time() + 300) throw new InvalidArgumentException('at');
    $out = ['id' => $event['id'], 'at' => $time];
    foreach (['attacks' => 1, 'gold' => 100000000, 'elixir' => 100000000, 'dark' => 1000000] as $key => $max) {
        $n = $event[$key] ?? null;
        if (!is_int($n) || $n < 0 || $n > $max || ($key === 'attacks' && $n !== 1)) throw new InvalidArgumentException($key);
        $out[$key] = $n;
    }
    return $out;
}
function bs_ingest(PDO $db, string $id, array $events): array {
    if (!array_is_list($events) || count($events) > 50) throw new InvalidArgumentException('batch');
    $validated = array_map(fn($e) => is_array($e) ? bs_event($e) : throw new InvalidArgumentException('event'), $events);
    $accepted = []; $expired = [];
    $db->beginTransaction();
    try {
        foreach ($validated as $e) {
            if ($e['at'] < time() - 30 * 86400) { $expired[] = $e['id']; continue; }
            $new = bs_insert($db, 'INSERT INTO bs_events (id, installation_id, received_at) VALUES (?, ?, ?)', [$e['id'], $id, bs_now()]);
            if (!$new) {
                // An ID belonging to another installation must not acknowledge its event.
                $owner = bs_query($db, 'SELECT installation_id FROM bs_events WHERE id=?', [$e['id']])->fetchColumn();
                if ($owner !== $id) throw new InvalidArgumentException('event_owner');
            } else {
                $day = gmdate('Y-m-d', $e['at']); bs_total_day($db, $day);
                bs_query($db, 'UPDATE bs_daily_totals SET attacks=attacks+?, gold=gold+?, elixir=elixir+?, dark=dark+? WHERE activity_day=?', [$e['attacks'], $e['gold'], $e['elixir'], $e['dark'], $day]);
                bs_insert($db, 'INSERT INTO bs_active_days (activity_day, installation_id) VALUES (?, ?)', [$day, $id]);
            }
            $accepted[] = $e['id'];
        }
        $db->commit();
    } catch (Throwable $e) { if ($db->inTransaction()) $db->rollBack(); throw $e; }
    return ['accepted' => $accepted, 'expired' => $expired];
}
function bs_online(PDO $db): int {
    return (int)bs_query($db, "SELECT COUNT(*) FROM bs_installations WHERE state='running' AND last_seen>=?", [gmdate('Y-m-d H:i:s', time() - 300)])->fetchColumn();
}
function bs_heartbeat(PDO $db, string $id, array $body): void {
    $state = $body['state'] ?? '';
    if (!in_array($state, ['running', 'paused', 'idle'], true)) throw new InvalidArgumentException('state');
    $version = (string)($body['version'] ?? '');
    if (!preg_match('/^[a-zA-Z0-9. +_-]{0,32}$/D', $version)) throw new InvalidArgumentException('version');
    bs_query($db, 'UPDATE bs_installations SET last_seen=?, state=?, version=? WHERE id=?', [bs_now(), $state, $version, $id]);
    $today = gmdate('Y-m-d');
    if ($state === 'running') bs_insert($db, 'INSERT INTO bs_active_days (activity_day, installation_id) VALUES (?, ?)', [$today, $id]);
    bs_total_day($db, $today);
    $online = bs_online($db);
    bs_query($db, 'UPDATE bs_daily_totals SET peak_online=CASE WHEN peak_online<? THEN ? ELSE peak_online END WHERE activity_day=?', [$online, $online, $today]);
}
function bs_series(PDO $db, string $from, string $to): array {
    $scope=bs_query($db,'SELECT body FROM bs_cache WHERE cache_key=?',['metadata:all-release-assets-v1'])->fetchColumn();
    $baseline=$scope===false?null:(json_decode($scope,true)['baseline_day']??null);
    $daily = [];
    foreach (bs_query($db, 'SELECT * FROM bs_daily_totals WHERE activity_day>=? AND activity_day<=? ORDER BY activity_day', [$from, $to]) as $row) $daily[$row['activity_day']] = $row;
    $active = [];
    foreach (bs_query($db, 'SELECT activity_day, COUNT(*) AS n FROM bs_active_days WHERE activity_day>=? AND activity_day<=? GROUP BY activity_day', [$from, $to]) as $row) $active[$row['activity_day']] = (int)$row['n'];
    $snapshots = [];
    foreach (bs_query($db, 'SELECT snapshot_day,total FROM bs_download_snapshots WHERE snapshot_day>=? AND snapshot_day<=? ORDER BY snapshot_day', [$from, $to]) as $row) $snapshots[$row['snapshot_day']] = (int)$row['total'];
    $previous = bs_query($db, 'SELECT snapshot_day,total FROM bs_download_snapshots WHERE snapshot_day<? ORDER BY snapshot_day DESC LIMIT 1', [$from])->fetch(PDO::FETCH_ASSOC);
    $last = $previous === false ? null : (int)$previous['total']; $lastDay=$previous['snapshot_day']??null;
    $out = [];
    for ($at = strtotime($from); $at <= strtotime($to); $at += 86400) {
        $day = gmdate('Y-m-d', $at); $row = $daily[$day] ?? [];
        $downloads = null;
        if (isset($snapshots[$day])) { $downloads = $last === null || $lastDay !== gmdate('Y-m-d',$at-86400) || ($baseline!==null && $day<=$baseline) ? null : max(0, $snapshots[$day] - $last); $last = $snapshots[$day]; $lastDay=$day; }
        $item = ['date' => $day, 'active' => $active[$day] ?? 0, 'downloads' => $downloads];
        foreach (['attacks', 'gold', 'elixir', 'dark'] as $key) $item[$key] = (string)($row[$key] ?? '0');
        $out[] = $item;
    }
    return $out;
}
function bs_active_range(PDO $db, string $from, string $to): int {
    return (int)bs_query($db, 'SELECT COUNT(DISTINCT installation_id) FROM bs_active_days WHERE activity_day>=? AND activity_day<=?', [$from, $to])->fetchColumn();
}
function bs_active_groups(PDO $db, string $from, string $to, int $length): array {
    $groups = [];
    foreach (bs_query($db, "SELECT SUBSTR(activity_day,1,$length) AS bucket,COUNT(DISTINCT installation_id) AS n FROM bs_active_days WHERE activity_day>=? AND activity_day<=? GROUP BY SUBSTR(activity_day,1,$length)", [$from, $to]) as $row) $groups[$row['bucket']] = (int)$row['n'];
    return $groups;
}
function bs_boundaries(string $from, string $to): array {
    $days = (int)((strtotime($to)-strtotime($from))/86400)+1;
    $group = $days > 730 ? 'year' : ($days > 62 ? 'month' : 'day');
    $out = []; $at = new DateTimeImmutable($from);
    while ($at->format('Y-m-d') <= $to) {
        $next = match ($group) { 'year' => $at->modify('first day of January next year'), 'month' => $at->modify('first day of next month'), default => $at->modify('+1 day') };
        $out[] = ['date' => $at->format('Y-m-d'), 'end' => min($to,$next->modify('-1 day')->format('Y-m-d')), 'group' => $group];
        $at = $next;
    }
    return $out;
}
function bs_previous_year(string $day): string {
    [$year,$month,$date] = array_map('intval', explode('-', $day));
    $last = (int)(new DateTimeImmutable(sprintf('%04d-%02d-01', $year-1,$month)))->format('t');
    return sprintf('%04d-%02d-%02d',$year-1,$month,min($date,$last));
}
function bs_bucket_values(PDO $db, array $daily, array $bounds): array {
    if (!$bounds) return [];
    $cases = []; $params = [];
    foreach ($bounds as $i=>$b) { $cases[] = "WHEN activity_day>=? AND activity_day<=? THEN '$i'"; array_push($params,$b['date'],$b['end']); }
    array_push($params,$bounds[0]['date'],$bounds[count($bounds)-1]['end']);
    $sql = 'SELECT CASE ' . implode(' ', $cases) . ' END AS bucket,COUNT(DISTINCT installation_id) AS n FROM bs_active_days WHERE activity_day>=? AND activity_day<=? GROUP BY bucket';
    $unique = [];
    foreach (bs_query($db,$sql,$params) as $row) if ($row['bucket'] !== null) $unique[(int)$row['bucket']] = (int)$row['n'];
    foreach ($bounds as $i=>&$b) {
        $b += ['attacks'=>'0','gold'=>'0','elixir'=>'0','dark'=>'0','downloads'=>'0','active'=>$unique[$i]??0];
        foreach ($daily as $d) if ($d['date'] >= $b['date'] && $d['date'] <= $b['end']) {
            foreach (['attacks','gold','elixir','dark'] as $k) $b[$k] = (string)((int)$b[$k]+(int)$d[$k]);
            $b['downloads'] = ($b['downloads'] === null || $d['downloads'] === null) ? null : (string)((int)$b['downloads']+(int)$d['downloads']);
        }
    }
    unset($b); return $bounds;
}
function bs_stats(PDO $db, array $params): array {
    $today = gmdate('Y-m-d');
    $first = bs_query($db, 'SELECT MIN(activity_day) FROM bs_daily_totals')->fetchColumn() ?: $today;
    $from = bs_day((string)($params['from'] ?? $today)); $to = bs_day((string)($params['to'] ?? $today));
    if (!$from || !$to || $from > $to || $to > $today || $from < '2000-01-01' || (strtotime($to) - strtotime($from)) / 86400 > 366 * 30) throw new InvalidArgumentException('range');
    $sum = bs_query($db, 'SELECT COALESCE(SUM(attacks),0) AS attacks,COALESCE(SUM(gold),0) AS gold,COALESCE(SUM(elixir),0) AS elixir,COALESCE(SUM(dark),0) AS dark FROM bs_daily_totals')->fetch(PDO::FETCH_ASSOC);
    $download = bs_query($db, 'SELECT total,updated_at FROM bs_download_snapshots ORDER BY snapshot_day DESC LIMIT 1')->fetch(PDO::FETCH_ASSOC);
    foreach ($sum as $key => $value) $sum[$key] = (string)$value;
    $sum['downloads'] = $download ? (string)$download['total'] : null;
    $compare = $params['compare'] ?? 'none';
    if (!in_array($compare,['none','previous','year'],true)) throw new InvalidArgumentException('compare');
    $days = (int)((strtotime($to)-strtotime($from))/86400)+1;
    $pfrom = $compare==='year' ? bs_previous_year($from) : gmdate('Y-m-d',strtotime($from)-$days*86400);
    $pto = $compare==='year' ? bs_previous_year($to) : gmdate('Y-m-d',strtotime($from)-86400);
    $prior = $compare!=='none' && $pfrom >= $first;
    $bounds=bs_boundaries($from,$to); $pb=[];
    if ($prior) foreach ($bounds as $i=>$b) {
        $x=$i===0?$pfrom:($compare==='year'?bs_previous_year($b['date']):gmdate('Y-m-d',strtotime($pfrom)+strtotime($b['date'])-strtotime($from)));
        $next=$bounds[$i+1]??null;
        $y=$next?gmdate('Y-m-d',strtotime($compare==='year'?bs_previous_year($next['date']):gmdate('Y-m-d',strtotime($pfrom)+strtotime($next['date'])-strtotime($from)))-86400):$pto;
        $pb[]=['date'=>$x,'end'=>$y,'group'=>$b['group']];
    }
    $series=bs_series($db,$from,$to);$previous=$prior?bs_series($db,$pfrom,$pto):[];
    return ['generated_at' => gmdate('c'), 'start_date' => $first, 'end_date' => $today,
        'online' => bs_online($db), 'peak_today' => (int)(bs_query($db, 'SELECT peak_online FROM bs_daily_totals WHERE activity_day=?', [$today])->fetchColumn() ?: 0),
        'lifetime' => $sum, 'download_updated_at' => $download['updated_at'] ?? null,
        'series' => $series, 'buckets' => bs_bucket_values($db,$series,$bounds), 'active' => bs_active_range($db, $from, $to),
        'active_months' => bs_active_groups($db, $from, $to, 7), 'active_years' => bs_active_groups($db, $from, $to, 4),
        'comparison_series' => $previous, 'comparison_buckets' => bs_bucket_values($db,$previous,$pb),
        'comparison_from' => $prior ? $pfrom : null, 'comparison_to' => $prior ? $pto : null,
        'comparison_active' => $prior ? bs_active_range($db, $pfrom, $pto) : null,
        'comparison_active_months' => $prior ? bs_active_groups($db, $pfrom, $pto, 7) : [],
        'comparison_active_years' => $prior ? bs_active_groups($db, $pfrom, $pto, 4) : []];
}
function bs_dispatch(array $cfg): never {
    if (empty($cfg['enabled']) || $cfg['db_password'] === 'REPLACE_LOCALLY' || strlen($cfg['rate_secret']) < 32 || str_starts_with($cfg['rate_secret'], 'REPLACE_')) bs_reply(['error' => 'not_configured'], 503);
    $db = bs_db($cfg); $action = $_GET['action'] ?? '';
    $method = $_SERVER['REQUEST_METHOD'] ?? 'GET';
    if ($method === 'GET' && $action === 'health') {
        foreach (['bs_installations','bs_active_days','bs_events','bs_daily_totals','bs_download_snapshots','bs_download_assets','bs_rate_windows','bs_cache'] as $table) bs_query($db,'SELECT 1 FROM '.$table.' LIMIT 1');
        bs_reply(['status' => 'ok', 'schema' => 1]);
    }
    if ($method === 'GET' && $action === 'stats') {
        bs_rate($db,$cfg,'read:' . ($_SERVER['REMOTE_ADDR']??''),120,60);
        $params=array_intersect_key($_GET,array_flip(['from','to','compare'])); ksort($params);
        $key = hash('sha256', json_encode($params));
        $cached = bs_query($db, 'SELECT body FROM bs_cache WHERE cache_key=? AND expires_at>?', [$key, bs_now()])->fetchColumn();
        if ($cached) { echo $cached; exit; }
        try { $body = bs_stats($db, $params); } catch (InvalidArgumentException $e) { bs_reply(['error' => 'invalid_range'], 400); }
        $encoded = json_encode($body, JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR);
        bs_insert($db, 'INSERT INTO bs_cache (cache_key,body,expires_at) VALUES (?, ?, ?)', [$key, $encoded, gmdate('Y-m-d H:i:s', time()+60)]);
        bs_query($db, 'UPDATE bs_cache SET body=?,expires_at=? WHERE cache_key=?', [$encoded, gmdate('Y-m-d H:i:s', time()+60), $key]);
        echo $encoded; exit;
    }
    if ($method !== 'POST' || !in_array($action, ['register','heartbeat','events'], true)) bs_reply(['error' => 'not_found'], 404);
    if (!str_contains(strtolower($_SERVER['CONTENT_TYPE'] ?? ''), 'application/json')) bs_reply(['error' => 'json_required'], 415);
    $body = bs_body();
    if ($action === 'register') {
        bs_rate($db, $cfg, 'register:' . ($_SERVER['REMOTE_ADDR'] ?? ''), 20, 3600);
        $id = bin2hex(random_bytes(16)); $token = bin2hex(random_bytes(32));
        bs_query($db, 'INSERT INTO bs_installations (id,token_hash,created_at) VALUES (?, ?, ?)', [$id, hash('sha256', $token), bs_now()]);
        bs_reply(['installation_id' => $id, 'token' => $token], 201);
    }
    $id = bs_auth($db); bs_rate($db, $cfg, 'installation:' . $id, 120, 60);
    try {
        if ($action === 'heartbeat') { bs_heartbeat($db, $id, $body); bs_reply(['ok' => true]); }
        bs_reply(bs_ingest($db, $id, $body['events'] ?? []));
    } catch (InvalidArgumentException $e) { bs_reply(['error' => 'invalid_payload'], 400); }
}

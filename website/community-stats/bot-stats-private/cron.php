<?php
declare(strict_types=1);
// Run hourly using Hostinger Cron Jobs. This file is outside public_html.
if (PHP_SAPI !== 'cli') { http_response_code(404); exit; }
$cfg = require __DIR__ . '/config.php';
require __DIR__ . '/server.php';
if (empty($cfg['enabled'])) { fwrite(STDERR,"Service disabled\n"); exit(1); }
$db = bs_db($cfg);
try {
    $repo=$cfg['github_repo'];
    if (!preg_match('~^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$~D',$repo)) throw new RuntimeException('Invalid repository');
    $assets=[];
    for($page=1;$page<=100;$page++) {
        $ctx=stream_context_create(['http'=>['header'=>"User-Agent: ClashVIP-Community-Stats\r\nAccept: application/vnd.github+json\r\n",'timeout'=>20,'ignore_errors'=>false]]);
        $raw=file_get_contents('https://api.github.com/repos/'.$repo.'/releases?per_page=100&page='.$page,false,$ctx);
        if($raw===false)throw new RuntimeException('GitHub unavailable');
        $releases=json_decode($raw,true,512,JSON_THROW_ON_ERROR);
        if(!array_is_list($releases))throw new RuntimeException('Unexpected release response');
        foreach($releases as $release) if(empty($release['draft'])) foreach($release['assets']??[] as $asset) {
            // Match the GitHub downloads badge: every published release asset, including
            // updater archives, checksums and prereleases. Count each asset ID once.
            $assets[(string)$asset['id']]=$asset;
        }
        if(count($releases)<100)break;
        if($page===100)throw new RuntimeException('Pagination limit');
    }
    // Keep per-asset maxima, including previously observed assets later removed
    // from GitHub. New assets still add to the total after old assets disappear.
    $db->beginTransaction();
    foreach($assets as $id=>$asset){
        $count=(int)$asset['download_count'];
        bs_insert($db,'INSERT INTO bs_download_assets (asset_id,name,max_downloads,last_seen) VALUES (?, ?, ?, ?)',[(int)$id,substr($asset['name'],0,255),$count,bs_now()]);
        bs_query($db,'UPDATE bs_download_assets SET max_downloads=CASE WHEN max_downloads<? THEN ? ELSE max_downloads END,last_seen=? WHERE asset_id=?',[$count,$count,bs_now(),(int)$id]);
    }
    $total=(int)(bs_query($db,'SELECT COALESCE(SUM(max_downloads),0) FROM bs_download_assets')->fetchColumn());
    $today=gmdate('Y-m-d');
    // The newly included historical downloads are a baseline, not today's new downloads.
    // Preserve old snapshots, but mark the scope change so their deltas are not mixed.
    bs_insert($db,'INSERT INTO bs_cache (cache_key,body,expires_at) VALUES (?, ?, ?)',[
        'metadata:all-release-assets-v1',json_encode(['baseline_day'=>$today],JSON_THROW_ON_ERROR),'9999-12-31 23:59:59']);
    bs_insert($db,'INSERT INTO bs_download_snapshots (snapshot_day,total,updated_at) VALUES (?, ?, ?)',[$today,$total,bs_now()]);
    bs_query($db,'UPDATE bs_download_snapshots SET total=?,updated_at=? WHERE snapshot_day=?',[$total,bs_now(),$today]);
    $db->commit();
    echo "Download totals refreshed\n";
} catch(Throwable $e) { if($db->inTransaction())$db->rollBack();fwrite(STDERR,"Download sync failed; previous values retained\n"); }
bs_query($db,'DELETE FROM bs_events WHERE received_at<?',[gmdate('Y-m-d H:i:s',time()-90*86400)]);
bs_query($db,'DELETE FROM bs_rate_windows WHERE expires_at<?',[bs_now()]);
bs_query($db,'DELETE FROM bs_cache WHERE expires_at<?',[bs_now()]);
echo "Maintenance complete\n";

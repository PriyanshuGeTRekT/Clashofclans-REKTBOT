<?php
declare(strict_types=1);
// Private CLI task. Invoke hourly at minute 5; the UTC guard fixes server TZ differences.
if (PHP_SAPI !== 'cli') { http_response_code(404); exit; }
require __DIR__.'/server.php';

function discord_number(string|int $value): string {
    $n=(float)$value;
    foreach ([1000000000000=>'trillion',1000000000=>'billion',1000000=>'million',1000=>'thousand'] as $scale=>$suffix)
        if ($n >= $scale) return rtrim(rtrim(number_format($n/$scale,2,'.',''),'0'),'.').' '.$suffix;
    return number_format($n,0,'.',',');
}
function discord_payload(array $row, string $day): array {
    $fields=[];
    foreach (['active'=>'Active installations','attacks'=>'Completed attacks','gold'=>'Gold','elixir'=>'Elixir','dark'=>'Dark elixir','downloads'=>'New downloads'] as $key=>$name)
        $fields[]=['name'=>$name,'value'=>($row[$key]??null)===null?'Unavailable':discord_number($row[$key]),'inline'=>true];
    return ['username'=>'ClashVIP Stats','allowed_mentions'=>['parse'=>[]],'embeds'=>[['title'=>'Daily report - '.$day,'url'=>'https://clashvip.io/bot-stats/','color'=>15517484,'description'=>'Completed UTC day','fields'=>$fields,'footer'=>['text'=>'Anonymous installations, not unique people. Loot from completed attacks only.']]]];
}
function discord_send(string $url, array $payload, ?string $image=null): string {
    if (!preg_match('~^https://discord\.com/api/webhooks/[0-9]+/[A-Za-z0-9_-]+$~D',$url)) throw new RuntimeException('Invalid webhook configuration');
    $curl=curl_init($url.'?wait=true');
    $json=json_encode($payload,JSON_UNESCAPED_UNICODE|JSON_THROW_ON_ERROR);
    $body=$image===null?$json:['payload_json'=>$json,'files[0]'=>new CURLFile($image,'image/png','daily-report.png')];
    curl_setopt_array($curl,[CURLOPT_POST=>true,CURLOPT_POSTFIELDS=>$body,CURLOPT_RETURNTRANSFER=>true,CURLOPT_CONNECTTIMEOUT=>10,CURLOPT_TIMEOUT=>25,CURLOPT_FOLLOWLOCATION=>false]);
    if($image===null)curl_setopt($curl,CURLOPT_HTTPHEADER,['Content-Type: application/json']);
    $raw=curl_exec($curl);$code=curl_getinfo($curl,CURLINFO_RESPONSE_CODE);curl_close($curl);
    if ($raw===false || $code<200 || $code>=300) throw new RuntimeException('Discord delivery not confirmed');
    $body=json_decode($raw,true,32,JSON_THROW_ON_ERROR);
    if (!is_string($body['id']??null)) throw new RuntimeException('Discord confirmation missing');
    return $body['id'];
}
function discord_daily_main(): int {
    $lock=fopen(__DIR__.'/discord-daily.lock','c');
    if (!$lock || !flock($lock,LOCK_EX|LOCK_NB)) { echo "Another report task is active\n"; return 0; }
    try {
        $cfg=require __DIR__.'/config.php';$discord=require __DIR__.'/discord-config.php';
        if (empty($cfg['enabled']) || empty($discord['enabled'])) { echo "Discord reporting disabled\n"; return 0; }
        $statePath=__DIR__.'/discord-daily-state.json';
        $state=is_file($statePath)?json_decode(file_get_contents($statePath),true,32,JSON_THROW_ON_ERROR):[];
        $save=function() use (&$state,$statePath) { $tmp=$statePath.'.tmp';file_put_contents($tmp,json_encode($state,JSON_THROW_ON_ERROR));if(!rename($tmp,$statePath))throw new RuntimeException('Could not persist delivery state'); };
        if (!isset($state['setup'])) {
            $state['setup']=['status'=>'pending','at'=>bs_now()];$save();
            $id=discord_send($discord['webhook_url'],['username'=>'ClashVIP Stats','allowed_mentions'=>['parse'=>[]],'embeds'=>[['title'=>'Daily statistics connected','description'=>"Daily reports arrive at 03:05 Riyadh time for the previous completed UTC day.\nhttps://clashvip.io/bot-stats/",'color'=>5763719]]]);
            $state['setup']=['status'=>'sent','message_id'=>$id,'at'=>bs_now()];$save();echo "Discord setup message delivered\n";
        }
        if (($state['setup']['status']??'')!=='sent') { echo "Setup delivery needs manual review; automatic duplicate suppressed\n"; return 1; }
        // One genuine in-progress preview verifies rendering and multipart delivery after upgrading.
        // The delivery marker is persisted before POST, just like a normal daily report.
        if (!isset($state['image_preview_v1'])) {
            try {
                require_once __DIR__.'/discord-image.php';
                $previewDay=gmdate('Y-m-d');$previewRows=bs_series(bs_db($cfg),$previewDay,$previewDay);
                $previewImage=__DIR__.'/discord-image-preview.png';discord_report_png($previewRows[0],$previewDay,$previewImage,false,true);
                $preview=discord_payload($previewRows[0],$previewDay);
                $preview['embeds'][0]['title']='Live image preview - '.$previewDay;
                $preview['embeds'][0]['description']='Actual statistics so far today. Incomplete UTC day; this is a one-time delivery check.';
                $preview['embeds'][0]['image']=['url'=>'attachment://daily-report.png'];unset($preview['embeds'][0]['fields']);
                $preview['attachments']=[['id'=>0,'filename'=>'daily-report.png']];
                $state['image_preview_v1']=['status'=>'pending','at'=>bs_now()];$save();
                $id=discord_send($discord['webhook_url'],$preview,$previewImage);
                $state['image_preview_v1']=['status'=>'sent','message_id'=>$id,'at'=>bs_now()];$save();echo "English image preview delivered\n";
            } catch(Throwable $e) { fwrite(STDERR,"Image preview not confirmed; daily text fallback remains available\n"); }
        }
        if (gmdate('H')!=='00') { echo "Not due; next daily window is 00:05 UTC / 03:05 Riyadh\n"; return 0; }
        $day=gmdate('Y-m-d',time()-86400);
        if (isset($state['reports'][$day])) { echo "Report already attempted; duplicate suppressed\n"; return 0; }
        $rows=bs_series(bs_db($cfg),$day,$day);
        $payload=discord_payload($rows[0],$day);$image=null;
        try {
            require_once __DIR__.'/discord-image.php';
            $image=__DIR__.'/discord-latest-report.png';discord_report_png($rows[0],$day,$image);
            $payload['attachments']=[['id'=>0,'filename'=>'daily-report.png']];
            $payload['embeds'][0]['image']=['url'=>'attachment://daily-report.png'];
            unset($payload['embeds'][0]['fields']);
        } catch(Throwable $e) { $image=null;fwrite(STDERR,"Image rendering unavailable; sending English text report instead\n"); }
        $state['reports'][$day]=['status'=>'pending','at'=>bs_now()];$save();
        $id=discord_send($discord['webhook_url'],$payload,$image);
        $state['reports'][$day]=['status'=>'sent','message_id'=>$id,'at'=>bs_now()];
        // Keep recent delivery markers; historical reports are never automatically replayed.
        foreach(array_keys($state['reports']) as $old)if($old<gmdate('Y-m-d',time()-400*86400))unset($state['reports'][$old]);
        $save();echo "Daily report delivered\n";return 0;
    } catch(Throwable $e) { fwrite(STDERR,"Discord task failed; review delivery state before retrying. No webhook URL logged.\n");return 1; }
    finally { flock($lock,LOCK_UN);fclose($lock); }
}
if (realpath($_SERVER['SCRIPT_FILENAME']??'')===__FILE__) exit(discord_daily_main());

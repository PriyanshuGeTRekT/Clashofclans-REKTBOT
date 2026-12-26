<?php
require __DIR__.'/../website/community-stats/bot-stats-private/discord-daily.php';
require __DIR__.'/../website/community-stats/bot-stats-private/discord-image.php';
$row=['active'=>125,'attacks'=>'4200','gold'=>'1500000000','elixir'=>'1300000000','dark'=>'12000000','downloads'=>80];
$out=tempnam(sys_get_temp_dir(),'crb-report-');
discord_report_png($row,'2026-12-26',$out,true);
if(getimagesize($out)[0]!==1200)throw new RuntimeException('Image width');
$payload=discord_payload($row,'2026-12-26');
if(preg_match('/[\x{0600}-\x{06ff}]/u',json_encode($payload,JSON_UNESCAPED_UNICODE)))throw new RuntimeException('Arabic in English payload');
if(discord_number('1500000000')!=='1.5 billion')throw new RuntimeException('Units');
$row['downloads']=null;discord_report_png($row,'2026-12-26',$out);unlink($out);
echo "PASS: English PNG, missing-download rendering, English payload, compact values\n";

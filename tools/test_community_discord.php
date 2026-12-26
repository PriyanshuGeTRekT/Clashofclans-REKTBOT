<?php
require __DIR__.'/../website/community-stats/bot-stats-private/discord-daily.php';
function check($ok){if(!$ok)throw new RuntimeException('Assertion failed');}
check(discord_number('1500000000')==='1.5 billion');
check(discord_number('0')==='0');
$p=discord_payload(['active'=>1,'attacks'=>'42','gold'=>'1500000000','elixir'=>'2000000','dark'=>'40000','downloads'=>null],'2026-12-25');
check(count($p['embeds'][0]['fields'])===6);
check($p['embeds'][0]['fields'][5]['value']==='Unavailable');
check($p['allowed_mentions']['parse']===[]);
check(str_contains($p['embeds'][0]['description'],'UTC'));
echo "PASS: English daily payload, compact numbers, missing downloads, disabled mentions, UTC label\n";

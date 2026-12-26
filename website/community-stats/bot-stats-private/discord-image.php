<?php
declare(strict_types=1);
// Deterministic PNG renderer; no external image service and no public render endpoint.
function discord_report_png(array $row, string $day, string $output, bool $sample=false, bool $partial=false): void {
    if (!function_exists('imagecreatetruecolor') || !function_exists('imagettftext')) throw new RuntimeException('GD with FreeType is required');
    $assets=__DIR__.'/discord-assets';
    $regular=$assets.'/Inter-Regular.ttf';$bold=$assets.'/Inter-Bold.ttf';
    if (!is_file($regular)||!is_file($bold))throw new RuntimeException('Report fonts missing');
    $im=imagecreatetruecolor(1200,960);imageantialias($im,true);
    $color=static fn(string $hex)=>imagecolorallocate($im,hexdec(substr($hex,0,2)),hexdec(substr($hex,2,2)),hexdec(substr($hex,4,2)));
    $bg=$color('0e131c');$white=$color('f4f5f8');$muted=$color('9aa7ba');$line=$color('303744');$gold=$color('ebc576');
    imagefill($im,0,0,$bg);
    $text=static function(string $s,int $x,int $y,int $size,int $ink,bool $heavy=false) use($im,$regular,$bold) {imagettftext($im,$size,0,$x,$y,$ink,$heavy?$bold:$regular,$s);};
    $art=static function(string $file,int $x,int $y,int $size) use($im,$assets) {
        $p=$assets.'/'.$file;if(!is_file($p))throw new RuntimeException('Report artwork missing');
        $src=imagecreatefrompng($p);$w=imagesx($src);$h=imagesy($src);$ratio=min($size/$w,$size/$h);$nw=(int)round($w*$ratio);$nh=(int)round($h*$ratio);
        imagecopyresampled($im,$src,$x+(int)(($size-$nw)/2),$y+(int)(($size-$nh)/2),0,0,$nw,$nh,$w,$h);imagedestroy($src);
    };
    $art('logo.png',52,42,78);$text('CLASH REKT BOT',148,81,25,$white,true);$text('COMMUNITY STATISTICS',149,109,10,$muted);
    if($sample){$text('SAMPLE DATA',969,86,12,$gold,true);}else{$text('DAILY REPORT',968,86,12,$gold,true);}
    imageline($im,52,154,1148,154,$line);
    $text('Daily community report',52,222,32,$white,true);
    $text('One community. A growing impact.',54,255,13,$muted);
    $date=DateTimeImmutable::createFromFormat('!Y-m-d',$day,new DateTimeZone('UTC'));
    if(!$date||$date->format('Y-m-d')!==$day)throw new RuntimeException('Invalid report date');
    $text($date->format('d M Y'),944,220,17,$gold);$text($partial?'LIVE PREVIEW - IN PROGRESS':'COMPLETED UTC DAY',900,249,9,$muted);
    $cards=[
        ['active','Active installations','devices reporting activity','users','6fdcb3'],
        ['attacks','Completed attacks','finished battles only','attack.png','f2ca78'],
        ['downloads','New downloads','all GitHub release files','download','83baff'],
        ['gold','Gold collected','completed attack loot','gold.png','f4ce6b'],
        ['elixir','Elixir collected','completed attack loot','elixir.png','e58ce9'],
        ['dark','Dark elixir collected','completed attack loot','dark.png','b7a2ef'],
    ];
    foreach($cards as $i=>[$key,$title,$subtitle,$icon,$hex]) {
        $x=52+($i%3)*371;$y=292+intdiv($i,3)*232;$accent=$color($hex);
        imagefilledrectangle($im,$x,$y,$x+352,$y+213,$color('19222f'));imagerectangle($im,$x,$y,$x+352,$y+213,$color('333e50'));
        if(str_ends_with($icon,'.png'))$art($icon,$x+21,$y+22,43);
        elseif($icon==='users') {
            imagesetthickness($im,2);imageellipse($im,$x+40,$y+34,17,17,$accent);imagearc($im,$x+40,$y+61,34,31,180,360,$accent);imageellipse($im,$x+60,$y+32,12,12,$accent);imagearc($im,$x+61,$y+53,20,24,270,90,$accent);
        } else {
            imagesetthickness($im,3);imageline($im,$x+44,$y+24,$x+44,$y+52,$accent);imageline($im,$x+32,$y+41,$x+44,$y+53,$accent);imageline($im,$x+44,$y+53,$x+56,$y+41,$accent);imageline($im,$x+28,$y+58,$x+28,$y+66,$accent);imageline($im,$x+28,$y+66,$x+60,$y+66,$accent);imageline($im,$x+60,$y+66,$x+60,$y+58,$accent);
        }
        imagesetthickness($im,1);$text($title,$x+78,$y+42,14,$white,true);$text($subtitle,$x+78,$y+64,9,$muted);
        $value=($row[$key]??null)===null?'Unavailable':discord_number($row[$key]);
        preg_match('/^(.*?)(?: (thousand|million|billion|trillion))?$/',$value,$parts);
        $number=$parts[1];$unit=$parts[2]??'';
        $size=$number==='Unavailable'?26:48;$text($number,$x+26,$y+158,$size,$white,true);
        if($unit!==''){$box=imagettfbbox($size,0,$bold,$number);$text($unit,$x+40+($box[2]-$box[0]),$y+156,14,$accent);}
        imageline($im,$x+24,$y+211,$x+328,$y+211,$accent);
    }
    imagefilledrectangle($im,52,763,1148,845,$color('141d29'));imagerectangle($im,52,763,1148,845,$line);
    $text('Completed attacks only. Active installations are not unique people.',74,797,14,$white);
    $text($sample?'Illustrative values - this is a design preview, not a live report.':'Loot excludes village collectors. Missing download history is shown as unavailable.',74,825,11,$muted);
    $text('clashvip.io/bot-stats',52,904,18,$gold);$text($partial?'TODAY SO FAR - UTC':'00:00 - 23:59 UTC',917,895,12,$muted);$text($partial?'INCOMPLETE DAY':'COMPLETE DAY',960,918,9,$muted);
    if(!imagepng($im,$output))throw new RuntimeException('Could not write report image');imagedestroy($im);
}

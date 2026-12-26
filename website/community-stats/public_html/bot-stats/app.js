/* Production dashboard. Reads only aggregate data from the same-origin API. */
(() => {
  const root=document.getElementById('crb-stats-redesign'),q=s=>root.querySelector(s);
  const translations={"ar":{"demo":"إحصائيات المجتمع","title":"مجتمع واحد. أثر يتزايد.","subtitle":"الإحصائيات المرسلة اختياريًا من نسخ البوت المشاركة.","online":"بوتات تعمل الآن","peak":"أعلى اتصال اليوم","updated":"جارٍ تحميل البيانات…","lifetime":"منذ الإطلاق","lifetimeDates":"","downloads":"التنزيلات","attacks":"الهجمات المكتملة","downloadNote":"كل ملفات إصدارات GitHub، وليس أشخاصًا فريدين","completedOnly":"تشمل الهجمات المكتملة فقط","resources":"غنائم الهجمات المسجلة","gold":"الذهب","elixir":"الإكسير","dark":"الإكسير الأسود","activity":"النشاط عبر الوقت","metric":"المقياس","period":"الفترة","compare":"المقارنة","today":"اليوم","week":"آخر 7 أيام","month":"آخر 30 يومًا","quarter":"آخر 90 يومًا","thisyear":"هذا العام","year":"آخر سنة","all":"منذ الإطلاق","custom":"فترة مخصصة","previous":"الفترة السابقة","previousYear":"نفس الفترة العام الماضي","noComparison":"بدون مقارنة","from":"من","to":"إلى","invalid":"اختر فترة صالحة ضمن تواريخ التتبع المتاحة.","selectedPeriod":"خلال الفترة المحددة","active":"النسخ النشطة","activePeriod":"نسخ نشطة خلال الفترة","uniqueNote":"كل تثبيت يُحسب مرة واحدة","current":"الفترة المحددة","comparison":"فترة المقارنة","details":"عرض الأرقام والتفاصيل","fullNumbers":"الأرقام الكاملة","date":"التاريخ","privacy":"المشاركة اختيارية · لا تُرسل أسماء الحسابات أو صور القرى","coverage":"منذ بدء المشاركة · الغنائم لا تشمل المجمعات · التواريخ UTC","noHistory":"لا تتوفر فترة مقارنة كاملة","days":"عرض يومي","months":"عرض شهري","years":"عرض سنوي","byYear":"حسب السنة","increase":"زيادة","decrease":"انخفاض","unchanged":"بدون تغيير","vs":"مقارنة بالفترة المختارة","noData":"لا توجد بيانات","connectionError":"تعذر تحديث البيانات. تأكد من تهيئة الخدمة ثم أعد المحاولة.","setupError":"الخدمة غير مهيأة بعد. أكمل إعداد قاعدة البيانات والخادم.","loading":"جارٍ التحميل…","downloadMissing":"السجل التاريخي للتنزيلات غير مكتمل لهذه الفترة.","empty":"لم تصل إحصائيات من البوت بعد.","unavailable":"غير متوفر"},"en":{"demo":"Community statistics","title":"One community. A growing impact.","subtitle":"Community statistics reported by participating bot installations.","online":"Bots running now","peak":"Peak online today","updated":"Loading data…","lifetime":"Since launch","lifetimeDates":"","downloads":"Downloads","attacks":"Completed attacks","downloadNote":"All GitHub release files, not unique people","completedOnly":"Completed attacks only","resources":"Reported battle loot","gold":"Gold","elixir":"Elixir","dark":"Dark elixir","activity":"Activity over time","metric":"Metric","period":"Period","compare":"Compare with","today":"Today","week":"Last 7 days","month":"Last 30 days","quarter":"Last 90 days","thisyear":"This year","year":"Last year","all":"Since launch","custom":"Custom range","previous":"Previous period","previousYear":"Same period last year","noComparison":"No comparison","from":"From","to":"To","invalid":"Choose valid dates within the available tracking period.","selectedPeriod":"During the selected period","active":"Active installations","activePeriod":"Active during this period","uniqueNote":"Each installation counted once","current":"Selected period","comparison":"Comparison period","details":"Show numbers and details","fullNumbers":"Full numbers","date":"Date","privacy":"Optional sharing · No account names or village screenshots sent","coverage":"Since tracking began · Excludes village collectors · UTC dates","noHistory":"No complete comparison period available","days":"Daily view","months":"Monthly view","years":"Yearly view","byYear":"By year","increase":"Increase","decrease":"Decrease","unchanged":"No change","vs":"versus comparison period","noData":"No data","connectionError":"Could not refresh statistics. Check the service setup and try again.","setupError":"Service not configured. Complete the database and server setup.","loading":"Loading…","downloadMissing":"Download history is incomplete for this period.","empty":"No bot statistics received yet.","unavailable":"Unavailable"}};
  const day=86400000,iso=t=>new Date(t).toISOString().slice(0,10);
  let first=iso(Date.now()),last=first,response=null,request=null,requestNumber=0,errorKey='',loading=true;
  const state={language:'en',metric:'attacks',period:'month',compare:'previous',from:first,to:last,full:false};
  const tr=k=>translations[state.language][k]||k,locale=()=>state.language==='ar'?'ar-SA-u-ca-gregory':'en-GB';
  const full=n=>n===null?'—':new Intl.NumberFormat('en-US').format(BigInt(n));
  function fmt(n,axis=false){if(n===null||n===undefined)return '—';const value=BigInt(n);if(state.full&&!axis)return full(value);for(const [size,ar,en] of [[1000000000000n,'تريليون','trillion'],[1000000000n,'مليار','billion'],[1000000n,'مليون','million'],[1000n,'ألف','thousand']])if(value>=size){const tenth=(value*10n+size/2n)/size;return new Intl.NumberFormat('en-US',{maximumFractionDigits:1}).format(Number(tenth)/10)+' '+(state.language==='ar'?ar:en);}return full(value);}
  const date=(s,opts={day:'numeric',month:'short',year:'numeric'})=>new Intl.DateTimeFormat(locale(),{...opts,timeZone:'UTC'}).format(new Date(s+'T00:00:00Z'));
  function range(){let a=first,b=last;const end=Date.parse(last+'T00:00:00Z'),count={today:1,week:7,month:30,quarter:90,year:365}[state.period];if(count)a=iso(end-(count-1)*day);else if(state.period==='thisyear')a=last.slice(0,4)+'-01-01';else if(state.period.startsWith('y-')){a=state.period.slice(2)+'-01-01';b=state.period.slice(2)+'-12-31';if(b>last)b=last;}else if(state.period==='custom'){a=state.from;b=state.to;}if(state.period!=='custom'&&a<first)a=first;return [a,b];}
  function years(){const group=q('#cr-year-options');group.replaceChildren();for(let year=+last.slice(0,4);year>=+first.slice(0,4);year--){const o=document.createElement('option');o.value='y-'+year;o.textContent=String(year);group.append(o);}for(const key of ['from','to']){q('#cr-'+key).min=first;q('#cr-'+key).max=last;}}
  function number(id,n){const el=q(id);el.textContent=fmt(n);if(n!==null&&n!==undefined)el.setAttribute('data-tooltip',full(n));else el.removeAttribute('data-tooltip');}
  function aggregate(buckets,key){if(key==='active')return response.active;if(!buckets.length)return '0';let n=0n;for(const b of buckets){if(b[key]===null)return null;n+=BigInt(b[key]);}return n.toString();}
  const svgNS='http://www.w3.org/2000/svg';
  function node(tag,attrs={},text){const el=document.createElementNS(svgNS,tag);for(const [k,v]of Object.entries(attrs))el.setAttribute(k,v);if(text!==undefined)el.textContent=text;return el;}
  function chart(){
    const svg=q('#cr-chart-svg');svg.replaceChildren();const width=Math.max(230,q('.cr-chart').clientWidth),height=230,left=78,right=15,top=14,bottom=38,w=width-left-right,h=height-top-bottom;
    svg.setAttribute('viewBox',`0 0 ${width} ${height}`);svg.setAttribute('aria-label',tr(state.metric)+' · '+tr('activity'));
    const current=response?.buckets||[],previous=response?.comparison_buckets||[],valid=[...current,...previous].map(p=>p[state.metric]).filter(v=>v!==null).map(Number);
    if(errorKey||!current.length||!valid.length){svg.append(node('text',{x:width/2,y:height/2,'text-anchor':'middle',fill:'var(--cr-dim)','font-size':12},errorKey?tr(errorKey):loading?tr('loading'):tr('noData')));return;}
    const rawMax=Math.max(...valid,1),power=10**Math.floor(Math.log10(rawMax)),max=Math.ceil(rawMax/power)*power;
    const xx=i=>left+(current.length===1?w/2:i*w/(current.length-1)),yy=n=>top+h-Number(n)/max*h;
    for(let i=0;i<=3;i++){const y=top+h*i/3;svg.append(node('line',{x1:left,y1:y,x2:width-right,y2:y,stroke:'var(--cr-line)','stroke-width':1}));svg.append(node('text',{x:left-9,y:y+4,'text-anchor':'end',fill:'var(--cr-dim)','font-size':10},fmt(BigInt(Math.round(max*(1-i/3))),true)));}
    const line=ps=>{let pen=false;return ps.map((p,i)=>{if(p[state.metric]===null){pen=false;return '';}const s=(pen?'L':'M')+xx(i).toFixed(2)+','+yy(p[state.metric]).toFixed(2);pen=true;return s;}).join(' ');};
    if(current.every(p=>p[state.metric]!==null)&&current.length>1)svg.append(node('path',{d:line(current)+` L${xx(current.length-1)},${top+h} L${xx(0)},${top+h} Z`,fill:'var(--cr-gold)',opacity:.07}));
    if(previous.length)svg.append(node('path',{d:line(previous),fill:'none',stroke:'var(--cr-dim)','stroke-width':1.8,'stroke-dasharray':'5 5'}));
    svg.append(node('path',{d:line(current),fill:'none',stroke:'var(--cr-gold)','stroke-width':2.6,'stroke-linejoin':'round'}));
    for(const i of [...new Set([0,Math.floor((current.length-1)/2),current.length-1])]){const p=current[i],label=p.group==='year'?p.date.slice(0,4):date(p.date,p.group==='month'?{month:'short',year:'numeric'}:{day:'numeric',month:'short'});svg.append(node('text',{x:xx(i),y:height-10,'text-anchor':i===0?'start':i===current.length-1?'end':'middle',fill:'var(--cr-dim)','font-size':11},label));}
    current.forEach((p,i)=>{if(p[state.metric]===null)return;const c=node('circle',{cx:xx(i),cy:yy(p[state.metric]),r:current.length===1?4:3,fill:'var(--cr-gold)'});c.append(node('title',{},date(p.date)+': '+full(p[state.metric])));svg.append(c);});
  }
  function render(){
    root.dir=state.language==='ar'?'rtl':'ltr';root.lang=state.language;document.documentElement.lang=state.language;q('#cr-chart-meta').style.direction=root.dir;
    root.querySelectorAll('[data-text]').forEach(el=>el.textContent=tr(el.dataset.text));q('#cr-language').textContent=state.language==='ar'?'English':'العربية';q('#cr-language').lang=state.language==='ar'?'en':'ar';q('#cr-year-options').label=tr('byYear');
    for(const k of ['period','metric','compare','from','to'])q('#cr-'+k).value=state[k];q('#cr-full').checked=state.full;q('#cr-range').hidden=state.period!=='custom';
    const [a,b]=range();q('#cr-date-label').textContent=date(a)+' — '+date(b);
    q('#cr-error').hidden=!errorKey;if(errorKey)q('#cr-error').textContent=tr(errorKey);
    const live=root.querySelector('.cr-online b'),peak=root.querySelector('.cr-live>span:nth-child(2) b');
    live.textContent=response&&!errorKey?full(response.online):'—';peak.textContent=response?full(response.peak_today):'—';
    root.querySelector('.cr-update').textContent=errorKey?tr('connectionError'):response?(state.language==='ar'?'آخر تحديث: ':'Updated: ')+new Intl.DateTimeFormat(locale(),{hour:'2-digit',minute:'2-digit',timeZone:'UTC'}).format(new Date(response.generated_at))+' UTC':tr('loading');
    root.querySelector('[data-text=lifetimeDates]').textContent=response?(state.language==='ar'?'منذ بدء التتبع: ':'Tracking since: ')+date(first):'';
    for(const k of ['downloads','attacks','gold','elixir','dark'])number('#cr-total-'+k,response?.lifetime[k]??null);
    q('#cr-selected-label').textContent=tr(state.metric);const buckets=response?.buckets||[],n=response?aggregate(buckets,state.metric):null;
    number('#cr-selected-total',errorKey?null:n);number('#cr-active-total',errorKey?null:response?.active??null);
    const prior=response?.comparison_from&&!errorKey,ps=response?.comparison_buckets||[],old=prior?(state.metric==='active'?response.comparison_active:aggregate(ps,state.metric)):null;
    const delta=n!==null&&old!==null&&Number(old)>0?(Number(n)/Number(old)-1)*100:null;
    q('#cr-change').style.color=delta===null?'var(--cr-dim)':delta<0?'var(--cr-red)':'var(--cr-green)';q('#cr-change').textContent=errorKey?'':n===null&&state.metric==='downloads'?tr('downloadMissing'):delta===null?(state.compare==='none'?'':tr('noHistory')):(delta>=0?'↑ ':'↓ ')+Math.abs(delta).toFixed(1)+'% '+tr(delta>=0?'increase':'decrease');
    q('#cr-previous-legend').hidden=!prior;if(prior)q('#cr-previous-legend span').textContent=tr('comparison')+': '+date(response.comparison_from)+' — '+date(response.comparison_to);
    const group=buckets[0]?.group||'day';q('#cr-group-label').textContent=tr({day:'days',month:'months',year:'years'}[group]);
    const body=q('#cr-rows');body.replaceChildren();q('#cr-table-previous').hidden=!prior;
    if(!errorKey)buckets.forEach((p,i)=>{const row=document.createElement('tr');for(const text of [group==='year'?p.date.slice(0,4):date(p.date,group==='month'?{month:'long',year:'numeric'}:undefined),fmt(p[state.metric]),...(prior?[fmt(ps[i]?.[state.metric]??null)]:[])]){const cell=document.createElement('td');cell.textContent=text;row.append(cell);}body.append(row);});chart();
  }
  function validReport(body){
    if(!body||typeof body!=='object'||!body.lifetime||!Array.isArray(body.buckets)||!Array.isArray(body.comparison_buckets)||!Number.isSafeInteger(body.online)||!Number.isSafeInteger(body.active))return false;
    for(const k of ['start_date','end_date'])if(!/^\d{4}-\d{2}-\d{2}$/.test(body[k]||''))return false;
    if(!Number.isFinite(Date.parse(body.generated_at)))return false;
    for(const obj of [body.lifetime,...body.buckets,...body.comparison_buckets])for(const key of ['attacks','gold','elixir','dark','downloads'])if(obj[key]!==null&&!/^\d+$/.test(String(obj[key])))return false;
    for(const obj of [...body.buckets,...body.comparison_buckets])if(!['day','month','year'].includes(obj.group)||!/^\d{4}-\d{2}-\d{2}$/.test(obj.date)||!Number.isSafeInteger(obj.active))return false;
    return true;
  }
  async function get(params,signal){const url=new URL('api.php',window.location.href);url.search=new URLSearchParams({action:'stats',...params});const result=await fetch(url,{signal,credentials:'omit',cache:'no-store',headers:{Accept:'application/json'}});const body=await result.json();if(!result.ok)throw new Error(body.error==='not_configured'?'setupError':'connectionError');if(!validReport(body))throw new Error('connectionError');return body;}
  async function refresh(bootstrap=false){
    const number=++requestNumber;request?.abort();const controller=new AbortController();request=controller;const timeout=setTimeout(()=>controller.abort(),12000);loading=true;errorKey='';q('.cr-update').textContent=tr('loading');q('#cr-selected-total').textContent='…';
    try {
      if(bootstrap){const meta=await get({},controller.signal);if(number!==requestNumber)return;first=meta.start_date;last=meta.end_date;state.from=first;state.to=last;years();}
      const [from,to]=range();if(!from||!to||from>to||from<first||to>last)throw new Error('invalid');
      const result=await get({from,to,compare:state.compare},controller.signal);if(number!==requestNumber)return;
      response=result;first=result.start_date;last=result.end_date;loading=false;render();
    }catch(e){if(number!==requestNumber)return;errorKey=['setupError','invalid'].includes(e.message)?e.message:'connectionError';loading=false;render();}
    finally{clearTimeout(timeout);}
  }
  try{const saved=localStorage.getItem('crb-community-language');if(['ar','en'].includes(saved))state.language=saved;}catch{}
  q('#cr-language').addEventListener('click',()=>{state.language=state.language==='ar'?'en':'ar';try{localStorage.setItem('crb-community-language',state.language);}catch{}render();});
  for(const k of ['period','compare','from','to'])q('#cr-'+k).addEventListener('change',e=>{state[k]=e.target.value;refresh(!response);});
  q('#cr-metric').addEventListener('change',e=>{state.metric=e.target.value;render();});q('#cr-full').addEventListener('change',e=>{state.full=e.target.checked;render();});
  if(globalThis.ResizeObserver)new ResizeObserver(chart).observe(q('.cr-chart'));
  years();render();refresh(true);setInterval(()=>{if(!document.hidden)refresh(!response);},60000);
})();

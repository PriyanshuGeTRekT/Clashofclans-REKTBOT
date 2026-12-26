"""Aggregate reporting, enabled by default with an opt-out setting. Network work never runs on the attack/UI thread.

Local state is separate from accounts. An explicit disabled setting is respected.
Only completed attack deltas and running/paused/idle state leave this module.
"""
import json
from contextlib import contextmanager
import os
from pathlib import Path
import re
import sqlite3
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

ENDPOINT='https://clashvip.io/bot-stats/api.php'
_lock=threading.RLock();_wake=threading.Event();_thread=None;_enabled=None
_KEYS=('total_attacks','gold_gained','elixir_gained','dark_gained')

def _folder():
    from utils.runtime_paths import app_root
    return app_root()

def enabled():
    global _enabled
    if _enabled is None:
        try:
            prefs=json.loads((_folder()/'community-stats.json').read_text(encoding='utf-8'))
            _enabled=prefs.get('enabled', True) is not False if isinstance(prefs,dict) else True
        except (OSError,ValueError,TypeError):_enabled=True
    return _enabled

@contextmanager
def _db():
    folder=_folder();folder.mkdir(parents=True,exist_ok=True)
    db=sqlite3.connect(folder/'community-stats.sqlite3',timeout=.05)
    try:
        db.execute('CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY,value TEXT NOT NULL)')
        db.execute('CREATE TABLE IF NOT EXISTS queue (id TEXT PRIMARY KEY,at INTEGER NOT NULL,body TEXT NOT NULL)')
        yield db
        db.commit()
    except Exception:
        db.rollback();raise
    finally:db.close()

def set_enabled(value):
    global _enabled
    value=bool(value)
    with _lock:
        path=_folder()/'community-stats.json';path.parent.mkdir(parents=True,exist_ok=True)
        tmp=path.with_suffix('.tmp');tmp.write_text(json.dumps({'enabled':value}),encoding='utf-8');os.replace(tmp,path)
        _enabled=value
        stats=getattr(sys.modules.get('main'),'GLOBAL_STATS',None)
        if stats is not None:_baseline(stats)
        if not value and (_folder()/'community-stats.sqlite3').exists():
            with _db() as db:db.execute('DELETE FROM queue')
        if value:_start()
        _wake.set()
    print('[COMMUNITY] Aggregate reporting '+('enabled' if value else 'disabled'))

def _baseline(stats):
    stats._community_baseline=tuple(max(0,int(getattr(stats,key,0) or 0)) for key in _KEYS)

def observe(stats):
    try:
        _baseline(stats)
        if enabled():_start()
    except Exception:pass

def record(stats):
    """Called after the official completed-battle counters have been updated."""
    try:
        values=tuple(max(0,int(getattr(stats,key,0) or 0)) for key in _KEYS)
        before=getattr(stats,'_community_baseline',values);stats._community_baseline=values
        if not enabled():return
        if values[0]-before[0]!=1:return # no guesses/backfill when the counter is discontinuous
        loot=[max(0,n-old) for n,old in zip(values[1:],before[1:])]
        if any(n>cap for n,cap in zip(loot,(100000000,100000000,1000000))):
            print('[COMMUNITY] Skipped an out-of-range battle result');return
        event={'id':str(uuid.uuid4()),'at':int(time.time()),'attacks':1,'gold':loot[0],'elixir':loot[1],'dark':loot[2]}
        with _lock:
            if not enabled():return
            with _db() as db:
                db.execute('DELETE FROM queue WHERE at<?',(int(time.time())-30*86400,))
                if db.execute('SELECT COUNT(*) FROM queue').fetchone()[0]>=10000:
                    print('[COMMUNITY] Local queue full; skipped new report');return
                db.execute('INSERT OR IGNORE INTO queue VALUES (?,?,?)',(event['id'],event['at'],json.dumps(event)))
            _start();_wake.set()
    except Exception:
        # Optional reporting must never cancel an attack or change its counters.
        pass

class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*args,**kwargs):return None

def _request(action,body,identity=None):
    endpoint=urllib.parse.urlsplit(ENDPOINT)
    if endpoint.scheme!='https' or endpoint.hostname!='clashvip.io' or endpoint.port not in (None,443) or endpoint.path!='/bot-stats/api.php' or endpoint.query or endpoint.fragment:
        raise ValueError('Unexpected reporting endpoint')
    headers={'Content-Type':'application/json','Accept':'application/json','User-Agent':'ClashRekt-CommunityStats/1'}
    if identity:headers.update({'X-Installation-Id':identity[0],'X-Installation-Token':identity[1]})
    request=urllib.request.Request(ENDPOINT+'?action='+action,data=json.dumps(body).encode('utf-8'),headers=headers,method='POST')
    with urllib.request.build_opener(_NoRedirect()).open(request,timeout=5) as response:
        raw=response.read(65537)
        if len(raw)>65536:raise ValueError('Response too large')
        return json.loads(raw)

def _identity():
    with _lock:
        with _db() as db:
            row=db.execute("SELECT value FROM settings WHERE key='identity'").fetchone()
            if row:
                data=json.loads(row[0]);return (data['installation_id'],data['token'])
    if not enabled():return None
    data=_request('register',{'version':_version()})
    if not re.fullmatch('[a-f0-9]{32}',data.get('installation_id','')) or not re.fullmatch('[a-f0-9]{64}',data.get('token','')):raise ValueError('Invalid registration')
    with _lock:
        if not enabled():return None
        with _db() as db:db.execute("INSERT OR REPLACE INTO settings VALUES ('identity',?)",(json.dumps(data),))
    return (data['installation_id'],data['token'])

def _status():
    control=getattr(sys.modules.get('control'),'BotControl',None)
    if control and getattr(control,'running',False):return 'paused' if getattr(control,'paused',False) else 'running'
    return 'idle'

def _version():
    try:return (_folder().parent/'VERSION').read_text(encoding='utf-8').strip()[:32]
    except OSError:return ''

def _drain(identity):
    with _lock:
        with _db() as db:rows=db.execute('SELECT id,body FROM queue ORDER BY at,id LIMIT 50').fetchall()
    if not rows or not enabled():return
    result=_request('events',{'events':[json.loads(row[1]) for row in rows]},identity)
    sent={row[0] for row in rows};accepted=result.get('accepted',[]);expired=result.get('expired',[])
    if not isinstance(accepted,list) or not isinstance(expired,list) or any(not isinstance(x,str) or x not in sent for x in accepted+expired):raise ValueError('Invalid acknowledgement')
    with _lock:
        with _db() as db:db.executemany('DELETE FROM queue WHERE id=?',[(x,) for x in accepted+expired])
    if expired:print('[COMMUNITY] Removed expired reports older than 30 days')

def _run():
    next_heartbeat=0;next_attempt=0;delay=15;last_notice=0
    while enabled():
        _wake.wait(15);_wake.clear()
        if not enabled():break
        if time.monotonic()<next_attempt:continue
        try:
            identity=_identity()
            if not identity or not enabled():break
            if time.monotonic()>=next_heartbeat:
                _request('heartbeat',{'state':_status(),'version':_version()},identity);next_heartbeat=time.monotonic()+120
            if enabled():_drain(identity)
            delay=15;next_attempt=time.monotonic()+15
        except Exception:
            # Keep acknowledged events out of the queue; retry only unacknowledged
            # events using the same IDs, including after a crash or lost response.
            if time.monotonic()-last_notice>300:
                print('[COMMUNITY] Statistics service unavailable; reports remain queued');last_notice=time.monotonic()
            next_attempt=time.monotonic()+delay;delay=min(900,delay*2)

def _start():
    global _thread
    with _lock:
        if not enabled():return
        if _thread is None or not _thread.is_alive():
            _thread=threading.Thread(target=_run,name='community-stats',daemon=True);_thread.start();_wake.set()

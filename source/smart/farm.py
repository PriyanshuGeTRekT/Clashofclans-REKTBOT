# smart/farm.py - one bot per emulator instance.
#
# The bot talks to one emulator at a time. A farm starts one extra copy of the bot per emulator
# instance, each with its own settings, logs and (optionally) its own web dashboard. Instances are
# listed on the Smart page as "name=port", for example:  second=5565, third=5575
# Each copy keeps its files in runtime/instances/<name>/ and shares the templates and tools.
#
# The main window's START and STOP work for the extra bots too (24 Dec, GitHub discussion 33: only the
# "Start the farm" button started them, which was easy to miss). The main app leaves one word in
# runtime/instances/<name>/command (start, stop or close); the extra bot looks there every second. So it
# stops the way its own Stop button does, not in the middle of a tap. runtime/instances/<name>/running
# says which process plays there: a main app that was closed hard and opened again still knows it, and
# never puts a second bot on the same emulator.
import json
import os
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

SHARED = ('templates', 'assets', 'Tools', 'CSV')
CLOSE_SECONDS = 12            # an extra bot needs up to about 8 s to stop and close
_procs = {}
_lock = threading.Lock()      # one launch at a time
_stops = 0                    # counts the stops: a launch that is still copying files gives up


def _log(msg):
    print(f'[FARM] {msg}')


def parse(spec, quiet=False):
    """'a=5565, b=5575' -> [('a', '5565'), ('b', '5575')]. Bad entries are dropped."""
    out, names = [], set()
    for part in re.split(r'[,\n;]+', spec or ''):
        # FIX (21 Dec, GitHub issue 10): "Mumu Player 12=16416" was dropped without a word (spaces in
        # the name). Any name works now; it is turned into a folder name (Mumu_Player_12).
        m = re.fullmatch(r'\s*([^=]{1,40}?)\s*=\s*(\d{2,5})\s*', part)
        if m:
            name = re.sub(r'[^A-Za-z0-9_-]+', '_', m.group(1).strip()).strip('_')[:24] or f'emulator{len(out) + 2}'
            base, n = name, 2
            while name.lower() in names:                 # "LDPlayer=5557, LDPlayer=5559": a folder each
                name, n = f'{base}_{n}', n + 1
            names.add(name.lower())
            out.append((name, m.group(2)))
        elif part.strip() and not quiet:
            _log(f'"{part.strip()}" is not name=port, left out')
    return out


def runtime_root():
    """The main runtime folder (the one that holds templates/ and run_bot.py)."""
    return Path(os.environ.get('CRB_MAIN_RUNTIME') or Path(__file__).resolve().parents[2] / 'runtime')


def _refresh_copy(target, copy):
    """Bring a copied folder up to date. FIX (24 Dec): it was copied once and never again, so after an app
    update such an emulator copy went on without the new pictures. Attack scripts (CSV) that are there
    already are left alone: they may have been changed for this emulator."""
    import shutil
    for src in target.rglob('*'):
        dst = copy / src.relative_to(target)
        try:
            if src.is_dir():
                dst.mkdir(parents=True, exist_ok=True)
                continue
            if dst.exists():
                a, b = src.stat(), dst.stat()
                if target.name == 'CSV' or (a.st_size == b.st_size and abs(a.st_mtime - b.st_mtime) < 3):
                    continue
            shutil.copy2(src, dst)
        except OSError as e:                             # in use (adb.exe), read-only: keep the old file
            _log(f'{dst.name} could not be updated: {e}')


def prepare(name, port, base_cfg=None):
    """Create runtime/instances/<name>/ and point its settings at 127.0.0.1:<port>."""
    root = runtime_root()
    inst = root / 'instances' / name
    (inst / 'profiles').mkdir(parents=True, exist_ok=True)
    (inst / 'logs').mkdir(exist_ok=True)
    for shared in SHARED:
        link, target = inst / shared, root / shared
        if target.exists() and not link.exists():
            try:
                os.symlink(target, link, target_is_directory=True)
            except OSError:
                import shutil
                shutil.copytree(target, link)            # no symlink rights (Windows): a copy
        elif target.is_dir() and link.is_dir() and not os.path.samefile(link, target):
            _refresh_copy(target, link)
    cfg_path = inst / 'profiles' / 'config.json'
    try:
        cfg = json.loads(cfg_path.read_text(encoding='utf-8'))
    except Exception:
        cfg = dict(base_cfg or {})
        for secret in ('SMART_TELEGRAM_ENABLED', 'SMART_WEB_ENABLED', 'SMART_FARM_INSTANCES'):
            cfg.pop(secret, None)                        # one remote / one farm list: the main bot's
        # a new copy starts with one account; its own Accounts page can switch on more later
        # FIX (21 Dec, GitHub issue 10): this was forced off on every start, so an emulator copy could
        # never use the accounts logged in on that emulator.
        cfg['MULTI_VILLAGE_ENABLED'] = False
    # MEmu instance n listens on 21503 + 10 * n: such a copy runs as 'memu', so it starts and
    # restarts its own instance through memuc (startup._memu_instance), not the other ones.
    selection, main = 'other', str((base_cfg or {}).get('EMULATOR_SELECTION', '')).lower()
    if main == 'memu' and int(port) >= 21503 and (int(port) - 21503) % 10 == 0:
        selection = 'memu'
    elif main == 'ldplayer':                             # the same for LDPlayer (ldconsole)
        try:
            import startup
            if startup._ld_instance('ldplayer', port):
                selection = 'ldplayer'
        except Exception as e:
            _log(f'LDPlayer could not be asked about port {port}: {e}')
    cfg.update(EMULATOR_SELECTION=selection, EMULATOR_IP='127.0.0.1', EMULATOR_PORT=str(port))
    cfg_path.write_text(json.dumps(cfg, indent=2), encoding='utf-8')
    return inst


def _folder(name):
    return runtime_root() / 'instances' / name


def _alive(name):
    """(pid, port, headless) of the extra bot that is running in this folder, or None."""
    try:
        import psutil
        info = json.loads((_folder(name) / 'running').read_text(encoding='utf-8'))
        proc = psutil.Process(int(info['pid']))
        # Windows gives the number of an ended process to a new one: the start time tells them apart
        if abs(proc.create_time() - float(info['created'])) < 2 and proc.status() != psutil.STATUS_ZOMBIE:
            return proc.pid, str(info['port']), bool(info.get('headless'))
    except Exception:
        pass
    return None


def running():
    """Names of the extra bots that are open (playing or not)."""
    if os.environ.get('CRB_INSTANCE_DIR'):               # an extra bot is not in charge of the others
        return [n for n in list(_procs) if _alive(n)]
    try:
        names = sorted(p.parent.name for p in (runtime_root() / 'instances').glob('*/running'))
    except OSError:
        names = []
    return [n for n in names if _alive(n)]


def ports():
    """The ADB ports the open extra bots play on."""
    return {int(bot[1]) for bot in map(_alive, running()) if bot and bot[1].isdigit()}


def _note_running(name, port, headless, pid):
    import psutil
    try:
        created = psutil.Process(pid).create_time()
    except psutil.Error:                                 # ended at once
        return
    (_folder(name) / 'running').write_text(json.dumps(
        {'pid': pid, 'port': str(port), 'headless': bool(headless), 'created': created}), encoding='utf-8')


def tell(name, word):
    """Leave a word for an extra bot: 'start', 'stop' or 'close'. The last word counts."""
    path = _folder(name) / 'command'
    new = path.with_name('command.new')
    for _ in range(5):
        try:
            new.write_text(word, encoding='utf-8')
            os.replace(new, path)
            return True
        except OSError:                                  # the bot is reading it right now (Windows)
            time.sleep(0.05)
    _log(f'{name} could not be told to {word}')
    return False


def take_command():
    """For the extra bot itself: the word the main app left, or None."""
    inst = os.environ.get('CRB_INSTANCE_DIR')
    if not inst:
        return None
    path = Path(inst) / 'command'
    taken = path.with_name('command.taken')
    try:
        os.replace(path, taken)                          # taken first, read second: no word gets lost
        return taken.read_text(encoding='utf-8').strip() or None
    except OSError:
        return None


def _end(names, seconds=CLOSE_SECONDS):
    """Close these extra bots; one that does not listen is ended after `seconds`."""
    import psutil
    procs = []
    for name in names:
        found = _alive(name)
        if found:
            try:
                procs.append((name, psutil.Process(found[0])))
            except psutil.Error:
                continue
            tell(name, 'close')
    _gone, left = psutil.wait_procs([p for _n, p in procs], timeout=seconds)
    for proc in left:
        try:
            for child in proc.children(recursive=True):
                if 'python' in (child.name() or '').lower():      # venv: the bot is a child of a starter
                    child.kill()
            proc.kill()
        except psutil.Error:
            pass
    # TerminateProcess on Windows returns before the process has finished exiting.
    # Wait under the launch lock. If a process survives, keep tracking it.
    if left:
        _gone, left = psutil.wait_procs(left, timeout=2)
    pending = []
    for name, proc in procs:
        if proc in left:
            pending.append(name)
            _log(f'{name} is still closing')
            continue
        _procs.pop(name, None)
        _log(f'{name} closed')
    return pending


def launch(spec, base_cfg=None, headless=False, autostart=True, main_port=None):
    """Start one bot per listed instance. Returns [(name, port, pid or error text)].

    main_port: the port the main bot plays on. An entry with the same port is left out."""
    with_stops = _stops
    with _lock:
        return _launch(spec, base_cfg, headless, autostart, main_port, with_stops)


def _launch(spec, base_cfg, headless, autostart, main_port, with_stops):
    root = runtime_root()
    results = []
    taken = {str(main_port): 'the main bot'} if main_port else {}
    for index, (name, port) in enumerate(parse(spec, quiet=True)):
        if _stops != with_stops:
            break                                        # STOP was pressed meanwhile
        old = _alive(name)
        if port in taken:                                # two bots on one emulator would fight
            _log(f'{name}: {taken[port]} already plays on port {port}, left out')
            if old and old[1] == port:
                tell(name, 'stop')
            results.append((name, port, f'left out, {taken[port]} plays there'))
            continue
        taken[port] = name
        if old and old[1:] == (port, bool(headless)):
            if autostart:
                tell(name, 'start')
            results.append((name, port, f'already running (pid {old[0]})'))
            continue
        if old:                                          # its port or "without a window" was changed
            if _end([name]):
                results.append((name, port, 'still closing, try again shortly'))
                continue
        inst = prepare(name, port, base_cfg)
        for left in ('command', 'command.taken'):
            try:
                (inst / left).unlink()
            except OSError:
                pass
        if _stops != with_stops:
            break
        env = dict(os.environ, CRB_INSTANCE_DIR=str(inst), CRB_MAIN_RUNTIME=str(root))
        cmd = [sys.executable, str(root / 'run_bot.py')]
        if autostart:
            cmd.append('--autostart')
        if headless:
            cmd += ['--headless', '--web-port', str(8766 + index)]
        try:
            proc = subprocess.Popen(cmd, env=env, cwd=str(root), stdout=subprocess.DEVNULL,
                                    stderr=subprocess.DEVNULL, start_new_session=True)
        except OSError as e:
            results.append((name, port, f'could not start: {e}'))
            continue
        _procs[name] = proc
        _note_running(name, port, headless, proc.pid)
        if _stops != with_stops:
            tell(name, 'stop')
        _log(f'{name} started on port {port} (pid {proc.pid})'
             + (f', dashboard http://127.0.0.1:{8766 + index}/' if headless else ''))
        results.append((name, port, proc.pid))
    return results


def stop_all():
    """STOP: every extra bot stops playing. Its window stays open."""
    global _stops
    _stops += 1
    names = running()
    for name in names:
        tell(name, 'stop')
    return names


def close_soon():
    """The main window is closing: the extra bots start to stop now, close_all() waits for them."""
    global _stops
    _stops += 1
    for name in running():
        tell(name, 'close')


def close_all(seconds=CLOSE_SECONDS):
    """Stop and close every extra bot. Waits until they are gone (not for the window's own thread)."""
    global _stops
    _stops += 1
    mine = _lock.acquire(timeout=seconds)                # a START right after this waits, then starts new ones
    try:
        _end(running(), seconds)
    finally:
        if mine:
            _lock.release()

# crb/devices.py - find running Android emulators/devices over adb (any emulator, any OS).
#
# Lists what `adb devices` already knows, then tries `adb connect` on the usual local ports of the
# common emulators (the first 8 instances of each), so emulators that do not register themselves with
# adb are found too.
import socket
import subprocess
from concurrent.futures import ThreadPoolExecutor

# port -> (preset key, label)
# FIX (21 Dec, GitHub issue 10): only the first two MuMu Player 12 instances were tried (16384, 16416), so a
# third one (16448) was never found. Each emulator numbers its instances by a fixed step: try 8 of each.
INSTANCES = 8
KNOWN_PORTS = {5555: ('ldplayer', 'LDPlayer / BlueStacks / generic'), 7555: ('mumu', 'MuMu Player 6')}
for _n in range(INSTANCES):
    _tag = f' #{_n}' if _n else ''         # numbered like the emulators' own managers (first = 0)
    KNOWN_PORTS.setdefault(16384 + 32 * _n, ('mumu', f'MuMu Player 12{_tag}'))
    KNOWN_PORTS.setdefault(21503 + 10 * _n, ('memu', f'MEmu{_tag}'))
    KNOWN_PORTS.setdefault(5555 + 10 * _n if _n else 5556, ('bluestacks', f'BlueStacks{_tag}'))   # 5556, 5565, 5575...
    KNOWN_PORTS.setdefault(5555 + 2 * _n, ('ldplayer', f'LDPlayer{_tag}'))
    KNOWN_PORTS.setdefault(62001 if not _n else 62024 + _n, ('nox', f'Nox{_tag}'))
_FLAGS = subprocess.CREATE_NO_WINDOW if hasattr(subprocess, 'CREATE_NO_WINDOW') else 0


def _run(args, timeout=8):
    try:
        r = subprocess.run(args, capture_output=True, text=True, timeout=timeout, creationflags=_FLAGS)
        return r.stdout or ''
    except Exception:
        return ''


def _devices(adb_path):
    out = {}
    for line in _run([adb_path, 'devices']).splitlines()[1:]:
        parts = line.split('\t')
        if len(parts) == 2 and parts[0].strip():
            out[parts[0].strip()] = parts[1].strip()
    return out


# Ports two emulators use (BlueStacks 5's first instance and LDPlayer's first / sixth): decided by which
# emulator is running.
SHARED_PORTS = {5555: ('ldplayer', 'bluestacks'), 5565: ('bluestacks', 'ldplayer')}


def _running_preset(choices):
    try:
        import psutil
        import startup
        names = {(p.info.get('name') or '').lower() for p in psutil.process_iter(['name'])}
        for key in choices:
            if names & {n.lower() for n in startup.EMULATOR_CONFIGS.get(key, {}).get('process_names', [])}:
                return key
    except Exception:
        pass
    return choices[0]


def _bluestacks_ports():
    try:
        import startup
        return startup.bluestacks_ports()[0]
    except Exception:
        return []


def _preset_for_port(port):
    if port in _bluestacks_ports() and _running_preset(('other', 'bluestacks')) == 'bluestacks' \
            and _running_preset(('ldplayer', 'bluestacks')) != 'ldplayer':
        return 'bluestacks'
    if port in SHARED_PORTS:
        return _running_preset(SHARED_PORTS[port])
    return KNOWN_PORTS.get(port, ('other', ''))[0]


def preset_for(serial):
    """(preset key or None, host or None, port string or None) for an adb serial."""
    serial = serial.strip()
    if serial.startswith('emulator-'):
        try:
            port = int(serial.split('-')[1]) + 1          # console port + 1 = adb port
        except ValueError:
            return None, None, None
        return _preset_for_port(port), '127.0.0.1', str(port)
    if ':' in serial:
        host, port = serial.rsplit(':', 1)
        if port.isdigit():
            return _preset_for_port(int(port)), host, port
    return 'other', None, None                         # USB device: serial only


def _listening(port, host='127.0.0.1'):
    try:
        with socket.create_connection((host, port), timeout=0.4):
            return True
    except OSError:
        return False


def _may_have_moved(emulator, port):
    """Where the window that had this port can be now: a set of ports, or None for any port of the emulator.
    Empty when the port still belongs to a window. That one is closed or still starting, and another window
    that answers is another village: the bot must never move there by itself."""
    port = int(port)
    if emulator != 'bluestacks':              # the others give every window its own fixed port
        owners = SHARED_PORTS.get(port) or KNOWN_PORTS.get(port, ('', ''))[:1]
        return set() if emulator in owners else None
    try:
        import startup
        windows = startup.bluestacks_windows()
    except Exception:
        windows = []
    if not windows or any(now == port for _chosen, now in windows):
        return set()
    moved = {now for chosen, now in windows if chosen == port and now}
    if moved or any(chosen == port for chosen, _now in windows):
        return moved
    return None if len(windows) == 1 else set()


def find_port(adb_path, emulator, wrong_port, taken=()):
    """The port the chosen emulator answers on when it is not the one in the settings, else None.

    Only when there is no doubt: this window moved (see _may_have_moved), and one window answers or the game
    is installed in only one of them. taken: ports of the other bots."""
    allowed = _may_have_moved(emulator, wrong_port)
    if allowed is not None and not allowed:
        return None
    skip = {str(p) for p in (wrong_port, *taken)}
    found = []
    for serial, label in scan(adb_path):
        key, _host, port = preset_for(serial)
        if port and port not in skip and '(' not in label and key == emulator and (allowed is None or int(port) in allowed):
            found.append((serial, port))
    if len(found) > 1:
        found = [f for f in found if 'package:' in _run(
            [adb_path, '-s', f[0], 'shell', 'pm', 'path', 'com.supercell.clashofclans'])]
    return found[0][1] if len({p for _s, p in found}) == 1 else None


def scan(adb_path):
    """[(serial, description)] of every device that answers (state 'device')."""
    # `adb connect` to a closed port takes ~2 s; a plain socket check takes milliseconds, in parallel.
    ports = list(dict.fromkeys([*KNOWN_PORTS, *_bluestacks_ports()]))
    with ThreadPoolExecutor(max_workers=16) as pool:
        open_ports = [p for p, ok in zip(ports, pool.map(_listening, ports)) if ok]
    known = _devices(adb_path)
    for port in open_ports:
        if f'emulator-{port - 1}' in known:      # already listed by adb (LDPlayer): no second entry
            continue
        _run([adb_path, 'connect', f'127.0.0.1:{port}'], timeout=3)
    found = []
    for serial, state in _devices(adb_path).items():
        key, _host, port = preset_for(serial)
        label = KNOWN_PORTS.get(int(port), (key, 'emulator'))[1] if port and port.isdigit() else 'USB device'
        if state != 'device':
            label += f' ({state})'
        found.append((serial, label))
    # forget the probes that did not answer
    for serial, state in _devices(adb_path).items():
        if state == 'offline' and ':' in serial:
            _run([adb_path, 'disconnect', serial], timeout=3)
    return [f for f in found if '(offline)' not in f[1]]

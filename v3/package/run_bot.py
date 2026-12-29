"""Starts Clash Rekt Bot 3, which is a program of its own and needs no Python.

Version 2 opened this file: its updater does so once after the update, and old shortcuts may point here.
"""
import json
import os
import platform
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def program():
    arm = platform.machine().lower() in ('arm64', 'aarch64')
    system = {'win32': 'windows', 'darwin': 'macos'}.get(sys.platform, 'linux')
    names = [f'{system}-aarch64', f'{system}-x86_64'] if arm else [f'{system}-x86_64']
    if system == 'macos' and not arm and subprocess.run(['sysctl', '-n', 'hw.optional.arm64'], capture_output=True, text=True).stdout.strip() == '1':
        names.insert(0, 'macos-aarch64')      # Python itself runs translated on an Apple chip
    file = 'ClashRektBot.exe' if system == 'windows' else 'ClashRektBot'
    for name in names:
        path = ROOT / 'launcher' / 'bin' / name / file
        if path.is_file():
            if os.name != 'nt':
                path.chmod(path.stat().st_mode | 0o755)
            return path
    sys.exit(f'Clash Rekt Bot 3 has no program for this system ({", ".join(names)})')


def main():
    started = time.time()
    keep = {k: v for k, v in os.environ.items() if not k.startswith(('PYTHON', 'QT_'))}
    app = subprocess.Popen([str(program()), *sys.argv[1:]], cwd=str(ROOT), env=keep,
                           **({'creationflags': 0x208} if os.name == 'nt' else {'start_new_session': True}))
    # The updater of version 2 watches this process: stay until the window is up, and fail when it does not come.
    health = ROOT / '.crb' / 'updates' / 'health.json'
    while time.time() - started < 160:
        code = app.poll()
        try:
            if float(json.loads(health.read_text(encoding='utf-8')).get('at') or 0) >= started - 2:
                return 0
        except (OSError, ValueError, AttributeError):
            pass
        if code is not None:
            return code                       # 0: another window is open already
        time.sleep(0.3)
    return 0


if __name__ == '__main__':
    sys.exit(main())

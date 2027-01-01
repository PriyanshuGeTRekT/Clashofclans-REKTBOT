"""Put the folders and downloads of a version together. Only the standard library.

  package.py folder  <programs> <out> <system>...   the program folder: what an installer brings, or a zip to unpack
  package.py bridge  <programs> <out> [notes.md]    the update for version 2 (one zip for every system) and latest.json
  package.py mac     <programs> <out>               Clash Rekt Bot.app
  package.py linux   <programs> <out> <system>      the tree for dpkg-deb, one per system
  package.py tools   <folder> <out>                 adb and tesseract for Windows, without the parts the bot does not need
  package.py notices <out file>                     licences of the Rust libraries, from `cargo metadata`

CRB_WINDOWS_TOOLS=<out of `tools`> adds adb and tesseract to a folder for Windows, for the installer.
<programs> has a folder per system (windows-x86_64, macos-aarch64, macos-x86_64, linux-x86_64, linux-aarch64) with what cargo built.
"""
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

V3 = Path(__file__).resolve().parent.parent
REPO = V3.parent
SYSTEMS = ('windows-x86_64', 'macos-aarch64', 'macos-x86_64', 'linux-x86_64', 'linux-aarch64')
HOME = 'https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT'
LIST = 'app_manifest.json'
SCRIPTS = ('.sh', '.command')
# what version 2 may replace by itself, see source/updates/engine.py
OLD_DIRS = ('launcher/', 'runtime/templates/', 'runtime/assets/', 'runtime/CSV/', 'runtime/Tools/uiautomator2_data/')
OLD_FILES = ('VERSION', 'README.md', 'runtime/run_bot.py', 'Start Clash Rekt Bot.bat', 'Start Clash Rekt Bot.command', 'start-clash-rekt-bot.sh')
ASSETS = ('runtime/assets/crb_icon.png', 'runtime/assets/Inter-', 'runtime/assets/Rubik-', 'runtime/assets/CRB-Headline', 'runtime/assets/scenes/', 'runtime/assets/trader/', 'runtime/assets/upgrades/')


def version():
    return re.search(r'^version = "(.+?)"', (V3 / 'Cargo.toml').read_text(encoding='utf-8'), re.M).group(1)


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def program(system):
    return f'launcher/bin/{system}/ClashRektBot' + ('.exe' if system.startswith('windows') else '')


def tracked(folder):
    """Only what belongs to the repository: a checkout also has settings, logs and pictures of its user."""
    out = subprocess.run(['git', '-C', str(REPO), 'ls-files', '-z', '--', folder], capture_output=True, check=True).stdout
    return [n for n in out.decode('utf-8').split('\0') if n]


def fill(to, programs, systems):
    """The finished program folder."""
    to = Path(to)
    if to.exists():
        raise SystemExit(f'{to} is there already')
    files = {}
    for n in tracked('runtime/templates') + tracked('runtime/assets') + tracked('runtime/CSV'):
        if not n.startswith('runtime/assets/') or n.startswith(ASSETS):
            files[n] = REPO / n
    jar = 'runtime/Tools/uiautomator2_data/assets/u2.jar'
    files[jar] = REPO / jar
    files['runtime/run_bot.py'] = V3 / 'package/run_bot.py'
    for n in ('bootstrap.sh', 'user_install.sh'):
        files[f'launcher/{n}'] = V3 / 'package' / n
    for n in ('README.md', 'LICENSE.txt'):
        files[n] = REPO / n
    files['launcher/THIRD_PARTY_NOTICES.txt'] = REPO / 'source/THIRD_PARTY_NOTICES.txt'
    files['launcher/Inter-LICENSE.txt'] = REPO / 'website/community-stats/bot-stats-private/discord-assets/Inter-LICENSE.txt'
    for n in ('Rubik-LICENSE.txt', 'CRB-Headline-LICENSE.txt'):
        files[f'launcher/{n}'] = V3 / 'package' / n
    if (V3 / 'package/RUST_LICENSES.txt').is_file():
        files['launcher/RUST_LICENSES.txt'] = V3 / 'package/RUST_LICENSES.txt'
    if any(s.startswith('windows') for s in systems):
        files['Start Clash Rekt Bot.bat'] = V3 / 'package/Start Clash Rekt Bot.bat'
    for s in systems:
        found = [p for p in (Path(programs) / s).iterdir() if p.is_file()]
        if not (Path(programs) / s / Path(program(s)).name).is_file():
            raise SystemExit(f'{programs}/{s} has no program')
        for p in found:
            files[f'launcher/bin/{s}/{p.name}'] = p
    tools = os.environ.get('CRB_WINDOWS_TOOLS')
    if tools and [*systems] == ['windows-x86_64']:
        for p in Path(tools).rglob('*'):
            if p.is_file():
                files[f'runtime/Tools/{p.relative_to(tools).as_posix()}'] = p
    for rel, source in files.items():
        path = to / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, path)
        if runs(rel):
            path.chmod(0o755)
    (to / 'VERSION').write_text(version() + '\n', encoding='utf-8', newline='\n')
    start = '#!/bin/bash\ncd "$(dirname "$0")" && exec bash launcher/bootstrap.sh "$@"\n'
    for n, system in (('Start Clash Rekt Bot.command', 'macos'), ('start-clash-rekt-bot.sh', 'linux')):
        if any(s.startswith(system) for s in systems):
            (to / n).write_text(start, encoding='utf-8', newline='\n')
            (to / n).chmod(0o755)
    return to


def listed(folder, keep=lambda rel: True):
    folder = Path(folder)
    names = sorted(p.relative_to(folder).as_posix() for p in folder.rglob('*') if p.is_file())
    return [n for n in names if n != LIST and keep(n)]


def runs(rel):
    return rel.endswith(SCRIPTS) or Path(rel).name == 'ClashRektBot' or Path(rel).name in ('adb', 'tesseract')


def write_list(folder, names, extra=None):
    files = {}
    for rel in names:
        path = Path(folder) / rel
        files[rel] = {'sha256': sha(path), 'size': path.stat().st_size, **({'x': True} if runs(rel) else {})}
    info = {'schema': 1, 'name': 'Clash Rekt Bot', 'version': version(), **(extra or {}), 'files': files}
    (Path(folder) / LIST).write_text(json.dumps(info, indent=1, sort_keys=True), encoding='utf-8')


def make_zip(folder, names, to):
    with zipfile.ZipFile(to, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for rel in [*names, LIST]:
            info = zipfile.ZipInfo(rel, (2020, 1, 1, 0, 0, 0))      # the same files give the same zip
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = (0o100755 if runs(rel) else 0o100644) << 16
            z.writestr(info, (Path(folder) / rel).read_bytes())


def entry(path):
    return {'name': path.name, 'url': f'{HOME}/releases/download/v{version()}/{path.name}', 'size': path.stat().st_size, 'sha256': sha(path)}


def folder(programs, out, *systems):
    to = fill(out, programs, systems)
    only = {'platform': systems[0], 'program': program(systems[0])} if len(systems) == 1 else {}
    write_list(to, listed(to), only)
    print(to, len(listed(to)), 'files')


def bridge(programs, out, notes=None):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    have = [s for s in SYSTEMS if (Path(programs) / s).is_dir()]
    latest = {'schema': 1, 'name': 'Clash Rekt Bot', 'version': version(), 'tag': f'v{version()}',
              'released': datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ'), 'page': f'{HOME}/releases/tag/v{version()}',
              'notes': Path(notes).read_text(encoding='utf-8') if notes else '', 'min_version': '2.1.0', 'packages': {}}
    # version 2 on a system without a program here would replace itself with something that can't start
    whole = all(any(s.startswith(n) for s in have) for n in ('windows', 'macos-aarch64', 'macos-x86_64', 'linux'))
    if whole:
        tree = fill(out / 'bridge', programs, have)
        names = listed(tree, lambda n: n in OLD_FILES or n.startswith(OLD_DIRS))
        write_list(tree, names)
        path = out / f'ClashRektBot-{version()}-update.zip'
        make_zip(tree, names, path)
        latest['package'] = entry(path)
        shutil.rmtree(tree)
    else:
        print('No update for version 2: a system is missing in', have)
    for s in have:
        tree = fill(out / s, programs, [s])
        names = listed(tree)
        write_list(tree, names, {'platform': s, 'program': program(s)})
        path = out / f'ClashRektBot-{version()}-{s}.zip'
        make_zip(tree, names, path)
        latest['packages'][s] = entry(path)
        shutil.rmtree(tree)
    (out / 'latest.json').write_text(json.dumps(latest, indent=2) + '\n', encoding='utf-8')
    for p in sorted(out.glob('*.zip')):
        print(f'{p.name}  {p.stat().st_size / 1e6:.1f} MB')


def mac(programs, out):
    app = Path(out) / 'Clash Rekt Bot.app' / 'Contents'
    systems = [s for s in SYSTEMS if s.startswith('macos') and (Path(programs) / s).is_dir()]
    if os.environ.get('GITHUB_ACTIONS') and len(systems) < 2:       # the download for everybody needs both
        raise SystemExit(f'Only {systems} in {programs}: the other Mac program is missing')
    (app / 'MacOS').mkdir(parents=True)
    (app / 'Resources').mkdir()
    folder(programs, app / 'Resources' / 'app', *systems)
    (app / 'Info.plist').write_text(f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Clash Rekt Bot</string>
  <key>CFBundleDisplayName</key><string>Clash Rekt Bot</string>
  <key>CFBundleIdentifier</key><string>io.github.priyanshugetrekt.clashrektbot</string>
  <key>CFBundleVersion</key><string>{version().split('-')[0]}</string>
  <key>CFBundleShortVersionString</key><string>{version().split('-')[0]}</string>
  <key>CFBundleExecutable</key><string>start</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
""", encoding='utf-8')
    start = app / 'MacOS' / 'start'
    start.write_text('#!/bin/bash\nAPP="$(cd "$(dirname "$0")/../Resources/app" && pwd)"\n'
                     'exec bash "$APP/launcher/user_install.sh" "$APP" "$HOME/Library/Application Support/Clash Rekt Bot" "$@"\n', encoding='utf-8', newline='\n')
    for p in [start, *(app / 'Resources/app').rglob('*')]:
        if p == start or p.is_file() and runs(p.name):
            p.chmod(0o755)


def linux(programs, out, system):
    root = Path(out)
    folder(programs, root / 'opt/clash-rekt-bot', system)
    chip = {'linux-x86_64': 'amd64', 'linux-aarch64': 'arm64'}[system]
    files = {
        'DEBIAN/control': f"""Package: clash-rekt-bot
Version: {version().replace('-', '~')}
Section: games
Priority: optional
Architecture: {chip}
Depends: bash, libfontconfig1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2
Recommends: tesseract-ocr, adb
Maintainer: PriyanshuGeTRekT <PriyanshuGeTRekT@users.noreply.github.com>
Description: Clash Rekt Bot
 Farms, upgrades and plays Clash of Clans on an Android emulator.
""",
        'usr/bin/clash-rekt-bot': '#!/bin/bash\nexec bash /opt/clash-rekt-bot/launcher/user_install.sh /opt/clash-rekt-bot "${XDG_DATA_HOME:-$HOME/.local/share}/clash-rekt-bot" "$@"\n',
        'usr/share/applications/clash-rekt-bot.desktop': '[Desktop Entry]\nType=Application\nName=Clash Rekt Bot\nExec=clash-rekt-bot\nIcon=clash-rekt-bot\nTerminal=false\nCategories=Game;Utility;\n',
    }
    for rel, text in files.items():
        (root / rel).parent.mkdir(parents=True, exist_ok=True)
        (root / rel).write_text(text, encoding='utf-8', newline='\n')
    icon = root / 'usr/share/icons/hicolor/256x256/apps/clash-rekt-bot.png'
    icon.parent.mkdir(parents=True)
    shutil.copyfile(REPO / 'runtime/assets/crb_icon.png', icon)
    for p in root.rglob('*'):
        p.chmod(0o755 if p.is_dir() or runs(p.name) or p.name == 'clash-rekt-bot' and p.parent.name == 'bin' else 0o644)


def tools(source, out):
    """adb.exe with its two libraries, tesseract.exe with the libraries it really loads and English."""
    source, out = Path(source), Path(out)
    for n in ('adb.exe', 'AdbWinApi.dll', 'AdbWinUsbApi.dll', 'NOTICE.txt'):
        if (source / 'adb' / n).is_file():
            (out / 'adb').mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source / 'adb' / n, out / 'adb' / n)
    here = {p.name.lower(): p for p in (source / 'tesseract').iterdir() if p.is_file()}
    need, todo = set(), ['tesseract.exe']
    while todo:
        n = todo.pop()
        if n in need:
            continue
        need.add(n)
        text = subprocess.run(['objdump', '-p', str(here[n])], capture_output=True, text=True, check=True).stdout
        todo += [d.lower() for d in re.findall(r'DLL Name: (\S+)', text) if d.lower() in here]
    for n in need:
        (out / 'tesseract').mkdir(parents=True, exist_ok=True)
        shutil.copyfile(here[n], out / 'tesseract' / here[n].name)
    for p in [source / 'tesseract/tessdata/eng.traineddata', *(source / 'tesseract/tessdata/configs').glob('*')]:
        to = out / p.relative_to(source)
        to.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(p, to)
    print(len(need), 'files for tesseract,', round(sum(p.stat().st_size for p in out.rglob('*') if p.is_file()) / 1e6), 'MB in all')


def notices(out):
    """Every library in the program with its licence texts, the same text only once."""
    meta = json.loads(subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked'], cwd=V3, capture_output=True, check=True).stdout)
    texts, lines = {}, []
    for p in sorted(meta['packages'], key=lambda p: p['name']):
        if p['source'] is None:
            continue
        lines.append(f"{p['name']} {p['version']}  {p['license'] or 'see its files'}  {p['repository'] or ''}".rstrip())
        here = Path(p['manifest_path']).parent
        for f in sorted(here.glob('*')) + sorted(here.glob('LICENSES/*')):
            if f.is_file() and (f.parent != here or re.match(r'(?i)(licen[sc]e|copying|notice)', f.name)):
                text = '\n'.join(x.rstrip() for x in f.read_text(encoding='utf-8', errors='replace').strip().splitlines())
                texts.setdefault(text, []).append(p['name'])
    body = ['Clash Rekt Bot contains these Rust libraries. Slint, which draws the window, is used under its Royalty-free License 2.0.', '', *lines]
    for text, who in texts.items():
        body += ['', '=' * 80, ', '.join(dict.fromkeys(who)), '=' * 80, text]
    Path(out).write_text('\n'.join(body) + '\n', encoding='utf-8', newline='\n')
    print(len(lines), 'libraries,', len(texts), 'texts')


if __name__ == '__main__':
    what = {'folder': folder, 'bridge': bridge, 'mac': mac, 'linux': linux, 'tools': tools, 'notices': notices}.get(sys.argv[1] if len(sys.argv) > 1 else '')
    if not what:
        raise SystemExit(__doc__)
    what(*sys.argv[2:])

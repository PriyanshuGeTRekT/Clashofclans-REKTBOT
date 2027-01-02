"""Every text a user can see, and what is missing in lang/*.json.

    python tools/texts.py            the count and what is missing per language
    python tools/texts.py list       all texts as JSON
    python tools/texts.py prune      take texts out of lang/*.json that nothing shows any more
"""
import glob, json, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)
read = lambda p: open(p, encoding='utf-8').read()
STR1 = r"'((?:[^'\\\n]|\\.)*)'"
STR2 = r'"((?:[^"\\]|\\[\s\S])*)"'
found = {}


def add(s, where):
    if re.search(r'[A-Za-z]{2}', s):
        found.setdefault(s, where)


def plain(s):
    return re.sub(r'\\\n\s*', '', s).replace("\\'", "'").replace('\\"', '"')


js = read('ui/app.js')
for m in re.finditer(r"\b[tT]\(\s*" + STR1, js):
    add(plain(m.group(1)), 'page')
KEYS = {'Tab', 'ArrowDown', 'ArrowUp', 'Enter', 'Escape', 'Accept', 'Content-Type', 'Backspace', 'Home', 'End'} - {'Home'}
for m in re.finditer(STR1, js):          # tables of texts and texts chosen by a condition
    s = plain(m.group(1))
    if re.match(r"^[A-Z0-9][^<>{}=;$_]*[A-Za-z.!?…%]$", s) and s not in KEYS and not re.match(r'^[A-Z0-9_ .]+$|^\d', s):
        add(s, 'page')
jobs = json.loads(read('ui/jobs.json'))
settings = json.loads(read('crates/core/data/settings.json'))
known = {s['key']: s for s in settings['settings']}
shown = set()


def walk(v, name=None):
    if isinstance(v, dict):
        for k, x in v.items():
            walk(x, k)
    elif isinstance(v, list):
        for x in v:
            walk(x, name)
    elif isinstance(v, str):
        if v in known:
            shown.add(v)
        elif name not in ('id', 'icon', 'group', 'master', 'show') and v[:1] != '@' and re.search('[A-Z]', v):
            add(v, 'jobs')


walk(jobs)
for k in sorted(shown):
    s = known[k]
    add(s['title'], 'setting')
    add(jobs['help'].get(k, s.get('help') or ''), 'setting')
    for c in s['choices'] or []:
        add(c[1], 'choice')
rust = {f: read(f) for f in glob.glob('crates/*/src/**/*.rs', recursive=True)}
for f, text in rust.items():
    text = text.split('#[cfg(test)]')[0]
    for m in re.finditer(r'\bdoing\(\s*' + STR2, text):
        add(plain(m.group(1)), 'doing')
    if f.endswith('panel.rs'):           # only shown on the website, which is in English
        continue
    if f.endswith('cloud.rs'):
        text = text.split('fn obey(&self, turn')[0]
        for m in re.finditer(r'(?:\.end\(turn, |\.refused\(turn, |NO_ANSWER: &str = |Err\(|ok_or\()' + STR2, text):
            add(plain(m.group(1)), 'website')
    for m in re.finditer(r'(?:Halt::Failed|\bErr|ok_or|ok_or_else|\bsay_ask|\bproblem|\bask|\bline)\s*\(\s*(?:\|\| )?(?:Halt::Failed\()?' + STR2, text):
        if 'crates' in f and re.search(r'crates.(app|host.src.(accounts|emulators|devices))', f):
            add(plain(m.group(1)), 'program')
for f in ('app/src/run.rs', 'app/src/lists.rs', 'app/src/window.rs', 'app/src/farm.rs'):
    text = read('crates/' + f).split('#[cfg(test)]')[0]
    text = re.sub(r'const PICTURES.*?\];', '', text, flags=re.S)
    text = re.sub(r'(?:say!|lost)\(.*?\)(?:;|\n)', '', text, flags=re.S)
    for m in re.finditer(STR2, text):
        s = plain(m.group(1))
        if re.match(r'^[A-Z{][^\[\]_/<>=]*[A-Za-z.?!]$', s) and not re.match(r'^[A-Z_0-9]+$', s) and s not in KEYS | {'Cache-Control', 'X-Content-Type-Options', 'Clash Rekt Bot', 'Not found', 'Inter-Regular.ttf', 'Inter-Bold.ttf'} and len(s) > 2:
            add(s, 'program')
for m in re.finditer(r'state:?\s*' + STR2, rust.get(os.path.join('crates', 'clan', 'src', 'games.rs'), '')):
    add(plain(m.group(1)), 'clan games')
for f in glob.glob('crates/window/ui/*.slint'):
    for m in re.finditer(r'Ui\.tr\(' + STR2, read(f)):
        add(plain(m.group(1)), 'window')
for f in glob.glob('crates/window/src/*.rs'):
    text = read(f).split('#[cfg(test)]')[0].replace("'\"'", '')
    for m in re.finditer(r'\b(?:tf?|say|head|pref|switch|toast)\((?:d, )?(?:"[a-z:]*", )?' + STR2, text):
        add(plain(m.group(1)), 'window')
    for m in re.finditer(STR2, text):        # whole sentences, wherever they stand
        if re.match(r'^[A-Z{][^\n]* [^\n]*[.!?…]$', plain(m.group(1))):
            add(plain(m.group(1)), 'window')
found['{0} h'] = found['{0} s'] = 'window'
for name in ('Waydroid', 'Telegram', 'Discord', 'GitHub', 'Clash of Clans', 'MuMu Player', 'English', 'Clash Rekt Bot', 'BlueStacks', 'LDPlayer', 'MEmu', 'NoxPlayer'):
    found.pop(name, None)          # the same in every language
langs = {os.path.basename(f)[:-5]: json.loads(read(f)) for f in sorted(glob.glob('lang/*.json'))}

if __name__ == '__main__':
    what = sys.argv[1] if len(sys.argv) > 1 else ''
    if what == 'list':
        print(json.dumps(sorted(found), ensure_ascii=False, indent=0))
    elif what == 'prune':
        for code, words in langs.items():
            keep = {k: words[k] for k in sorted(words) if k in found or k.startswith('_')}
            with open(f'lang/{code}.json', 'w', encoding='utf-8', newline='\n') as f:
                f.write(json.dumps(keep, ensure_ascii=False, indent=1) + '\n')
            print(code, len(words), '->', len(keep))
    else:
        print(len(found), 'texts,', sum(map(len, found)), 'characters')
        for code, words in langs.items():
            marks = [k for k in found if k in words and sorted(re.findall(r'\{\d\}', k)) != sorted(re.findall(r'\{\d\}', words[k]))]
            print(code, 'missing', sum(k not in words for k in found), 'placeholders wrong', marks[:3])

"""Original colored vector icons for navigation; keep high contrast monochrome."""
from pathlib import Path
from PySide6.QtGui import QIcon
from crb import icons, theme

_cache = {}


def navigation_icon(name, scheme='night', size=26):
    key = (name, scheme, size)
    if key not in _cache:
        source = Path(__file__).resolve().parent / 'assets' / 'navigation' / (name+'.svg')
        if scheme == 'contrast' or not source.is_file():
            _cache[key] = icons.icon(name, theme.colors(scheme)['text'], size)
        else:
            _cache[key] = QIcon(icons.logo_pixmap(str(source), size))
    return _cache[key]

# crb/pickers.py - "which ones" settings: a button that opens a window to tick names (buildings, research,
# pets, equipment, Clan Games challenges) or wall levels. The setting stays a comma separated text; empty means everything.
#
# NEW (24 Dec, idea and first version from a contributor). The pictures are the ones the bot already has
# (runtime/templates) or cut from its own screenshots (runtime/assets/upgrades); a name without one shows
# as text.
import re

from PySide6.QtCore import QSize, Qt, Signal
from PySide6.QtGui import QIcon, QPixmap
from PySide6.QtWidgets import (QDialog, QDialogButtonBox, QGridLayout, QHBoxLayout, QLabel, QLineEdit, QPushButton,
                               QScrollArea, QToolButton, QVBoxLayout, QWidget)

from crb.i18n import N_, tr
from smart import challenges, upgrade_names
from utils.runtime_paths import resolve_resource_path

GROUPS = {'Heroes': N_('Heroes'), 'Defenses': N_('Defenses'), 'Army': N_('Army'), 'Resources': N_('Resources'),
          'Traps': N_('Traps'), 'Troops': N_('Troops'), 'Spells': N_('Spells'),
          'Siege machines': N_('Siege machines'), 'Squads': N_('Squads'), 'Pets': N_('Pets'),
          'Loot and battles': N_('Loot and battles'), 'Destroy buildings': N_('Destroy buildings'),
          'Hero hunting': N_('Hero hunting'), 'Super Troops': N_('Super Troops'),
          'Ores': N_('Ores'), 'Magic items': N_('Magic items'), 'Builder Base': N_('Builder Base')}
FIXED = ('CG_PICK', 'RAID_MEDALS_PICK')     # the bot only knows the names in these lists
_open_window = None                    # the PickDialog that is open now
KEYS = tuple(upgrade_names.LISTS) + ('WALL_LEVELS',)
# names whose picture has another name in templates/tabs
_TAB = {'Barbarian King': 'hero_king', 'Archer Queen': 'hero_queen', 'Minion Prince': 'hero_prince',
        'Grand Warden': 'hero_warden', 'Royal Champion': 'hero_rc', 'Dragon Duke': 'hero_duke',
        'Baby Dragon': 'troop_bdragon', 'Electro Dragon': 'troop_edragon', 'Electro Titan': 'troop_titan',
        'Headhunter': 'troop_head_hunter', 'Apprentice Warden': 'troop_warden_prince',
        'Lightning Spell': 'spell_zap', 'Healing Spell': 'spell_heal', 'Invisibility Spell': 'spell_invis',
        'Earthquake Spell': 'spell_equake', 'Bat Spell': 'spell_bats', 'Ice Block Spell': 'spell_iceblock',
        'Battle Blimp': 'siege_blimp', 'Stone Slammer': 'siege_slammer', 'Siege Barracks': 'siege_barracks',
        'Flame Flinger': 'siege_flame', 'Battle Drill': 'siege_drill', 'Troop Launcher': 'siege_launcher',
        'Sky Wagon': 'siege_wagon', 'Log Launcher': 'siege_loglauncher', 'Wall Wrecker': 'siege_wrecker'}
PICTURE = QSize(72, 45)


def picture(key, name):
    """QPixmap of a name (or wall level), or None."""
    if key == 'WALL_LEVELS':
        files = [f'templates/walls/lvl{name}.png']
    elif key == 'CG_PICK':
        files = [f'templates/clangames/{challenges.FAMILY.get(name)}.png']
    elif key == 'RAID_MEDALS_PICK':
        files = [f'assets/trader/{name.lower().replace(" ", "")}.png']
    else:
        words = re.sub(r'[^a-z ]', '', name.lower()).split()
        files = [f'assets/upgrades/{"".join(words)}.png']
        if name in _TAB:
            files.append(f'templates/tabs/{_TAB[name]}.png')
        elif key == 'UPGRADE_PICK_LAB':
            files.append(f'templates/tabs/spell_{words[0]}.png' if words[-1] == 'spell' else
                         f'templates/tabs/troop_{"_".join(words)}.png')
    for f in files:
        path = resolve_resource_path(f)
        if path.is_file():
            pm = QPixmap(str(path))
            if not pm.isNull():
                return pm.scaled(PICTURE * 2, Qt.KeepAspectRatio, Qt.SmoothTransformation)
    return None


class Tile(QToolButton):
    """One name to tick. Ticked shows as a tick in the text too, not as a colour alone."""

    def __init__(self, name, text, pixmap, parent=None):
        super().__init__(parent)
        self.name, self.text_ = name, text
        self.setObjectName('Pick')
        self.setCheckable(True)
        self.setCursor(Qt.PointingHandCursor)
        self.setAccessibleName(text)
        self.setToolTip(text)
        if pixmap is not None:
            self.setIcon(QIcon(pixmap))
            self.setIconSize(PICTURE)
            self.setToolButtonStyle(Qt.ToolButtonTextUnderIcon)
        self.toggled.connect(self._show)
        self._show(False)

    def _show(self, on):
        self.setText(f'✓ {self.text_}' if on else self.text_)


class PickDialog(QDialog):
    def __init__(self, key, title, value, parent=None):
        super().__init__(parent)
        self.setWindowTitle(title)
        self.walls = key == 'WALL_LEVELS'
        lay = QVBoxLayout(self)
        lay.setContentsMargins(20, 16, 20, 16)
        lay.setSpacing(10)
        hint = QLabel(tr('Nothing ticked means nothing is bought.') if key == 'RAID_MEDALS_PICK' else
                      tr('Nothing ticked means everything.'))
        hint.setObjectName('Help')
        hint.setWordWrap(True)
        top = QHBoxLayout()
        top.addWidget(hint, 1)
        self.search = QLineEdit()
        self.search.setPlaceholderText(tr('Search'))
        self.search.setAccessibleName(tr('Search'))
        self.search.setClearButtonEnabled(True)
        self.search.setMinimumWidth(200)
        self.search.textChanged.connect(self._arrange)
        self.search.setVisible(not self.walls)
        top.addWidget(self.search)
        lay.addLayout(top)

        if self.walls:
            groups = [('', [(str(n), tr('Level {0}').format(n)) for n in upgrade_names.WALL_LEVELS])]
        else:
            groups = [(GROUPS.get(t) or t, [(n, n) for n in g]) for t, g in upgrade_names.LISTS[key][1]]
        inner = QWidget()
        inner.setObjectName('Page')
        self.body = QVBoxLayout(inner)
        self.body.setContentsMargins(10, 4, 10, 8)
        self.body.setSpacing(6)
        self.groups = []                       # (heading, grid widget, grid, tiles)
        for heading, entries in groups:
            head, box = QWidget(), QWidget()
            tiles = [Tile(name, text, picture(key, name), box) for name, text in entries]     # Tab: after the heading
            hl = QHBoxLayout(head)
            hl.setContentsMargins(0, 6, 0, 0)
            label = QLabel(tr(heading) if heading in GROUPS.values() else heading)
            label.setObjectName('RowTitle')
            hl.addWidget(label)
            label.setVisible(bool(heading))
            both = QPushButton(tr('Tick all'))
            both.setObjectName('Ghost')
            both.setAccessibleName(f'{tr("Tick all")}: {label.text() or title}')
            both.clicked.connect(lambda _c=False, ts=tiles: self._tick_all(ts))
            hl.addWidget(both)
            hl.addStretch(1)
            grid = QGridLayout(box)
            grid.setContentsMargins(0, 0, 0, 0)
            grid.setSpacing(6)
            self.body.addWidget(head)
            self.body.addWidget(box)
            self.groups.append((head, box, grid, tiles))
            for t in tiles:
                t.toggled.connect(self._count)
        self.body.addStretch(1)
        self.area = QScrollArea()
        self.area.setWidgetResizable(True)
        self.area.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.area.setWidget(inner)
        lay.addWidget(self.area, 1)

        self.other = QLineEdit()
        self.other.setPlaceholderText(tr('Other names, comma separated (new ones the list does not have yet)'))
        self.other.setAccessibleName(self.other.placeholderText())
        self.other.setVisible(not self.walls and key not in FIXED)
        self.other.textChanged.connect(self._count)
        lay.addWidget(self.other)
        foot = QHBoxLayout()
        self.count = QLabel()
        self.count.setObjectName('Help')
        clear = QPushButton(tr('Clear all'))
        clear.setAutoDefault(False)
        clear.clicked.connect(self._clear)
        box = QDialogButtonBox(QDialogButtonBox.Ok | QDialogButtonBox.Cancel)
        self.buttons = box
        box.button(QDialogButtonBox.Ok).setObjectName('Primary')
        box.button(QDialogButtonBox.Cancel).setText(tr('Cancel'))
        box.accepted.connect(self.accept)
        box.rejected.connect(self.reject)
        foot.addWidget(clear)
        foot.addWidget(self.count, 1)
        foot.addWidget(box)
        lay.addLayout(foot)
        for b in self.findChildren(QPushButton):       # Enter in a text field must not press OK (keyPressEvent)
            b.setAutoDefault(False)
            b.setDefault(False)

        self.key = key
        self.tiles = [t for _h, _b, _g, ts in self.groups for t in ts]
        known = {t.name: t for t in self.tiles}
        rest = []
        for word in upgrade_names.chosen(value) if self.walls else upgrade_names.wanted(key, value):
            tile = known.get(word)
            if tile:
                tile.setChecked(True)
            else:
                rest.append(word)
        self.other.setText(', '.join(rest))
        screen = (parent.screen() if parent else self.screen()).availableGeometry()
        self.resize(min(820, screen.width() - 80), min(460 if len(self.tiles) <= 20 else 680, screen.height() - 80))
        self.ensurePolished()
        for t in self.tiles:
            t.ensurePolished()
        self._widest = max(t.sizeHint().width() for t in self.tiles) + self.fontMetrics().horizontalAdvance('✓ ')
        self._arrange()
        self._count()

    def _tick_all(self, tiles):
        shown = [t for t in tiles if not t.isHidden()]
        on = not all(t.isChecked() for t in shown)
        for t in shown:
            t.setChecked(on)

    def _clear(self):
        for t in self.tiles:
            t.setChecked(False)
        self.other.clear()

    def _count(self, *_a):
        self.count.setText(describe(self.value(), self.key))

    def _arrange(self, *_a):
        """The tiles that match the search, in as many columns as fit."""
        words = self.search.text().strip().lower()
        letters = upgrade_names.letters(words)      # "pekka" and "x bow" find P.E.K.K.A and X-Bow
        room = self.width() - 80                 # the window's and the list's margins, the scroll bar
        columns = max(1, (room + 6) // (self._widest + 6))
        width = (room - 6 * (columns - 1)) // columns
        for head, box, grid, tiles in self.groups:
            shown = [t for t in tiles if words in t.text_.lower() or (letters and letters in upgrade_names.letters(t.text_))]
            for t in tiles:
                grid.removeWidget(t)
                t.setVisible(t in shown)
            for i, t in enumerate(shown):
                t.setFixedSize(width, max(q.sizeHint().height() for q in tiles))
                grid.addWidget(t, i // columns, i % columns, Qt.AlignLeft)
            head.setVisible(bool(shown))
            box.setVisible(bool(shown))

    def keyPressEvent(self, event):
        """Enter ticks a tile, presses the button it is on, or ticks the only name a search left. It never
        closes the window from a text field: with nothing ticked that would mean "everything"."""
        if event.key() not in (Qt.Key_Return, Qt.Key_Enter):
            return super().keyPressEvent(event)
        at = self.focusWidget()
        if isinstance(at, (Tile, QPushButton)):
            at.click()
        elif at is self.search and self.search.text().strip():
            shown = [t for t in self.tiles if not t.isHidden()]
            if len(shown) == 1:
                shown[0].setChecked(True)
                self.search.selectAll()
        event.accept()

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if hasattr(self, '_widest'):
            self._arrange()

    def value(self):
        out = [t.name for t in self.tiles if t.isChecked()]
        if not self.walls:
            # a typed name of the list counts as ticked, whatever way it was written
            out = upgrade_names.wanted(self.key, ', '.join(out + [self.other.text()]))
        return ', '.join(out)


def describe(value, key=''):
    n = len(upgrade_names.chosen(value))
    return tr('{0} chosen').format(n) if n else tr('Nothing') if key == 'RAID_MEDALS_PICK' else tr('Everything')


class PickField(QPushButton):
    """The setting on its page: a button that says how many are chosen and opens the window."""
    valueChanged = Signal(object)

    def __init__(self, key, title, parent=None):
        super().__init__(parent)
        self.key, self.title = key, title
        self._value = ''
        self.setMinimumWidth(160)
        self.clicked.connect(self._open)
        self.setValue('')

    def value(self):
        return self._value

    def setValue(self, v):
        self._value = '' if v is None else str(v)
        self.setText(describe(self._value, self.key))
        self.setAccessibleName(f'{self.title}: {self.text()}')

    def _open(self):
        global _open_window
        dlg = _open_window = PickDialog(self.key, self.title, self._value, self.window())
        ok = dlg.exec() == QDialog.Accepted
        _open_window = None
        if ok and dlg.value() != self._value:
            self.setValue(dlg.value())
            self.valueChanged.emit(self._value)
        dlg.deleteLater()


def close_open():
    """Close a window that is open without saving: the bot started (from Telegram, the web page or by itself)
    or another account is shown now, so its OK would go to the wrong settings."""
    if _open_window is not None:
        _open_window.reject()

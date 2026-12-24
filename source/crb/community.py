# crb/community.py - the way to our Discord server from inside the app (NEW, 24 Dec).
#
#   * a button at the top right of every page;
#   * one question after the first start and after an update, never while another window is open and
#     never in a copy nobody looks at (no window, extra bots of a farm). "Join" and "Don't ask again"
#     end it for good; "Maybe later" waits for the next update.
# The app only opens the invite in the browser: nothing is sent, and no Discord account is needed.
import os

from PySide6.QtCore import QSize, QTimer, Qt, QUrl
from PySide6.QtGui import QDesktopServices
from PySide6.QtWidgets import QApplication, QDialog, QHBoxLayout, QLabel, QPushButton, QVBoxLayout

from crb import icons, theme
from crb.i18n import N_, tr

INVITE_URL = 'https://discord.gg/AA4f52nqcj'
FIRST_ASK_MS = 6_000                  # after "Clash Rekt Bot was updated" (updates_ui.py shows it at 4 s)
RETRY_MS = 3_000                      # while another window is open
WHY = [N_('Help with setup from other players'), N_('News about every new version first'),
       N_('Giveaways, and votes on what comes next')]


def should_ask(prefs, version, environ=os.environ):
    """Once per version, until the user joined or said no. `prefs` are the app's own preferences."""
    if environ.get('CRB_HEADLESS') or environ.get('CRB_INSTANCE_DIR'):
        return False
    return not prefs.get('discord_done') and prefs.get('discord_asked') != version


class Community:
    def __init__(self, window):
        self.w = window
        self.dialog = None

    # ---------------------------------------------------------------- the button
    def build_button(self):
        b = QPushButton(tr('  Join our Discord'))
        b.setObjectName('Discord')
        b.setCursor(Qt.PointingHandCursor)
        b.setIcon(icons.icon('discord', '#FFFFFF', 20))
        b.setIconSize(QSize(20, 20))
        b.setToolTip(tr('Help, news and giveaways: opens our Discord server in the browser'))
        b.setAccessibleName(tr('Join our Discord'))
        b.clicked.connect(self.join)
        return b

    def join(self):
        self.w.store.save_ui_prefs(discord_done=True)
        QDesktopServices.openUrl(QUrl(INVITE_URL))

    # ---------------------------------------------------------------- the question
    def start(self):
        if should_ask(self.w.store.ui_prefs(), theme.APP_VERSION):
            QTimer.singleShot(FIRST_ASK_MS, self.ask)

    def ask(self):
        if self.dialog is not None or getattr(self.w, 'updating', False):
            return
        if not should_ask(self.w.store.ui_prefs(), theme.APP_VERSION):      # joined with the button meanwhile
            return
        if QApplication.activeModalWidget() is not None or not self.w.isVisible() or self.w.isMinimized():
            QTimer.singleShot(RETRY_MS, self.ask)
            return
        self.w.store.save_ui_prefs(discord_asked=theme.APP_VERSION)
        d = QDialog(self.w)
        d.setObjectName('DiscordDialog')
        d.setWindowTitle(tr('Join our Discord'))
        d.setWindowModality(Qt.WindowModal)
        d.setMinimumWidth(480)
        lay = QVBoxLayout(d)
        lay.setContentsMargins(24, 22, 24, 20)
        lay.setSpacing(12)
        head = QHBoxLayout()
        head.setSpacing(14)
        logo = QLabel()
        logo.setPixmap(icons.pixmap('discord', '#5865F2' if self.w.scheme != 'contrast' else '#FFFFFF', 44))
        head.addWidget(logo, 0, Qt.AlignTop)
        text = QVBoxLayout()
        title = QLabel(tr('Clash Rekt Bot is on Discord'))
        title.setObjectName('CardTitle')
        title.setWordWrap(True)
        text.addWidget(title)
        sub = QLabel(tr('Meet the other players and get help when something is stuck. It is free.'))
        sub.setObjectName('Help')
        sub.setWordWrap(True)
        text.addWidget(sub)
        head.addLayout(text, 1)
        lay.addLayout(head)
        for line in WHY:
            row = QHBoxLayout()
            row.setSpacing(10)
            tick = QLabel()
            tick.setPixmap(icons.pixmap('check', theme.colors(self.w.scheme)['success'], 18))
            row.addWidget(tick, 0, Qt.AlignTop)
            label = QLabel(tr(line))
            label.setWordWrap(True)
            row.addWidget(label, 1, Qt.AlignTop)
            lay.addLayout(row)
        lay.addSpacing(4)

        def button(caption, name, slot):
            b = QPushButton(caption)
            b.setProperty('role', name)
            b.setAccessibleName(caption.strip())
            b.clicked.connect(slot)
            return b

        join = button(tr('  Join our Discord'), 'join', lambda: (d.accept(), self.join()))
        join.setObjectName('Discord')
        join.setIcon(icons.icon('discord', '#FFFFFF', 20))
        join.setMinimumHeight(44)
        join.setDefault(True)
        lay.addWidget(join)
        rest = QHBoxLayout()
        never = button(tr("Don't ask again"), 'never',
                       lambda: (self.w.store.save_ui_prefs(discord_done=True), d.reject()))
        never.setObjectName('Ghost')
        later = button(tr('Maybe later'), 'later', d.reject)
        rest.addWidget(never)
        rest.addStretch(1)
        rest.addWidget(later)
        lay.addLayout(rest)
        d.finished.connect(self._closed)
        self.dialog = d
        d.open()

    def _closed(self, _code):
        d, self.dialog = self.dialog, None
        if d is not None:
            d.deleteLater()

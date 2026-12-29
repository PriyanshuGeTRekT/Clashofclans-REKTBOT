"""Optional reporting control, independent of bot accounts and attack settings."""
from PySide6.QtWidgets import QHBoxLayout, QLabel, QMessageBox, QPushButton

import community_stats
from crb.i18n import tr
from crb.widgets import Card, SettingRow, ToggleSwitch


def _save(parent, value):
    """Store the choice. False when it could not be written."""
    try:
        community_stats.set_enabled(value)
        return True
    except Exception:
        QMessageBox.warning(parent, 'Clash Rekt Bot', tr('Could not save the setting.'))
        return False


def build_card(scheme):
    card = Card(tr('Community statistics'), '', 'info', scheme)
    switch = ToggleSwitch(scheme)
    switch.setChecked(community_stats.enabled())
    text = tr('On unless you turn it off. Sends the number of attacks, the loot and whether the bot is running to '
              'clashvip.io, with a random ID. No account names and no screenshots. Turning it off deletes what has '
              'not been sent yet; totals sent before stay.')
    card.add(SettingRow(tr('Share community statistics'), text, switch))

    def changed(value):
        if not _save(card, value):
            switch.blockSignals(True)
            switch.setChecked(community_stats.enabled())
            switch.blockSignals(False)
    switch.toggled.connect(changed)
    card.switch = switch
    if community_stats.enabled():
        community_stats._start()
    return card


def build_notice(scheme, prefs, seen, switch=lambda: None):
    """Shown on the dashboard until it is answered once: sharing is on by default, so the app says so itself.
    seen() stores the answer, switch() gives the switch on the settings page. None when there is nothing to say."""
    if (prefs or {}).get('community_notice_seen') or not community_stats.enabled():
        return None
    card = Card(tr('Community statistics'), '', 'info', scheme)
    text = QLabel(tr('Clash Rekt Bot shares the number of attacks, the loot and whether it is running with '
                     'clashvip.io, with a random ID. No account names and no screenshots. You can change this at '
                     'any time under Appearance & Help.'))
    text.setObjectName('Help')
    text.setWordWrap(True)
    card.add(text)
    keep, off = QPushButton(tr('Keep it on')), QPushButton(tr('Turn it off'))
    row = QHBoxLayout()
    row.addWidget(keep)
    row.addWidget(off)
    row.addStretch(1)
    card.body.addLayout(row)

    def answer(value):
        if not value:
            if not _save(card, False):
                return
            other = switch()
            if other is not None:
                other.blockSignals(True)
                other.setChecked(False)
                other.blockSignals(False)
        seen()
        card.hide()
    keep.clicked.connect(lambda: answer(True))
    off.clicked.connect(lambda: answer(False))
    card.keep, card.off = keep, off
    return card

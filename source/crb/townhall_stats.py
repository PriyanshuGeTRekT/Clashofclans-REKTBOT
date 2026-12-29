"""Compact, collapsible session histogram; independent of game input and classification."""
from pathlib import Path
from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QPixmap
from PySide6.QtWidgets import QFrame, QHBoxLayout, QLabel, QProgressBar, QPushButton, QVBoxLayout, QWidget
from crb import icons, theme
from crb.i18n import N_, tr
from crb.widgets import Card


class TownHallStatsCard(Card):
    collapsedChanged = Signal(bool)

    def __init__(self, scheme='night'):
        super().__init__(tr('Town Halls attacked'),
                         tr('Completed farming attacks this session. Levels are estimates; unclassified attacks are counted as Unknown.'),
                         'village', scheme)
        self._counts = {}
        self._order = None
        self._collapsed = False
        self.count_labels, self.cells, self.percent_labels, self.bars = {}, {}, {}, {}
        self.toggle_details = QPushButton(tr('Collapse details'))
        self.toggle_details.setObjectName('SidebarToggle')
        self.toggle_details.setCheckable(True)
        self.toggle_details.clicked.connect(self.set_collapsed)
        self.head.addWidget(self.toggle_details)
        summary_row = QHBoxLayout()
        self.metric_labels = {}
        for key, title in [('total', N_('Attacks')), ('classified', N_('Classified')), ('unknown', N_('Unknown'))]:
            tile = QFrame(); tile.setObjectName('TownHallCell')
            row = QHBoxLayout(tile); row.setContentsMargins(16, 12, 16, 12)
            label = QLabel(tr(title)); label.setObjectName('Help')
            value = QLabel('0'); value.setObjectName('StatValue'); value.setAccessibleName(tr(title))
            row.addWidget(label, 1); row.addWidget(value)
            summary_row.addWidget(tile, 1)
            self.metric_labels[key] = value
        self.body.addLayout(summary_row)
        self.details = QWidget()
        details_layout = QVBoxLayout(self.details)
        details_layout.setContentsMargins(0, 8, 0, 0); details_layout.setSpacing(6)
        self.summary = QLabel(); self.summary.setObjectName('Help'); self.summary.setWordWrap(True)
        details_layout.addWidget(self.summary)
        self.coverage_note = QLabel(tr('Coverage measures classified attacks, not classification accuracy.'))
        self.coverage_note.setObjectName('Help'); self.coverage_note.setWordWrap(True)
        details_layout.addWidget(self.coverage_note)
        self.rows_layout = QVBoxLayout(); self.rows_layout.setContentsMargins(0, 6, 0, 6); self.rows_layout.setSpacing(6)
        artwork = Path(__file__).resolve().parent / 'assets' / 'townhalls'
        for level in [*range(1, 20), None]:
            cell = QFrame(); cell.setObjectName('TownHallCell')
            row = QHBoxLayout(cell); row.setContentsMargins(12, 9, 12, 9); row.setSpacing(14)
            name = f'TH{level}' if level else tr('Unknown')
            image = QLabel(); image.setFixedSize(48, 48); image.setAlignment(Qt.AlignCenter)
            pixmap = QPixmap(str(artwork / f'th{level:02}.png')) if level else QPixmap()
            if pixmap.isNull(): pixmap = icons.pixmap('village', theme.colors(scheme)['muted'], 32)
            image.setPixmap(pixmap.scaled(48, 48, Qt.KeepAspectRatio, Qt.SmoothTransformation))
            row.addWidget(image)
            label = QLabel(name); label.setObjectName('RowTitle'); label.setMinimumWidth(62); label.setWordWrap(True)
            row.addWidget(label)
            bar = QProgressBar(); bar.setRange(0, 1000); bar.setTextVisible(False)
            bar.setFixedHeight(8); bar.setMinimumWidth(55)
            color = theme.colors(scheme)['gold' if level else 'muted']
            bar.setStyleSheet(f'QProgressBar {{ border: none; border-radius: 4px; min-height: 0px; background: {theme.colors(scheme)["surface3"]}; }}'
                             f'QProgressBar::chunk {{ border-radius: 4px; background: {color}; }}')
            row.addWidget(bar, 1)
            percent = QLabel('0%'); percent.setObjectName('Help'); percent.setMinimumWidth(48)
            percent.setAlignment(Qt.AlignCenter); row.addWidget(percent)
            value = QLabel('0'); value.setObjectName('TownHallCount'); value.setMinimumWidth(38)
            value.setAlignment(Qt.AlignCenter); value.setAccessibleName(tr('Attacks against {0}').format(name))
            row.addWidget(value)
            self.cells[level] = cell; self.count_labels[level] = value
            self.percent_labels[level] = percent; self.bars[level] = bar
        details_layout.addLayout(self.rows_layout)
        self.empty_label = QLabel(tr('No completed attacks yet.')); self.empty_label.setObjectName('Help')
        details_layout.addWidget(self.empty_label)
        self.show_all = QPushButton(tr('Show all levels')); self.show_all.setCheckable(True)
        self.show_all.toggled.connect(lambda _on: self.set_counts(self._counts))
        details_layout.addWidget(self.show_all, 0, Qt.AlignTrailing)
        self.body.addWidget(self.details)
        self.set_counts({})
        self.set_collapsed(False, emit=False)

    def set_scheme(self, scheme):
        for level, bar in self.bars.items():
            color = theme.colors(scheme)['gold' if level else 'muted']
            bar.setStyleSheet(f'QProgressBar {{ border: none; border-radius: 4px; min-height: 0px; background: {theme.colors(scheme)["surface3"]}; }}'
                             f'QProgressBar::chunk {{ border-radius: 4px; background: {color}; }}')

    def set_collapsed(self, collapsed, emit=True):
        collapsed = bool(collapsed); changed = collapsed != self._collapsed
        self._collapsed = collapsed
        self.details.setVisible(not collapsed)
        self.toggle_details.blockSignals(True); self.toggle_details.setChecked(collapsed); self.toggle_details.blockSignals(False)
        text = tr('Show details') if collapsed else tr('Collapse details')
        self.toggle_details.setText(text); self.toggle_details.setAccessibleName(text); self.toggle_details.setToolTip(text)
        self.toggle_details.setProperty('expanded', not collapsed)
        if emit and changed: self.collapsedChanged.emit(collapsed)

    def set_counts(self, counts):
        # Snapshot counters; periodic refresh must preserve folding and filter choices.
        counts = dict(counts or {})
        self._counts = {level: max(0, int(counts.get(level, 0) or 0)) for level in self.cells}
        classified = sum(self._counts[level] for level in range(1, 20))
        unknown = self._counts[None]; total = classified + unknown
        for key, value in [('total', total), ('classified', classified), ('unknown', unknown)]:
            self.metric_labels[key].setText(f'{value:,}')
        for level, count in self._counts.items():
            self.count_labels[level].setText(f'{count:,}')
            share = count * 100 / total if total else 0
            self.percent_labels[level].setText(f'{share:.1f}%'); self.bars[level].setValue(round(share * 10))
            self.bars[level].setAccessibleName(tr('{0}% of attacks').format(f'{share:.1f}'))
            cell = self.cells[level]; active = count > 0
            if cell.property('active') != active:
                cell.setProperty('active', active); cell.style().unpolish(cell); cell.style().polish(cell)
                for child in cell.findChildren(QLabel): child.style().unpolish(child); child.style().polish(child)
        order = tuple(sorted(self.cells, key=lambda level: (-self._counts[level], level is None, -(level or 0))))
        if order != self._order:
            for cell in self.cells.values(): self.rows_layout.removeWidget(cell)
            for level in order: self.rows_layout.addWidget(self.cells[level])
            self._order = order
        for level, cell in self.cells.items(): cell.setVisible(self.show_all.isChecked() or self._counts[level] > 0)
        self.empty_label.setVisible(total == 0 and not self.show_all.isChecked())
        coverage = round(classified * 100 / total) if total else 0
        self.summary.setText(tr('Classification coverage: {0}% ({1}/{2})').format(coverage, classified, total))
        self.show_all.setText(tr('Hide zero-count levels') if self.show_all.isChecked() else tr('Show all levels'))

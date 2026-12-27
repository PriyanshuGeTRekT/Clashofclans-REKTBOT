"""Read-only Builder Base dashboard; no ADB calls on the UI thread."""
import time
from PySide6.QtWidgets import QLabel, QHBoxLayout, QWidget
from crb.fold_card import FoldCard
from crb.i18n import tr, N_
from builder_status import initial

# Literal markers keep the states visible to the translation catalogue.
STATUS_LABELS = {
    'Not visited': N_('Not visited'), 'Finding battle': N_('Finding battle'),
    'Stage 1': N_('Stage 1'), 'Stage 2': N_('Stage 2'),
    'Battle finished': N_('Battle finished'), 'Between battles': N_('Between battles'),
    'Visit finished': N_('Visit finished'), 'Collecting Elixir Cart': N_('Collecting Elixir Cart'),
}
LABELS = [('gold', N_('Builder gold')), ('elixir', N_('Builder elixir')),
          ('attacks', N_('Builder Base attacks')), ('status', N_('Battle status')),
          ('resources_at', N_('Last village reading')), ('cart_at', N_('Last cart collection'))]


class BuilderDashboard(FoldCard):
    def __init__(self, scheme='night', collapsed=False):
        super().__init__(tr('Builder Base'), 'builder', scheme, collapsed)
        hint = QLabel(tr('Resources are the last village reading, not loot gained.'), self.details)
        hint.setObjectName('Help'); hint.setWordWrap(True)
        self.details_layout.addWidget(hint)
        self.values = {}
        for key, title in LABELS:
            row = QWidget(self); layout = QHBoxLayout(row)
            layout.setContentsMargins(0, 3, 0, 3)
            label = QLabel(tr(title), row); label.setObjectName('Help')
            value = QLabel(row); value.setObjectName('CompactValue'); value.setWordWrap(True)
            value.setAccessibleName(tr(title))
            layout.addWidget(label, 1); layout.addWidget(value)
            self.values[key] = value; self.details_layout.addWidget(row)
        self.refresh(None, False, False)

    def refresh(self, stats, running, paused):
        data = getattr(stats, 'builder_base', None) or initial()
        for key in ('gold', 'elixir'):
            value = data.get(key)
            self.values[key].setText(f'{value:,}' if value is not None else tr('Not read yet'))
        self.values['attacks'].setText(str(data.get('attacks', 0)))
        status = data.get('status', 'Not visited')
        self.values['status'].setText(tr('Paused') if paused else tr('Stopped') if not running and stats is not None
                                     else tr(STATUS_LABELS.get(status, N_('Not visited'))))
        for key in ('resources_at', 'cart_at'):
            stamp = data.get(key)
            self.values[key].setText(time.strftime('%H:%M:%S', time.localtime(stamp)) if stamp else tr('Not read yet'))

        self.set_summary(tr('Builder Base attacks') + ': ' + self.values['attacks'].text()
                         + ' | ' + self.values['status'].text())

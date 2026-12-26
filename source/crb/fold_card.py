"""A compact section summary with independently collapsible existing controls."""
from PySide6.QtCore import Signal
from PySide6.QtWidgets import QLabel,QPushButton,QWidget,QVBoxLayout
from crb.widgets import Card
from crb.i18n import tr


class FoldCard(Card):
    collapsedChanged=Signal(bool)

    def __init__(self,title,icon_name,scheme='night',collapsed=True):
        super().__init__(title,'',icon_name,scheme)
        self.toggle=QPushButton();self.toggle.setObjectName('SidebarToggle');self.toggle.setCheckable(True)
        self.head.addWidget(self.toggle)
        self.summary=QLabel();self.summary.setObjectName('Help');self.summary.setWordWrap(True)
        self.body.addWidget(self.summary)
        self.details=QWidget();self.details_layout=QVBoxLayout(self.details)
        self.details_layout.setContentsMargins(0,8,0,0);self.details_layout.setSpacing(8)
        self.body.addWidget(self.details)
        self.toggle.clicked.connect(self.set_collapsed)
        self._collapsed=None
        self.set_collapsed(collapsed,emit=False)

    def set_collapsed(self,collapsed,emit=True):
        collapsed=bool(collapsed);changed=collapsed!=self._collapsed;self._collapsed=collapsed
        self.details.setVisible(not collapsed)
        self.toggle.blockSignals(True);self.toggle.setChecked(collapsed);self.toggle.blockSignals(False)
        text=tr('Show details') if collapsed else tr('Collapse details')
        self.toggle.setText(text);self.toggle.setAccessibleName(text);self.toggle.setToolTip(text)
        self.toggle.setProperty('expanded',not collapsed)
        if changed and emit:self.collapsedChanged.emit(collapsed)

    def set_summary(self,text):self.summary.setText(text)

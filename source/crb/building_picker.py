"""Positive building-type selection saved using stable IDs per account."""
from PySide6.QtCore import Signal,QSize,Qt
from PySide6.QtGui import QIcon,QPixmap
from PySide6.QtWidgets import (QPushButton,QDialog,QVBoxLayout,QHBoxLayout,QLabel,
                              QScrollArea,QWidget,QGridLayout,QCheckBox,QDialogButtonBox)
from crb.i18n import tr
from pathlib import Path
from crb.game_art import artwork,PETS


class PetArtworkButton(QPushButton):
    """Read-only pet names/artwork; the Pet House upgrade toggle stays separate."""
    def __init__(self,parent=None):
        super().__init__(tr('Show pet names and pictures'),parent)
        self.clicked.connect(self.show_pets)

    def show_pets(self):
        dialog=QDialog(self);dialog.setWindowTitle(tr('Hero Pets'));dialog.resize(680,560)
        layout=QVBoxLayout(dialog)
        note=QLabel(tr('Pet pictures and names. Pet upgrade settings are controlled separately.'))
        note.setWordWrap(True);layout.addWidget(note)
        scroll=QScrollArea();scroll.setWidgetResizable(True)
        page=QWidget();page.setObjectName('Page');grid=QGridLayout(page)
        for index,(key,name) in enumerate(PETS):
            cell=QWidget();body=QVBoxLayout(cell)
            icon=QLabel();picture=artwork(key,'pets')
            if picture:icon.setPixmap(QPixmap(str(picture)).scaled(64,64,Qt.KeepAspectRatio,Qt.SmoothTransformation))
            icon.setAlignment(Qt.AlignCenter);body.addWidget(icon)
            title=QLabel(tr(name)+'\n'+name);title.setAlignment(Qt.AlignCenter);title.setWordWrap(True)
            body.addWidget(title);grid.addWidget(cell,index//3,index%3)
        scroll.setWidget(page);layout.addWidget(scroll,1)
        close=QPushButton(tr('Close'));close.clicked.connect(dialog.accept);layout.addWidget(close)
        dialog.exec()

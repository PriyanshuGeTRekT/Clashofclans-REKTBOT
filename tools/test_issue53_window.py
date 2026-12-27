"""Build the real window offline in a temporary configuration directory."""
import os,sys,tempfile
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1]
os.environ['QT_QPA_PLATFORM']='offscreen'
os.environ['APP_LAUNCH_DIR']=tempfile.mkdtemp(prefix='crb_issue53_ui_')
os.environ.pop('CRB_INSTANCE_DIR',None)
sys.path[:0]=[str(ROOT/'source'),str(ROOT/'source/ui')]
from PySide6.QtWidgets import QApplication
from crb.window import MainWindow
from crb.store import SettingsStore
from crb.updates_ui import UpdateController
from crb.community import Community
app=QApplication.instance() or QApplication([])
from crb import theme
theme.load_fonts(str(ROOT/'runtime/assets'))
with patch.object(SettingsStore,'apply_emulator'),patch.object(UpdateController,'start'), \
     patch.object(Community,'start'),patch.object(MainWindow,'_smart_init'):
    window=MainWindow()
    assert 'HOME_ATTACK_ONLY' in window.rows
    assert not window.rows['HOME_ATTACK_ONLY'].control.isChecked()
    assert hasattr(window,'builder_dashboard')
    window.resize(1280,900);window.show();app.processEvents();window._refresh_stats()
    window.builder_dashboard.toggle.click();app.processEvents()
    assert not window.builder_dashboard.details.isVisible()
    assert window.store.ui_prefs()['builder_dashboard_collapsed'] is True
    window.builder_dashboard.toggle.click();app.processEvents()
    assert window.builder_dashboard.details.isVisible()
    assert window.store.ui_prefs()['builder_dashboard_collapsed'] is False
    window.grab().save(str(ROOT/'artifacts/issue53-window.png'))
    window.hide();window.stats_timer.stop()
sys.stdout=sys.__stdout__;sys.stderr=sys.__stderr__
print('Real window built offline; attack-only switch and BB dashboard present.')

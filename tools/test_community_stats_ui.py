import os
os.environ['QT_QPA_PLATFORM']='offscreen'
from pathlib import Path
import sys,tempfile,importlib.util
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1];SRC=ROOT/'source'
sys.path[:0]=[str(SRC),str(ROOT/'source'),str(ROOT/'source/ui')]
from PySide6.QtWidgets import QApplication
from crb import i18n
from crb.widgets import ToggleSwitch
import community_stats
spec=importlib.util.spec_from_file_location('addon_ui',SRC/'crb/community_stats_ui.py')
ui=importlib.util.module_from_spec(spec);spec.loader.exec_module(ui)
app=QApplication([])
with tempfile.TemporaryDirectory() as tmp,patch.object(community_stats,'_folder',lambda:Path(tmp)),patch.object(community_stats,'_start'),patch.object(community_stats,'_request') as network:
    for lang in ('ar','en'):
        community_stats._enabled=False;i18n.set_language(lang)
        card=ui.build_card('night');card.resize(700,300);card.show();app.processEvents()
        sw=card.findChildren(ToggleSwitch)[0]
        assert not sw.isChecked();network.assert_not_called()
        sw.setChecked(True);assert community_stats.enabled()
        sw.setChecked(False);assert not community_stats.enabled()
        network.assert_not_called();card.hide();card.deleteLater();app.processEvents()
    # The dashboard notice: once, and "Turn it off" really does it.
    community_stats._enabled=True;seen=[]
    other=ToggleSwitch('night');other.setChecked(True)
    card=ui.build_notice('night',{},lambda:seen.append(1),lambda:other)
    card.off.click();assert seen and not community_stats.enabled() and not other.isChecked();network.assert_not_called()
    community_stats._enabled=True;community_stats.set_enabled(True);seen.clear()
    card=ui.build_notice('night',{},lambda:seen.append(1));card.keep.click();assert seen and community_stats.enabled()
    assert ui.build_notice('night',{'community_notice_seen':True},None) is None
    community_stats.set_enabled(False);assert ui.build_notice('night',{},None) is None
app.closeAllWindows();del card,other,sw
for w in app.topLevelWidgets():w.deleteLater()
app.processEvents()
print('PASS: AR/EN saved off preference respected; toggle changes preference without HTTP on UI thread')

"""Dashboard summaries and independent collapse; fake stats/settings only."""
import os
os.environ['QT_QPA_PLATFORM']='offscreen'
from pathlib import Path
import sys,unittest
from types import SimpleNamespace
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1];sys.path[:0]=[str(ROOT/'source'),str(ROOT/'source/ui')]
from PySide6.QtWidgets import QApplication,QWidget,QVBoxLayout
from PySide6.QtGui import QFontDatabase
from PySide6.QtCore import Qt
from crb import theme,i18n,schema
from crb.window import MainWindow
from stats import Stats
# Synthetic statistics must never start the reporting worker.
patch('community_stats._start').start()
app=QApplication.instance() or QApplication([])
for name in ('segoeui.ttf','segoeuib.ttf'):QFontDatabase.addApplicationFont('C:/Windows/Fonts/'+name)
theme.load_fonts(str(ROOT/'runtime/assets'))
OUT=ROOT/'artifacts/dashboard-folds';OUT.mkdir(parents=True,exist_ok=True)

class Preview(QWidget):
    scheme='night'
    running=paused=False
    _page_dashboard=MainWindow._page_dashboard
    _scroll=MainWindow._scroll
    _dashboard_fold=MainWindow._dashboard_fold
    _refresh_dashboard_summaries=MainWindow._refresh_dashboard_summaries
    _refresh_stats=MainWindow._refresh_stats
    _sync_compact_controls=lambda *args:None
    _hero_clicked=_changed=lambda *args:None
    def __init__(self,prefs=None):
        super().__init__();self.rows={};self.prefs=prefs or {};self.saved={}
        self.store=SimpleNamespace(save_ui_prefs=lambda **kw:self.saved.update(kw))
        self.worker=SimpleNamespace(stats=None)
        self.page,_=self._page_dashboard()
        layout=QVBoxLayout(self);layout.setContentsMargins(0,0,0,0);layout.addWidget(self.page)

class Tests(unittest.TestCase):
    def test_live_summaries_and_fold_preservation(self):
        i18n.set_language('ar');theme.use_language_fonts('ar');app.setLayoutDirection(Qt.RightToLeft)
        app.setFont(theme.base_font());app.setStyleSheet(theme.stylesheet('night',1,True))
        w=Preview();w.resize(1150,900);w.show();app.processEvents()
        cards=[w.session_stats_card,w.stars_card,w.quick_card]
        self.assertTrue(all(c.details.isHidden() for c in cards))
        self.assertEqual(w.saved,{})
        s=Stats();s.gold_gained=24999526;s.elixir_gained=25876065;s.dark_gained=221818
        for n in [0,1,1,2,3]:s.total_attacks+=1;s.record_stars(n)
        s.record_townhall(19)
        with patch.dict(sys.modules,{'main':SimpleNamespace(GLOBAL_STATS=s)}):w._refresh_stats()
        self.assertIn('24,999,526',w.tiles['gold'].value.text())
        self.assertIn('7',w.stars_card.summary.text());self.assertIn('1.4',w.stars_card.summary.text())
        for key in schema.QUICK_KEYS[:3]:w.rows['quick:'+key].control.setChecked(True)
        w._refresh_dashboard_summaries();self.assertIn('3/9',w.quick_card.summary.text())
        w.session_stats_card.toggle.click();self.assertFalse(w.session_stats_card.details.isHidden())
        self.assertTrue(w.quick_card.details.isHidden());self.assertEqual(w.saved,{'dashboard_stats_collapsed':False})
        w.session_stats_card.toggle.click();app.processEvents();w.grab().save(str(OUT/'collapsed-ar.png'))
        for c in cards:c.toggle.click()
        app.processEvents();w.grab().save(str(OUT/'expanded-ar.png'))
        with patch.dict(sys.modules,{'main':SimpleNamespace(GLOBAL_STATS=s)}):w._refresh_stats()
        self.assertTrue(all(not c.details.isHidden() for c in cards))
        w.hide();w.deleteLater();app.processEvents()
    def test_restore_and_english(self):
        i18n.set_language('en');theme.use_language_fonts('en');app.setLayoutDirection(Qt.LeftToRight)
        w=Preview({'dashboard_stats_collapsed':False,'dashboard_quick_collapsed':True,'dashboard_stars_collapsed':False})
        self.assertFalse(w.session_stats_card.details.isHidden());self.assertTrue(w.quick_card.details.isHidden())
        self.assertFalse(w.stars_card.details.isHidden());self.assertEqual(w.saved,{})
        self.assertIn('0/9',w.quick_card.summary.text())
        w.deleteLater();app.processEvents()

if __name__=='__main__':unittest.main()

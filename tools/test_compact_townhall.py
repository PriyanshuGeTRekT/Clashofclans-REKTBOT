"""Real Qt card checks; no bot worker, emulator, or live configuration."""
import os
os.environ['QT_QPA_PLATFORM']='offscreen'
from pathlib import Path
import sys,unittest,json
from types import SimpleNamespace
ROOT=Path(__file__).resolve().parents[1]
sys.path[:0]=[str(ROOT/'source'),str(ROOT/'source/ui')]
from PySide6.QtWidgets import QApplication,QWidget,QVBoxLayout
from PySide6.QtGui import QFontDatabase
from PySide6.QtCore import Qt
from crb import theme,i18n
from crb.townhall_stats import TownHallStatsCard
app=QApplication.instance() or QApplication([])
for f in ('segoeui.ttf','segoeuib.ttf'):
    QFontDatabase.addApplicationFont('C:/Windows/Fonts/'+f)
theme.load_fonts(str(ROOT/'runtime/assets'))
OUT=ROOT/'artifacts/townhall-compact-native';OUT.mkdir(parents=True,exist_ok=True)

class CompactTests(unittest.TestCase):
    def setUp(self):
        i18n.set_language('ar');theme.use_language_fonts('ar')
        app.setLayoutDirection(Qt.RightToLeft);app.setFont(theme.base_font())
        app.setStyleSheet(theme.stylesheet('night',1,True))
        self.card=TownHallStatsCard();self.card.resize(1100,600);self.card.show();app.processEvents()
    def tearDown(self):self.card.hide();self.card.deleteLater();app.processEvents()
    def test_counts_sort_filter_and_zero(self):
        c=self.card;c.set_counts({19:8,18:3,17:1,None:5});app.processEvents()
        self.assertEqual([k for k in c._order if not c.cells[k].isHidden()],[19,None,18,17])
        self.assertEqual([c.metric_labels[k].text() for k in ('total','classified','unknown')],['17','12','5'])
        self.assertEqual(c.percent_labels[19].text(),'47.1%')
        self.assertIn('71%',c.summary.text())
        c.show_all.click();self.assertTrue(all(not cell.isHidden() for cell in c.cells.values()))
        c.show_all.click();self.assertTrue(c.cells[1].isHidden());app.processEvents()
        c.adjustSize();app.processEvents();c.resize(1100,c.sizeHint().height());app.processEvents()
        self.assertLess(c.height(),800)
        c.grab().save(str(OUT/'expanded.png'))
        c.set_counts({});self.assertTrue(c.empty_label.isVisible())
        self.assertEqual(c.metric_labels['total'].text(),'0')
        self.assertTrue(all(bar.value()==0 for bar in c.bars.values()))
    def test_fold_refresh_and_summary(self):
        c=self.card;events=[];c.collapsedChanged.connect(events.append)
        c.set_counts({19:8,None:5});c.toggle_details.click();app.processEvents()
        self.assertTrue(c.details.isHidden());self.assertTrue(c.metric_labels['total'].isVisible())
        c.set_counts({19:9,18:3,17:1,None:5});app.processEvents()
        self.assertTrue(c.details.isHidden());self.assertEqual(c.metric_labels['total'].text(),'18')
        self.assertEqual(events,[True])
        c.adjustSize();c.resize(1100,c.sizeHint().height());app.processEvents();c.grab().save(str(OUT/'collapsed.png'))
        c.toggle_details.click();self.assertFalse(c.details.isHidden());self.assertEqual(events,[True,False])
    def test_saved_preference_in_dashboard(self):
        from crb.window import MainWindow
        saved={}
        class Preview(QWidget):
            scheme='night';prefs={'townhall_stats_collapsed':True}
            _page_dashboard=MainWindow._page_dashboard
            _dashboard_fold=MainWindow._dashboard_fold
            _refresh_dashboard_summaries=MainWindow._refresh_dashboard_summaries
            _scroll=MainWindow._scroll
            _hero_clicked=_changed=lambda *args:None
        preview=Preview();preview.rows={};preview.store=SimpleNamespace(save_ui_prefs=lambda **kw:saved.update(kw))
        page,_=preview._page_dashboard();c=preview.townhall_stats_card
        self.assertTrue(c.details.isHidden());self.assertEqual(saved,{})
        c.toggle_details.click();self.assertEqual(saved,{'townhall_stats_collapsed':False})
        page.hide();page.deleteLater();preview.deleteLater();app.processEvents()
    def test_english_and_light_theme(self):
        i18n.set_language('en');theme.use_language_fonts('en');app.setLayoutDirection(Qt.LeftToRight)
        app.setStyleSheet(theme.stylesheet('day',1,False))
        c=TownHallStatsCard('day');c.set_counts({None:2});c.show();app.processEvents()
        c.set_scheme('contrast')
        self.assertIn(theme.colors('contrast')['gold'],c.bars[19].styleSheet())
        self.assertEqual(c.toggle_details.text(),'Collapse details')
        self.assertEqual(c.metric_labels['classified'].text(),'0')
        self.assertEqual(c.percent_labels[None].text(),'100.0%')
        c.toggle_details.click();self.assertEqual(c.toggle_details.text(),'Show details')
        c.hide();c.deleteLater();app.processEvents()

if __name__=='__main__':
    result=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(CompactTests))
    (OUT/'verification.json').write_text(json.dumps({'tests':result.testsRun,'failures':len(result.failures),'errors':len(result.errors),'bot_started':False},indent=2),encoding='utf-8')
    sys.exit(not result.wasSuccessful())

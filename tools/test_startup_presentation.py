"""Static startup banner and child widgets must never open orphan windows."""
import os
os.environ['QT_QPA_PLATFORM']='offscreen'
from pathlib import Path
import sys,unittest
ROOT=Path(__file__).resolve().parents[1]
sys.path[:0]=[str(ROOT/'source'),str(ROOT/'source/ui')]
from PySide6.QtCore import QObject,QEvent
from PySide6.QtWidgets import QApplication,QWidget,QLineEdit
from crb.app import show_startup_splash
from crb.widgets import SettingRow
app=QApplication.instance() or QApplication([])
class StartupTests(unittest.TestCase):
 def test_settings_labels_never_show_as_windows(self):
  shown=[]
  class Watch(QObject):
   def eventFilter(self,obj,event):
    if event.type()==QEvent.Show and isinstance(obj,QWidget) and obj.isWindow():shown.append(obj)
    return False
  watch=Watch();app.installEventFilter(watch)
  try:
   rows=[SettingRow('Setting','Help text',QLineEdit()) for _ in range(200)]
   self.assertEqual(shown,[])
   self.assertTrue(all(row.help.parentWidget() is row for row in rows))
  finally:app.removeEventFilter(watch)
 def test_static_banner_fits_screen_and_closes(self):
  show_startup_splash(app);s=app._startup_splash
  self.assertTrue(s.isVisible());self.assertFalse(s.pixmap().isNull())
  self.assertFalse(hasattr(s,'_movie'))
  self.assertAlmostEqual(s.width()/s.height(),16/9,places=2)
  self.assertLessEqual(s.width(),720)
  w=QWidget();w.show();s.finish(w)
  self.assertFalse(s.isVisible());w.close();s.deleteLater()
if __name__=='__main__':unittest.main()

"""Full native window, in-memory settings, inert worker, no live emulator/config."""
from pathlib import Path
import os,sys,json,traceback
from unittest.mock import patch
os.environ['QT_QPA_PLATFORM']='offscreen'
ROOT=Path(__file__).resolve().parents[1];STAGE=ROOT
os.environ['APP_LAUNCH_DIR']=str(STAGE/'runtime')
sys.path[:0]=[str(STAGE/'source'),str(STAGE/'source/ui')]
from PySide6.QtCore import QObject,Signal,Qt
from PySide6.QtGui import QFontDatabase
from PySide6.QtWidgets import QApplication,QScrollArea
from crb import window as module,theme,schema
from crb.store import SettingsStore
from crb.updates_ui import UpdateController
from ui import bot_worker
from stats import Stats
# Synthetic statistics must never start the reporting worker.
patch('community_stats._start').start()
OUT=ROOT/'artifacts/native-v3';OUT.mkdir(parents=True,exist_ok=True)
app=QApplication([])
for name in ('segoeui.ttf','segoeuib.ttf','tahoma.ttf'):QFontDatabase.addApplicationFont('C:/Windows/Fonts/'+name)
theme.load_fonts(str(STAGE/'runtime/assets'))
class Worker(QObject):
    status=Signal(str);config_changed=Signal(object);prompt_continue=Signal(str,str);finished=Signal()
    stats=None
    def isRunning(self):return False
class Store:
    language='ar'
    def __init__(self):
        self.profile=None;self.cfg={s['key']:s['default'] for s in schema.BY_KEY.values()};self.saved={};self.cm=self
    def load(self,*args):return self.cfg.copy()
    def get(self,key,cfg=None):return (cfg or self.cfg).get(key)
    def set(self,key,value):self.cfg[key]=SettingsStore._coerce(schema.BY_KEY[key],value);return self.cfg[key]
    def ui_prefs(self):return dict(language=self.language,scheme='night',text_scale=1.0)
    def save_ui_prefs(self,**kw):self.saved.update(kw)
    def apply_emulator(self):return ('ldplayer','127.0.0.1','5555')
    def save(self,*args):raise AssertionError('Unexpected disk write')
def events():
    for _ in range(4):app.processEvents()
failures=[];cases=[]
def check(ok,reason):
    if not ok:failures.append(reason)
with patch.object(module,'SettingsStore',Store),patch.object(bot_worker,'BotWorker',Worker),patch.object(UpdateController,'start',lambda self:None),patch('crb.community.Community.start',lambda self:None),patch.object(module.MainWindow,'_smart_init',lambda self:None),patch.object(module.MainWindow,'_refresh_profiles',lambda self:None),patch.object(module.MainWindow,'_enabled_profiles',lambda self:[]):
    for language in ('ar','en'):
        Store.language=language;app.setLayoutDirection(Qt.RightToLeft if language=='ar' else Qt.LeftToRight)
        w=module.MainWindow();w.show();events()
        stats=Stats();stats.total_attacks=17;stats.gold_gained=6450000;stats.elixir_gained=5360000;stats.dark_gained=34000
        stats.start_time-=2770;stats.stars_0=2;stats.stars_1=6;stats.stars_2=6;stats.stars_3=3
        for k,v in {19:8,18:3,17:1,None:5}.items():stats.townhall_attacks[k]=v
        with patch('main.GLOBAL_STATS',stats):w._refresh_stats()
        w._set_running(True)
        for scale in (1.0,1.5):
            w.scale=scale;w.apply_theme();events()
            for width,height in [(774,500),(800,600),(1024,768),(1280,720),(1366,768),(1600,1000),(1920,1080),(3840,2160)]:
                w.resize(width,height);events()
                check(w.width()<=width+1 and w.height()<=height+1,f'{language}/{scale}/{width}: forced size {w.width()}x{w.height()}')
                for page in w.pages:
                    w.go(page);events();label=f'{language}/{scale}/{width}/{page}'
                    for button in (w.btn_start,w.btn_pause,w.btn_stop,w.btn_recover):
                        pos=button.mapTo(w,button.rect().topLeft())
                        check(pos.x()>=0 and pos.y()>=0 and pos.x()+button.width()<=w.width()+1 and pos.y()+button.height()<=w.height()+1,label+': footer')
                    area=w.pages[page][3]
                    if isinstance(area,QScrollArea):check(area.horizontalScrollBar().maximum()==0,label+': horizontal scroll '+str(area.horizontalScrollBar().maximum()))
                    cases.append(label)
                w.go('dashboard');events()
                if language=='ar' and scale==1 and width in (800,1024,1600):w.grab().save(str(OUT/f'native-{width}-ar.png'))
        w.scale=1;w.apply_theme();w.resize(800,600);events()
        w._set_sidebar_collapsed(False);events()
        check(w._drawer_open and w.sidebar_slot.width()==72,language+': drawer open')
        w.drawer_backdrop.click();events();check(not w._drawer_open,language+': drawer close')
        w.resize(1600,1000);events();w._set_sidebar_collapsed(True);events()
        check(w.sidebar_slot.width()==72,language+': saved rail')
        check(w.store.saved.get('sidebar_collapsed') is True,language+': saved preference')
        w._set_sidebar_collapsed(False);events();check(w.sidebar_slot.width()>72,language+': expand wide')
        w.find_setting(schema.title('ATTACK_MIN_GOLD'));events();check(w._current_page=='attack',language+': search')
        check(not w.rows['ATTACK_MIN_GOLD'].control.isEnabled(),language+': settings locked')
        w._set_running(False);w._changed('ATTACK_MIN_GOLD',321000)
        check(w.store.cfg['ATTACK_MIN_GOLD']==321000,language+': binding')
        w.hide()
(OUT/'verification.json').write_text(json.dumps({'cases':len(cases),'failures':failures,'no_live_worker':True},indent=2),encoding='utf-8')
sys.__stdout__.write(json.dumps({'cases':len(cases),'failures':failures},indent=2)+'\n');sys.__stdout__.flush()
if failures:raise AssertionError(str(len(failures))+' native layout checks failed')

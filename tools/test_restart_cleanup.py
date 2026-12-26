"""Regression: shutdown must preserve a venv restart interpreter and its launcher."""
import ast
import os
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
import sys
import subprocess
import time
import psutil
root=Path(__file__).resolve().parents[1]
tree=ast.parse((root/'source/crb/app.py').read_text(encoding='utf-8-sig'))
node=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='cleanup_children')
scope={'os':os}
exec(compile(ast.Module(body=[node],type_ignores=[]),'cleanup','exec'),scope)
class Process:
    def __init__(self,pid,name='pythonw.exe',kids=()):self.pid=pid;self.label=name;self.kids=kids;self.ended=False
    def children(self,recursive=False):return list(self.kids)
    def name(self):return self.label
    def terminate(self):self.ended=True
child=Process(102);launcher=Process(101,kids=[child]);helper=Process(103);emulator=Process(104,'dnplayer.exe')
parent=Process(os.getpid(),kids=[launcher,child,helper,emulator])
fake=SimpleNamespace(Process=lambda pid:{parent.pid:parent,101:launcher}[pid],Error=psutil.Error,wait_procs=lambda *a,**k:None)
with patch.dict(sys.modules,{'psutil':fake,'startup':SimpleNamespace(EMULATOR_CONFIGS={'ld':{'process_names':['dnplayer.exe']}}),'updates.client':SimpleNamespace(KEEP_PIDS={101})}),patch.dict(os.environ,{'CRB_INSTANCE_DIR':'test'}):
    scope['cleanup_children']()
assert helper.ended and not any(p.ended for p in (launcher,child,emulator))
print('PASS: restart tree preserved; ordinary helpers stopped; emulator preserved')

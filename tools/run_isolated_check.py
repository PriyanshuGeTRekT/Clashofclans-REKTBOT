"""Run one test script; Windows test host skips legacy device DLL detach callbacks."""
import sys,runpy,os,traceback
target=sys.argv[1];sys.argv=sys.argv[1:];code=0
try:runpy.run_path(target,run_name='__main__')
except SystemExit as exc:code=exc.code if isinstance(exc.code,int) else (1 if exc.code else 0)
except BaseException:
    traceback.print_exc(file=sys.__stderr__);code=1
for stream in (sys.__stdout__,sys.__stderr__):stream.flush()
if os.name=='nt':
    import ctypes
    k=ctypes.WinDLL('kernel32',use_last_error=True);k.GetCurrentProcess.restype=ctypes.c_void_p
    k.TerminateProcess.argtypes=[ctypes.c_void_p,ctypes.c_uint];k.TerminateProcess(k.GetCurrentProcess(),code)
os._exit(code)

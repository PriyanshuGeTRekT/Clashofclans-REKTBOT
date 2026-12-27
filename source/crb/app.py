# crb/app.py - start the Clash Rekt Bot GUI.
import os
import sys

from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QApplication

from crb import icons, theme

ASSETS = os.path.join(os.path.dirname(__file__), 'assets')


def _app_icon():
    """Window/taskbar icon rendered from the logo (cached as runtime/assets/crb_icon.*)."""
    from utils.runtime_paths import resolve_resource_path
    out_dir = str(resolve_resource_path('assets'))
    ico = os.path.join(out_dir, 'crb_icon.ico')
    png = os.path.join(out_dir, 'crb_icon.png')
    logo = os.path.join(ASSETS, 'logo.svg')
    try:
        if not os.path.exists(png) or os.path.getmtime(png) < os.path.getmtime(logo):
            icons.write_app_icons(logo, out_dir)
    except Exception as exc:
        print(f'[CRB] could not write the app icon: {exc}')
    return QIcon(ico if os.name == 'nt' and os.path.exists(ico) else png)


def _set_app_id():
    if os.name == 'nt':
        try:
            import ctypes
            ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID('ClashRektBot.App')
        except Exception:
            pass


def create_app():
    _set_app_id()
    app = QApplication.instance() or QApplication(sys.argv)
    app.setApplicationName(theme.APP_NAME)
    app.setApplicationDisplayName(theme.APP_NAME)
    from utils.runtime_paths import ensure_runtime_dirs, resolve_resource_path
    ensure_runtime_dirs()
    theme.load_fonts(str(resolve_resource_path('assets')))
    app.setWindowIcon(_app_icon())
    return app



def show_startup_splash(app):
    """Display a single branded surface while the main window is constructed."""
    from PySide6.QtCore import Qt
    from PySide6.QtGui import QColor, QFont, QPainter, QPixmap
    from PySide6.QtWidgets import QSplashScreen
    image = QPixmap(460, 220)
    image.fill(QColor('#121723'))
    painter = QPainter(image)
    painter.setPen(QColor('#f2f4f8'))
    painter.setFont(QFont('Segoe UI', 23, QFont.Bold))
    painter.drawText(image.rect().adjusted(20, 35, -20, -65), Qt.AlignCenter,
                     'CLASH REKT BOT')
    painter.setPen(QColor('#b4bfce'))
    painter.setFont(QFont('Segoe UI', 11))
    painter.drawText(image.rect().adjusted(20, 110, -20, -20), Qt.AlignCenter,
                     'Loading...')
    painter.end()
    # Fit the supplied still image without cropping or distorting it.
    from PySide6.QtCore import QSize
    banner = QPixmap(os.path.join(ASSETS, 'startup-banner.png'))
    if not banner.isNull():
        screen = app.primaryScreen().availableGeometry()
        image = banner.scaled(QSize(min(720, int(screen.width() * .8)),
                                    min(405, int(screen.height() * .8))),
                              Qt.KeepAspectRatio, Qt.SmoothTransformation)
    splash = QSplashScreen(image)
    app._startup_splash = splash
    splash.show()
    splash.repaint()
    app.processEvents()


def cleanup_children():
    """End helper processes the bot started (adb readers, popup watcher) but never the emulator."""
    if not os.environ.get('CRB_INSTANCE_DIR'):
        try:                                              # extra bots of a farm: let them stop properly
            from smart import farm
            farm.close_all()
        except Exception:
            pass
    try:
        import psutil
        import startup
        keep = {n.lower() for cfg in startup.EMULATOR_CONFIGS.values() for n in cfg['process_names']}

        def is_emulator(p):
            try:
                return (p.name() or '').lower() in keep
            except Exception:
                return False
        try:
            from updates.client import KEEP_PIDS          # the updater waits for this app to close
        except Exception:
            KEEP_PIDS = set()
        # Windows venv python(w).exe can be a launcher with the real interpreter
        # underneath it. Preserve the entire restart/updater tree, not just its
        # launcher, or shutdown kills the interpreter waiting to relaunch us.
        protected = set(KEEP_PIDS)
        for pid in tuple(protected):
            try:
                protected.update(c.pid for c in psutil.Process(pid).children(recursive=True))
            except psutil.Error:
                pass
        kids = [c for c in psutil.Process(os.getpid()).children(recursive=True)
                if not is_emulator(c) and c.pid not in protected]
        for c in kids:
            try:
                c.terminate()
            except Exception:
                pass
        psutil.wait_procs(kids, timeout=3)
    except Exception:
        pass


def run(window_hook=None):
    app = create_app()
    from crb.window import MainWindow
    window = MainWindow()
    worker_started = False

    def remember_start():
        nonlocal worker_started
        worker_started = True

    window.worker.started.connect(remember_start)
    if window_hook:
        window_hook(window)
    # Resolve layouts before the first visible frame.
    if window.layout():
        window.layout().activate()
    window.show()
    splash = getattr(app, '_startup_splash', None)
    if splash is not None:
        splash.finish(window)
        splash.deleteLater()
        app._startup_splash = None
    code = app.exec()
    cleanup_children()
    # When no worker ran, Qt can release its resources during normal Python shutdown.
    # A hard exit here can crash the Windows process while unloading Qt libraries.
    if os.name == 'nt' and not worker_started:
        raise SystemExit(code)
    # uiautomator2's reader thread sits in a native read until its adb child (just ended above) closes;
    # give it a moment, and keep faulthandler from logging the process teardown itself (an access
    # violation reported while os._exit unloads modules under a blocked thread, 11 Nov). All state is
    # saved by now.
    import time
    time.sleep(0.5)
    try:
        import faulthandler
        faulthandler.disable()
    except Exception:
        pass
    os._exit(code)

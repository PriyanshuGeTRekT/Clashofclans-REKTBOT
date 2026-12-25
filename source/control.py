# Reconstructed from Pyarmor-decrypted bytecode (control, Python 3.10).
import threading
import time


class BotStopped(BaseException):
    """Raised from the bot thread's next screenshot/tap once Stop was pressed, so the bot unwinds in
    a second instead of finishing its attack (a BaseException: generic `except Exception` handlers
    must not swallow it). Replaces killing the thread, which can deadlock Python."""


class RecoveryRequested(BaseException):
    """Raised the same way once "Run recovery" was pressed (issue 38). main.py catches it, runs the recovery
    and starts a new round."""


class BotControl:
    running = True
    paused = False
    stop_requested = False
    enter_pressed = False
    continue_event = threading.Event()
    worker = None  # set to the Qt BotWorker by ui.bot_worker
    # 'Another device is connecting' hold: the bot does nothing until this time (0 = no hold).
    hold_until = 0.0
    recovery_requested = False
    recovery_thread = None        # the bot's thread, while it is somewhere a request can end what it does

    @classmethod
    def request_recovery(A):
        A.hold_until = 0.0
        A.recovery_requested = True

    @classmethod
    def check_recovery(A):
        if A.recovery_requested and A.recovery_thread == threading.get_ident():
            raise RecoveryRequested()

    @classmethod
    def emit_config(A, cfg, profile=None):
        if A.worker:
            A.worker.config_changed.emit({'cfg': cfg, 'profile': profile})

    @staticmethod
    def wait_for_enter():
        BotControl.enter_pressed = False
        while not BotControl.enter_pressed and BotControl.running:
            time.sleep(0.1)

    @classmethod
    def wait_for_continue(A, title, message):
        msg = message
        ttl = title
        A.continue_event.clear()
        if A.worker and hasattr(A.worker, 'prompt_continue'):
            A.worker.prompt_continue.emit(ttl, msg)
        else:
            print(f'[{ttl}] {msg}')
            A.wait_for_enter()
            return
        while A.running and not A.continue_event.wait(0.1):
            pass

    @classmethod
    def continue_clicked(A):
        A.continue_event.set()

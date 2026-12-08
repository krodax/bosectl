"""System tray icon: the headset's paired devices, click to connect or disconnect."""
import signal
import sys
import threading

from PyQt6.QtCore import QObject, QTimer, pyqtSignal
from PyQt6.QtGui import QAction, QIcon
from PyQt6.QtNetwork import QLocalServer, QLocalSocket
from PyQt6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

from .headset import battery, labels, session

REFRESH_MS = 30_000


class Worker(QObject):
    """Bluetooth calls take seconds, so they run off the UI thread, one at a time."""
    done = pyqtSignal(object, str)  # state or None, message

    def __init__(self):
        super().__init__()
        self.busy = False

    def run(self, action=None):
        if self.busy:
            return False
        self.busy = True
        threading.Thread(target=self._work, args=(action,), daemon=True).start()
        return True

    def _work(self, action):
        message, state = "", None
        try:
            with session() as (name, transport, manager):
                if action:
                    try:
                        message = action(manager)
                    except Exception as e:  # shown to the user, the list is still read
                        message = str(e)
                state = (name, battery(transport), manager.hosts())
        except Exception as e:
            message = message or (str(e) if action else "")
        self.done.emit(state, message)


class Tray:
    def __init__(self):
        self.icon = QSystemTrayIcon(QIcon.fromTheme("audio-headphones"))
        self.menu = QMenu()
        self.icon.setContextMenu(self.menu)
        self.icon.activated.connect(self._activated)
        self.worker = Worker()
        self.worker.done.connect(self._update)
        self._update(None, "")
        self.icon.show()
        self.timer = QTimer()
        self.timer.timeout.connect(lambda: self.worker.run())
        self.timer.start(REFRESH_MS)
        self.worker.run()

    def _activated(self, reason):
        if reason == QSystemTrayIcon.ActivationReason.Trigger:
            self.worker.run()

    def _do(self, action):
        if not self.worker.run(action):
            QTimer.singleShot(1000, lambda: self._do(action))

    def _add(self, text, slot=None, checked=None, enabled=True):
        a = QAction(text, self.menu)
        if checked is not None:
            a.setCheckable(True)
            a.setChecked(checked)
        a.setEnabled(enabled)
        if slot:
            a.triggered.connect(slot)
        self.menu.addAction(a)

    def _update(self, state, message):
        self.worker.busy = False
        self.menu.clear()
        if state is None:
            self._add("Kein Bose-Headset verbunden", enabled=False)
            self.icon.setToolTip("Bose: nicht verbunden")
        else:
            name, percent, hosts = state
            text = labels(hosts)
            title = "%s · Akku %s %%" % (name, percent)
            self.icon.setToolTip(title)
            self._add(title, enabled=False)
            self.menu.addSeparator()
            for h in sorted(hosts, key=lambda h: (not h.this_host, not h.connected, h.name)):
                self._add(text[h.mac] + (" (dieser Rechner)" if h.this_host else ""),
                          slot=lambda _=False, h=h: self._toggle(h), checked=h.connected, enabled=not h.this_host)
            self.menu.addSeparator()
            self._add("Nur dieser Rechner", slot=lambda: self._do(self._solo))
        self._add("Aktualisieren", slot=lambda: self.worker.run())
        self._add("Beenden", slot=QApplication.quit)
        if message:
            self.icon.showMessage("Bose", message, QIcon.fromTheme("audio-headphones"), 5000)

    def _toggle(self, h):
        verb, call = ("Trennen", "disconnect") if h.connected else ("Verbinden", "connect")
        self._do(lambda m: "%s: %s %s" % (h.name, verb, "ok" if getattr(m, call)(h.mac) else "fehlgeschlagen"))

    @staticmethod
    def _solo(manager):
        done, failed = manager.solo()
        if failed:
            return "Nicht getrennt: " + ", ".join(h.name for h in failed)
        return "Getrennt: " + ", ".join(h.name for h in done) if done else "Es war nichts anderes verbunden"


def main():
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    app = QApplication(sys.argv)
    app.setQuitOnLastWindowClosed(False)
    app.setApplicationName("bose-tray")
    probe = QLocalSocket()
    probe.connectToServer("bose-tray")
    if probe.waitForConnected(200):
        return 0  # already running
    QLocalServer.removeServer("bose-tray")
    server = QLocalServer()
    server.listen("bose-tray")
    tray = Tray()  # noqa: F841 (kept alive)
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())

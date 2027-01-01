"""Run inside the offline Flatpak. Marionette only installs the test extension."""
import json
from pathlib import Path
import socket
import subprocess
import time


def connect(browser):
    for _ in range(100):
        if browser.poll() is not None:
            raise RuntimeError("Zen exited before starting Marionette")
        try:
            return socket.create_connection(("127.0.0.1", 2828), timeout=12)
        except ConnectionRefusedError:
            time.sleep(0.1)
    raise TimeoutError("Zen did not start Marionette")


def receive(stream):
    length = b""
    while (byte := stream.read(1)) != b":":
        if not byte.isdigit() or len(length) >= 8:
            raise ValueError("Invalid Marionette packet")
        length += byte
    return json.loads(stream.read(int(length)))


def run(browser, root):
    with connect(browser) as sock, sock.makefile("rb") as stream:
        def command(index, name, params):
            packet = json.dumps([0, index, name, params]).encode()
            sock.sendall(str(len(packet)).encode() + b":" + packet)
            kind, reply_id, error, result = receive(stream)
            if (kind, reply_id) != (1, index) or error:
                raise RuntimeError(f"{name} failed: {error}")
            return result

        receive(stream)  # Gecko handshake
        session = command(1, "WebDriver:NewSession", {"capabilities": {"alwaysMatch": {}}})
        print("Zen", session["capabilities"]["browserVersion"], flush=True)
        command(2, "Addon:Install", {"path": str(root / "echo.xpi"), "temporary": True})
        for _ in range(100):
            if (root / "passed").exists():
                break
            time.sleep(0.1)
        command(3, "Marionette:Quit", {"flags": ["eForceQuit"]})


root = Path.home() / ".zen"
profile = root / "trial"
profile.mkdir()
(profile / "user.js").write_text(
    'user_pref("widget.use-xdg-desktop-portal.native-messaging-proxy", 1);\n'
    'user_pref("marionette.port", 2828);\n'
)
browser = subprocess.Popen([
    "/app/zen/zen", "--no-remote", "--headless", "--profile", str(profile),
    "--marionette", "about:blank",
])
try:
    run(browser, root)
finally:
    try:
        browser.wait(timeout=4)
    except subprocess.TimeoutExpired:
        browser.terminate()

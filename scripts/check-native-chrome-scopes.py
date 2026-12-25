"""Verify the native Answer Deck against Chrome tab and Chrome window receiver frames."""

import contextlib
import ctypes
import json
import os
import runpy
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread

import websocket

monitor = runpy.run_path(str(Path(__file__).with_name("check-native-chrome-share.py")))
qa = monitor["qa"]
TITLE = "OpenCluely Scoped Share Fixture"
OPEN_CAPTURE = """
  (async () => {
    const source = await navigator.mediaDevices.getDisplayMedia(OPTIONS);
    window.qaStream = source;
    const sender = new RTCPeerConnection({iceServers:[]});
    const receiver = new RTCPeerConnection({iceServers:[]});
    window.qaPeers = [sender, receiver];
    sender.onicecandidate = ({candidate}) => candidate && receiver.addIceCandidate(candidate);
    receiver.onicecandidate = ({candidate}) => candidate && sender.addIceCandidate(candidate);
    const incoming = new Promise(resolve => {
      receiver.ontrack = ({track}) => resolve(new MediaStream([track]));
    });
    sender.addTrack(source.getVideoTracks()[0], source);
    await sender.setLocalDescription(await sender.createOffer());
    await receiver.setRemoteDescription(sender.localDescription);
    await receiver.setLocalDescription(await receiver.createAnswer());
    await sender.setRemoteDescription(receiver.localDescription);
    const video = window.qaVideo = document.createElement('video');
    video.muted = true;
    video.srcObject = await incoming;
    await video.play();
    return source.getVideoTracks()[0].getSettings().displaySurface;
  })().catch(error => error.name)
"""
SAMPLE = """
  (async () => {
    const canvas = document.createElement('canvas');
    canvas.width = 480;
    canvas.height = 270;
    const ctx = canvas.getContext('2d', {willReadFrequently:true});
    const maxima = {green:0, magenta:0};
    for (let frame = 0; frame < 5; frame++) {
      await new Promise(resolve => setTimeout(resolve, 125));
      ctx.drawImage(window.qaVideo, 0, 0, canvas.width, canvas.height);
      const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let green = 0;
      let magenta = 0;
      for (let i = 0; i < pixels.length; i += 4) {
        const [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
        if (r < 24 && g > 220 && b < 24) green++;
        if (r > 240 && g < 22 && b > 240) magenta++;
      }
      maxima.green = Math.max(maxima.green, green);
      maxima.magenta = Math.max(maxima.magenta, magenta);
    }
    return maxima;
  })()
"""


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(
            f"<title>{TITLE}</title><style>html{{background:#00ff00}}</style>".encode()
        )

    def log_message(self, *args):
        pass


def fixture_target(address):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if address.exists():
            port = address.read_text().splitlines()[0]
            for target in qa["get_json"](f"http://127.0.0.1:{port}/json/list"):
                if target["title"] == TITLE:
                    return target["webSocketDebuggerUrl"]
        time.sleep(0.2)
    raise TimeoutError("Chrome share fixture did not open")


def require_protected_answer(pid):
    user32 = ctypes.WinDLL("user32")
    enum_callback = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user32.EnumWindows.argtypes = [enum_callback, wintypes.LPARAM]
    user32.IsWindowVisible.argtypes = [wintypes.HWND]
    user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.GetWindowDisplayAffinity.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    protected = False

    @enum_callback
    def inspect(hwnd, _):
        nonlocal protected
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            title = ctypes.create_unicode_buffer(64)
            user32.GetWindowTextW(hwnd, title, len(title))
            if title.value == "Output":
                affinity = wintypes.DWORD()
                protected = bool(user32.GetWindowDisplayAffinity(hwnd, ctypes.byref(affinity))) and affinity.value == 0x11
                return False
        return True

    user32.EnumWindows(inspect, 0)
    if not protected:
        raise RuntimeError("The Answer Deck HWND is not visible with WDA_EXCLUDEFROMCAPTURE")


def check_scope(chrome, url, scope, desktop_pid):
    options = {"video": {"frameRate": 8, "displaySurface": scope}, "audio": False}
    if scope == "browser":
        options.update(preferCurrentTab=True, selfBrowserSurface="include")
    selector = "tab" if scope == "browser" else "window"
    with tempfile.TemporaryDirectory(prefix=f"opencluely-{selector}-", ignore_cleanup_errors=True) as profile:
        browser = subprocess.Popen([
            str(chrome), "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check",
            "--disable-background-networking", "--disable-sync",
            "--remote-allow-origins=http://localhost", f"--user-data-dir={profile}",
            f"--auto-select-{selector}-capture-source-by-title={TITLE}", "--start-maximized", url,
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            endpoint = fixture_target(Path(profile) / "DevToolsActivePort")
            with contextlib.closing(websocket.create_connection(
                endpoint, timeout=20, origin="http://localhost",
            )) as ws:
                call = monitor["call_chrome"]
                surface = call(ws, OPEN_CAPTURE.replace("OPTIONS", json.dumps(options)))
                if surface != scope:
                    raise RuntimeError(f"Expected {scope} capture, received {surface}")
                require_protected_answer(desktop_pid)
                pixels = call(ws, SAMPLE)
                require_protected_answer(desktop_pid)
                print(f"{selector}: displaySurface={surface}, receiver pixels={pixels}", flush=True)
                if pixels["green"] < 2000 or pixels["magenta"] > 0:
                    raise RuntimeError(f"Unexpected {selector} receiver pixels")
                monitor["stop_capture"](ws)
        finally:
            browser.terminate()
            browser.wait(timeout=5)


def main():
    exe = Path(sys.argv[1]).resolve(strict=True)
    if qa["QA_ID"].encode() not in exe.read_bytes():
        raise SystemExit("Use a build with identifier dev.opencluely.qa.")
    chrome = Path(os.environ["ProgramFiles"]) / "Google/Chrome/Application/chrome.exe"
    server = ThreadingHTTPServer(("127.0.0.1", 0), Page)
    Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/"
    desktop = qa["Desktop"](exe)
    failures = []
    try:
        desktop.wait_for_windows()
        settings = desktop.invoke("get_app_state")["settings"]
        protected = {**settings, "stealth": {**settings["stealth"], "excludeFromCapture": True}}
        try:
            if not settings["onboardingCompleted"]:
                desktop.invoke("complete_onboarding", {"next": protected})
            else:
                desktop.invoke("update_settings", {"next": protected})
            desktop.invoke("open_answer_deck")
            desktop.evaluate(monitor["MARKER"], "answer")
            state = desktop.invoke("get_app_state")
            if not (state["visibility"]["answerOpen"] and state["stealth"]["captureExcluded"]):
                raise RuntimeError("The native Answer Deck is not open and protected")
            for scope in ("browser", "window"):
                try:
                    check_scope(chrome, url, scope, desktop.process.pid)
                except (RuntimeError, TimeoutError, websocket.WebSocketTimeoutException) as error:
                    failures.append(scope)
                    print(f"{scope}: {error}", flush=True)
        finally:
            desktop.invoke("close_answer_deck")
            desktop.invoke("update_settings", {"next": settings})
    finally:
        desktop.close()
        server.shutdown()
    if failures:
        raise SystemExit("Unverified surfaces: " + ", ".join(failures))


if __name__ == "__main__":
    main()

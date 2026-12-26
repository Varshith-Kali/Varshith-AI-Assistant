"""Check Chrome's local capture track against visible windows from the QA build."""

import contextlib
import json
import os
import runpy
import subprocess
import sys
import tempfile
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread

import websocket


qa = runpy.run_path(str(Path(__file__).with_name("check-native-desktop.py")))
FIXTURE_TITLE = "OpenCluely Native QA Capture"
MARKER = """
  (() => {
    document.querySelector('[data-capture-qa]')?.remove();
    const marker = document.createElement('div');
    marker.setAttribute('data-capture-qa', 'true');
    marker.setAttribute('aria-hidden', 'true');
    marker.style.cssText =
      'position:fixed;inset:8px;pointer-events:none;background:#ff00ff;z-index:2147483647';
    document.body.append(marker);
  })()
"""
SAMPLE = """
  (async () => {
    const video = window.qaVideo;
    const canvas = document.createElement('canvas');
    canvas.width = 480;
    canvas.height = 270;
    const ctx = canvas.getContext('2d', {willReadFrequently:true});
    let magenta = 0;
    let cyan = 0;
    for (let i = 0; i < 5; i++) {
      await new Promise(resolve => setTimeout(resolve, 125));
      ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let count = 0;
      let cyanCount = 0;
      for (let position = 0; position < data.length; position += 4) {
        if (data[position] > 240 && data[position + 1] < 22 && data[position + 2] > 240) count++;
        if (data[position] < 22 && data[position + 1] > 240 && data[position + 2] > 240) cyanCount++;
      }
      magenta = Math.max(magenta, count);
      cyan = Math.max(cyan, cyanCount);
    }
    return {magenta,cyan};
  })()
"""


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(f"<title>{FIXTURE_TITLE}</title><body>Local screen-share test</body>".encode())

    def log_message(self, *args):
        pass


def call_chrome(ws, expression):
    ws.send(json.dumps({
        "id": 1, "method": "Runtime.evaluate",
        "params": {"expression": expression, "awaitPromise": True, "returnByValue": True, "userGesture": True},
    }))
    while True:
        message = json.loads(ws.recv())
        if message.get("id") == 1:
            result = message.get("result", {})
            if "exceptionDetails" in result:
                raise RuntimeError("Chrome could not evaluate the local capture test")
            return result.get("result", {}).get("value")


def chrome_capture_layer(ws):
    return call_chrome(ws, """
      (async () => {
        try {
          window.qaStream = await navigator.mediaDevices.getDisplayMedia({
            video:{frameRate:8}, audio:false
          });
          const sender = new RTCPeerConnection({iceServers:[]});
          const receiver = new RTCPeerConnection({iceServers:[]});
          window.qaPeers = [sender, receiver];
          const incoming = new Promise(resolve => {
            receiver.ontrack = ({track}) => resolve(new MediaStream([track]));
          });
          const ready = pc => new Promise(resolve => {
            if (pc.iceGatheringState === 'complete') return resolve();
            pc.addEventListener('icegatheringstatechange', () => {
              if (pc.iceGatheringState === 'complete') resolve();
            });
          });
          sender.addTrack(window.qaStream.getVideoTracks()[0], window.qaStream);
          await sender.setLocalDescription(await sender.createOffer());
          await ready(sender);
          await receiver.setRemoteDescription(sender.localDescription);
          await receiver.setLocalDescription(await receiver.createAnswer());
          await ready(receiver);
          await sender.setRemoteDescription(receiver.localDescription);
          window.qaVideo = document.createElement('video');
          window.qaVideo.muted = true;
          window.qaVideo.srcObject = await incoming;
          await window.qaVideo.play();
          return window.qaStream.getVideoTracks()[0].getSettings().displaySurface;
        } catch(error) { return error.name; }
      })()
    """)


def stop_capture(ws):
    call_chrome(ws, """
      window.qaStream?.getTracks().forEach(track => track.stop());
      window.qaPeers?.forEach(peer => peer.close());
      if (window.qaVideo) window.qaVideo.srcObject = null;
    """)


def require_monitor(ws):
    mode = chrome_capture_layer(ws)
    if mode != "monitor":
        raise RuntimeError(f"Chrome did not capture a monitor: {mode}")


def run_measurements(desktop, ws):
    desktop.wait_for_windows()
    settings = desktop.invoke("get_app_state")["settings"]
    if not settings["onboardingCompleted"]:
        desktop.invoke("complete_onboarding", {"next": settings})
        settings = desktop.invoke("get_app_state")["settings"]
    failures = []
    try:
        for surface, open_command, close_command in (
            ("pill", None, None),
            ("answer", "open_answer_deck", "close_answer_deck"),
            ("snipper", "open_snipper", "close_snipper"),
            ("settings", "toggle_settings_window", "toggle_settings_window"),
            ("onboarding", "restart_onboarding", "complete_onboarding"),
        ):
            if open_command:
                desktop.invoke(open_command, {"open": True} if surface == "settings" else {})
            desktop.evaluate(MARKER, surface)
            try:
                visible = {**settings, "stealth": {**settings["stealth"], "excludeFromCapture": False}}
                status = desktop.invoke("update_settings", {"next": visible})
                if status["captureExcluded"]:
                    # Current Windows builds reject attempts to disable exclusion.
                    require_monitor(ws)
                    protected_pixels = call_chrome(ws, SAMPLE)
                    stop_capture(ws)
                    print(f"{surface}: exclusion required, receiver pixels={protected_pixels}", flush=True)
                    if protected_pixels["magenta"] or protected_pixels["cyan"]:
                        failures.append(surface)
                    continue
                require_monitor(ws)
                baseline = call_chrome(ws, SAMPLE)
                protected = {**settings, "stealth": {**settings["stealth"], "excludeFromCapture": True}}
                status = desktop.invoke("update_settings", {"next": protected})
                desktop.evaluate("document.querySelector('[data-capture-qa]').style.background='#00ffff'", surface)
                active = call_chrome(ws, SAMPLE)
                stop_capture(ws)
                require_monitor(ws)
                fresh = call_chrome(ws, SAMPLE)
                stop_capture(ws)
                limit = baseline["magenta"] * 0.05
                active_verified = baseline["magenta"] > 50 and max(active.values()) < limit
                fresh_verified = baseline["magenta"] > 50 and max(fresh.values()) < limit
                print(f"{surface}: baseline={baseline}, protected_active={active}, protected_fresh={fresh}, "
                      f"applied={status['captureExcluded']}, active_verified={active_verified}, "
                      f"fresh_verified={fresh_verified}", flush=True)
                if not (active_verified and fresh_verified):
                    failures.append(surface)
            finally:
                desktop.evaluate("document.querySelector('[data-capture-qa]')?.remove()", surface)
                if close_command:
                    args = {"open": False} if surface == "settings" else {}
                    if surface == "onboarding":
                        args = {"next": settings}
                    desktop.invoke(close_command, args)
    finally:
        stop_capture(ws)
        desktop.invoke("update_settings", {"next": settings})
    if failures:
        raise RuntimeError("Capture exclusion was not verified for: " + ", ".join(failures))


def main():
    executable = Path(sys.argv[1]).resolve(strict=True)
    if qa["QA_ID"].encode() not in executable.read_bytes():
        raise SystemExit("Use a build with identifier dev.opencluely.qa.")
    chrome = Path(os.environ["ProgramFiles"]) / "Google/Chrome/Application/chrome.exe"
    server = ThreadingHTTPServer(("127.0.0.1", 0), Page)
    Thread(target=server.serve_forever, daemon=True).start()
    desktop = qa["Desktop"](executable)
    try:
        with tempfile.TemporaryDirectory(prefix="opencluely-native-share-", ignore_cleanup_errors=True) as userdir:
            command = [
                str(chrome), "--headless=new", "--remote-debugging-port=0",
                "--remote-allow-origins=http://localhost", "--no-first-run",
                "--disable-background-networking", "--disable-sync", "--auto-select-screen-capture-source",
                f"--user-data-dir={userdir}", f"http://127.0.0.1:{server.server_port}/",
            ]
            browser = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                       creationflags=subprocess.CREATE_NO_WINDOW)
            try:
                address = Path(userdir) / "DevToolsActivePort"
                deadline = time.monotonic() + 12
                while time.monotonic() < deadline:
                    if address.exists():
                        port = address.read_text().splitlines()[0]
                        tabs = qa["get_json"](f"http://127.0.0.1:{port}/json/list")
                        tab = next((item for item in tabs if item.get("title") == FIXTURE_TITLE), None)
                        if tab:
                            with contextlib.closing(websocket.create_connection(
                                tab["webSocketDebuggerUrl"], timeout=15, origin="http://localhost"
                            )) as ws:
                                run_measurements(desktop, ws)
                            return
                    time.sleep(0.2)
                raise TimeoutError("Chrome local capture fixture did not open")
            finally:
                browser.terminate()
                browser.wait(timeout=5)
    finally:
        desktop.close()
        server.shutdown()


if __name__ == "__main__":
    main()

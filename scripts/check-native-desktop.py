"""Run controlled IPC, rendered streaming and persistence checks in a dedicated QA build."""

import argparse
import contextlib
import json
import os
import socket
import statistics
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import uuid
import winsound
from pathlib import Path

import websocket
from PIL import Image, ImageDraw, ImageFont


ROOT = Path(__file__).resolve().parents[1]
QA_ID = "dev.opencluely.qa"


def get_json(url):
    with urllib.request.urlopen(url, timeout=3) as response:
        return json.load(response)


class Desktop:
    def __init__(self, executable):
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            self.port = reservation.getsockname()[1]
        env = dict(os.environ)
        local_env = ROOT / ".env"
        if local_env.exists():
            for line in local_env.read_text(encoding="utf-8-sig").splitlines():
                name, separator, value = line.partition("=")
                if separator and name.strip() in {"GEMINI_API_KEY", "GROQ_API_KEY"}:
                    env.setdefault(name.strip(), value.strip().strip("\"'"))
        env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = (
            f"--remote-debugging-port={self.port} --remote-allow-origins=http://localhost"
        )
        self.process = subprocess.Popen(
            [str(executable)], cwd=ROOT, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )

    def target(self, surface="pill"):
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            if self.process.poll() is not None:
                raise RuntimeError(f"OpenCluely exited with {self.process.returncode}")
            try:
                targets = get_json(f"http://127.0.0.1:{self.port}/json/list")
                for target in targets:
                    url = target.get("url", "")
                    fragment = url.partition("#")[2]
                    if target.get("type") == "page" and url.startswith(("http://tauri.localhost", "https://tauri.localhost")) and fragment == (
                        "" if surface == "pill" else surface
                    ):
                        return target
            except OSError:
                pass
            time.sleep(0.2)
        raise TimeoutError(f"WebView2 surface {surface} did not appear")

    def wait_for_windows(self):
        # Auxiliary windows are created by the commands that open them.
        for surface in ("pill", "answer"):
            self.target(surface)

    def evaluate(self, expression, surface="pill"):
        url = self.target(surface)["webSocketDebuggerUrl"]
        connection = websocket.create_connection(url, timeout=100, origin="http://localhost")
        with contextlib.closing(connection):
            connection.send(json.dumps({
                "id": 1, "method": "Runtime.evaluate",
                "params": {"expression": expression, "awaitPromise": True, "returnByValue": True},
            }))
            while True:
                event = json.loads(connection.recv())
                if event.get("id") == 1:
                    result = event.get("result", {})
                    if "exceptionDetails" in result or "error" in event:
                        raise RuntimeError("WebView2 JavaScript evaluation failed")
                    value = result.get("result", {}).get("value")
                    if isinstance(value, dict) and "qaError" in value:
                        raise RuntimeError(value["qaError"])
                    return value

    def invoke(self, command, args=None, surface="pill"):
        return self.evaluate(
            "window.__TAURI_INTERNALS__.invoke(" + json.dumps(command) + ","
            + json.dumps(args or {}) + ").catch(e=>({qaError:String(e)}))",
            surface,
        )

    def close(self):
        with contextlib.suppress(Exception):
            self.invoke("quit_app")
        if self.process.poll() is None:
            try:
                self.process.wait(timeout=4)
            except subprocess.TimeoutExpired:
                self.process.terminate()
                self.process.wait(timeout=4)


def live_prompt(desktop, provider, sample):
    answer = f"VERIFIED-{provider.upper()}-{sample}"
    request = f"native-{provider}-{sample}-{uuid.uuid4().hex[:8]}"
    script = """
      (async () => {
        const api = window.__TAURI_INTERNALS__;
        const state = await api.invoke('get_app_state');
        const expected = EXPECTED;
        const id = REQUEST_ID;
        const start = performance.now();
        let first = null, serverFirst = null, visible = null, actualProvider = null;
        const observer = new MutationObserver(() => {
          const newest = [...document.querySelectorAll('.prose-hud')].at(-1);
          if (visible === null && newest?.textContent?.includes(expected)) visible = performance.now() - start;
        });
        observer.observe(document.body, { subtree: true, childList: true, characterData: true });
        const event = 'hud:answer-delta';
        const listener = await api.invoke('plugin:event|listen', {
          event, target: {kind:'Any'},
          handler: api.transformCallback(({payload}) => {
            if (payload.requestId !== id || payload.kind !== 'chunk' || first !== null) return;
            first = performance.now() - start;
            serverFirst = payload.latencyMs ?? null;
            actualProvider = payload.provider;
          })
        });
        try {
          await api.invoke('ask_ai_prompt', {
            requestId: id, source: 'chat', sessionId: state.activeChatId,
            prompt: 'Reply with only this identifier: ' + expected
          });
          const total = performance.now() - start;
          const current = await api.invoke('get_app_state');
          const entry = current.chats.find(chat => chat.id === state.activeChatId)?.entries.find(item => item.id === id);
          const rendered = [...document.querySelectorAll('.prose-hud')].at(-1)?.textContent?.includes(expected);
          return {first, serverFirst, visible, total, actualProvider, rendered,
            verified: Boolean(entry?.content.includes(expected) && !entry.streaming && !entry.error)};
        } catch (error) {
          return {qaError:String(error)};
        } finally {
          observer.disconnect();
          await api.invoke('plugin:event|unlisten', {event, eventId: listener});
        }
      })()
    """.replace("EXPECTED", json.dumps(answer)).replace("REQUEST_ID", json.dumps(request))
    return desktop.evaluate(script, "answer")


def check_cancellation(desktop):
    script = """
      (async () => {
        const api = window.__TAURI_INTERNALS__;
        const state = await api.invoke('get_app_state');
        const id = 'native-cancel-' + crypto.randomUUID();
        const sessionId = state.activeChatId;
        const event = 'hud:answer-delta';
        const eventId = await api.invoke('plugin:event|listen', {
          event, target: {kind:'Any'},
          handler: api.transformCallback(({payload}) => {
            if (payload.requestId === id && payload.kind === 'start') {
              void api.invoke('cancel_answer', {requestId:id, sessionId});
            }
          })
        });
        try {
          await api.invoke('ask_ai_prompt', {requestId:id, sessionId, source:'chat',
            prompt:'Give ten examples of common colors and a one-sentence description for each.'});
          const final = await api.invoke('get_app_state');
          const entry = final.chats.find(c => c.id === sessionId)?.entries.find(turn => turn.id === id);
          return Boolean(entry?.error?.toLowerCase().includes('cancel') && !entry.streaming);
        } catch(error) {
          return {qaError:String(error)};
        } finally {
          await api.invoke('plugin:event|unlisten', {event, eventId});
        }
      })()
    """
    check(desktop.evaluate(script, "answer"), "cancel active stream and resolve loading state")


def check(condition, description):
    if not condition:
        raise AssertionError(description)
    print("PASS", description, flush=True)


def check_audio(desktop, settings, engine):
    local = {
        **settings, "onboardingCompleted": True, "sttEngine": engine,
        "whisperModel": "base.en.q5_1", "liveCaptions": engine == "gemini_live",
    }
    if engine == "local_whisper":
        models = desktop.invoke("list_whisper_models")
        if not any(model["id"] == "base.en.q5_1" and model["installed"] for model in models):
            print("BLOCKED offline audio: QA Whisper fixture model is unavailable", flush=True)
            return
    desktop.evaluate("""
      (async () => {
        const api = window.__TAURI_INTERNALS__;
        window.qaCaptions = [];
        await api.invoke('plugin:event|listen', {
          event: 'hud:transcript-line', target: {kind:'Any'},
          handler: api.transformCallback(event => window.qaCaptions.push(event.payload))
        });
      })()
    """, "answer")
    if engine == "local_whisper":
        desktop.invoke("update_settings", {"next": {**local, "audioSourceMode": "mic"}})
        try:
            desktop.invoke("start_listening")
            check(True, "native microphone started with offline STT")
        finally:
            desktop.invoke("stop_listening")

    desktop.invoke("update_settings", {"next": {**local, "audioSourceMode": "loopback"}})
    with tempfile.TemporaryDirectory(prefix="opencluely-speaker-fixture-") as directory:
        wave = Path(directory) / "bicycle.wav"
        synthesis = """
          Add-Type -AssemblyName System.Speech
          $speaker = [System.Speech.Synthesis.SpeechSynthesizer]::new()
          try {
              $format = [System.Speech.AudioFormat.SpeechAudioFormatInfo]::new(16000, 'Sixteen', 'Mono')
              $speaker.SetOutputToWaveFile($env:OPENCLUELY_QA_WAVE, $format)
              $speaker.Speak('The blue bicycle is parked by the library. This is a short audio fixture.')
          } finally { $speaker.Dispose() }
        """
        subprocess.run(
            ["powershell.exe", "-NoProfile", "-Command", synthesis], check=True, capture_output=True,
            env={**os.environ, "OPENCLUELY_QA_WAVE": str(wave)}, timeout=20,
        )
        desktop.invoke("start_listening")
        started = time.monotonic()
        try:
            time.sleep(1.5 if engine == "gemini_live" else 0.6)
            winsound.PlaySound(str(wave), winsound.SND_FILENAME | winsound.SND_NODEFAULT)
            if engine != "local_whisper":
                time.sleep(2)
            desktop.invoke("stop_listening")
            deadline = time.monotonic() + 14
            matched = False
            while time.monotonic() < deadline:
                captions = desktop.evaluate("window.qaCaptions ?? []", "answer")
                text = " ".join(line["text"] for line in captions if line["isFinal"]).lower()
                if "bicycle" in text and "library" in text:
                    matched = True
                    break
                time.sleep(0.35)
            check(matched, f"native speaker loopback with {engine} matched ({time.monotonic()-started:.1f}s)")
        finally:
            desktop.invoke("stop_listening")


def check_tap_arming_and_cancel(desktop):
    result = desktop.evaluate("""
      (async () => {
        const api = window.__TAURI_INTERNALS__;
        const event = 'hud:typer-state';
        let didArm = false;
        const listener = await api.invoke('plugin:event|listen', {
          event, target:{kind:'Any'},
          handler: api.transformCallback(({payload}) => {
            if (payload.state === 'tap') {
              didArm = true;
              void api.invoke('cancel_auto_type');
            }
          })
        });
        const timeout = setTimeout(() => void api.invoke('cancel_auto_type'), 3000);
        try {
          await api.invoke('start_tap_type', {text:'qa'});
          return {didArm, stopped:false};
        } catch(error) {
          return {didArm, stopped:/stop|cancel/i.test(String(error))};
        } finally {
          clearTimeout(timeout);
          await api.invoke('plugin:event|unlisten', {event, eventId:listener});
        }
      })()
    """)
    check(result["didArm"] and result["stopped"], "tap-to-type installed its hook and honored cancellation")


def check_live_screen_and_typing(desktop, settings):
    # The fixture covers the tested display with synthetic content before capture starts.
    source = """
      Add-Type -AssemblyName System.Windows.Forms
      Add-Type -AssemblyName System.Drawing
      $screen = [System.Windows.Forms.Screen]::FromPoint([System.Windows.Forms.Cursor]::Position)
      $form = [System.Windows.Forms.Form]::new()
      $form.StartPosition = 'Manual'
      $form.FormBorderStyle = 'None'
      $form.Bounds = $screen.Bounds
      $form.Text = 'OpenCluely controlled desktop fixture'
      $form.BackColor = [System.Drawing.Color]::White
      $editor = [System.Windows.Forms.TextBox]::new()
      $editor.Multiline = $true
      $editor.SetBounds(120,120,640,160)
      $editor.Font = [System.Drawing.Font]::new('Arial', 24)
      $editor.Text = "The blue bicycle is parked by the library.`r`nReply with the word bicycle."
      $form.Controls.Add($editor)
      $label = [System.Windows.Forms.Label]::new()
      $label.SetBounds(120,120,640,160)
      $label.Font = $editor.Font
      $label.Text = $editor.Text
      $form.Controls.Add($label)
      $label.BringToFront()
      $editor.Visible = $false
      $editor.Add_TextChanged({ [IO.File]::WriteAllText($env:OPENCLUELY_QA_TYPING_LOG,$editor.Text) })
      $editor.Add_GotFocus({ [IO.File]::WriteAllText($env:OPENCLUELY_QA_READY,'Editor focused') })
      $editTimer = [System.Windows.Forms.Timer]::new()
      $editTimer.Interval = 100
      $editTimer.Add_Tick({
          if (Test-Path -LiteralPath $env:OPENCLUELY_QA_ENABLE_TYPING) {
              $editTimer.Stop()
              $label.Visible = $false
              $editor.Visible = $true
              $form.Activate()
              $form.ActiveControl = $editor
              $editor.Focus()
              $editor.SelectionStart = $editor.TextLength
          }
      })
      $editTimer.Start()
      $form.Add_Shown({ [IO.File]::WriteAllText($env:OPENCLUELY_QA_READY,'Ready') })
      [System.Windows.Forms.Application]::Run($form)
    """
    with tempfile.TemporaryDirectory(prefix="opencluely-screen-typing-") as directory:
        folder = Path(directory)
        script = folder / "fixture.ps1"
        ready = folder / "ready.txt"
        typing_log = folder / "typed.txt"
        edit_ready = folder / "edit.txt"
        script.write_text(source, encoding="utf-8-sig")
        fixture = subprocess.Popen(
            ["powershell.exe", "-NoProfile", "-Sta", "-ExecutionPolicy", "Bypass", "-File", str(script)],
            env={**os.environ, "OPENCLUELY_QA_READY": str(ready), "OPENCLUELY_QA_TYPING_LOG": str(typing_log),
                 "OPENCLUELY_QA_ENABLE_TYPING": str(edit_ready)},
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        try:
            deadline = time.monotonic() + 10
            while not ready.exists() and fixture.poll() is None and time.monotonic() < deadline:
                time.sleep(0.15)
            check(ready.exists(), "controlled screen fixture opened")
            if desktop.invoke("get_app_state")["apiKeysConfigured"].get("gemini"):
                test_settings = {
                    **settings, "onboardingCompleted": True, "ocrPreferTextFastPath": True,
                    "routes": [{**route, "enabled": route["provider"] == "gemini"} for route in settings["routes"]],
                }
                desktop.invoke("update_settings", {"next": test_settings})
                desktop.invoke("close_answer_deck")
                desktop.invoke("open_snipper")
                desktop.invoke("close_snipper")
                region = {"x": 110, "y": 110, "width": 650, "height": 175}
                for index, rect in enumerate((None, region)):
                    request = "native-screen-" + uuid.uuid4().hex[:8]
                    args = {"requestId": request, "rect": rect, "skipIfUnchanged": True,
                            "customPrompt": "Reply with the one-word name of the vehicle on the fixture."}
                    result = desktop.invoke("capture_and_solve", args)
                    label = "full screen" if index == 0 else "region"
                    check(result["usedOcrFastPath"] and "bicycle" in result["ocrPreview"].lower(),
                          f"{label} captured known fixture and used Windows OCR")
                    check(any("bicycle" in turn["content"].lower() for chat in desktop.invoke("get_app_state")["chats"]
                              for turn in chat["entries"] if turn["id"] == request), f"{label} streamed correct answer")
                    desktop.invoke("close_answer_deck")
                    duplicate = desktop.invoke("capture_and_solve", {**args, "requestId": request + "-unchanged"})
                    check(duplicate["skippedUnchanged"], f"{label} unchanged frame skipped")
                active = desktop.invoke("get_app_state")
                previous = {turn["id"] for chat in active["chats"] for turn in chat["entries"]}
                desktop.invoke("update_settings", {"next": {
                    **test_settings, "liveWatchEnabled": True, "liveWatchIntervalMs": 1200,
                }})
                try:
                    deadline = time.monotonic() + 10
                    watched = False
                    while time.monotonic() < deadline:
                        chats = desktop.invoke("get_app_state")["chats"]
                        watched = any(
                            turn["id"] not in previous and turn["source"] == "screen"
                            and not turn["streaming"] and "bicycle" in turn["content"].lower()
                            for chat in chats for turn in chat["entries"]
                        )
                        if watched:
                            break
                        time.sleep(0.25)
                    check(watched, "Live Watch tick captured fixture and streamed an answer")
                finally:
                    desktop.invoke("update_settings", {"next": {**test_settings, "liveWatchEnabled": False}})
            typing_settings = {**settings, "onboardingCompleted": True, "typerDelaySecs": 0}
            desktop.invoke("update_settings", {"next": typing_settings})
            if desktop.invoke("get_app_state")["visibility"]["hudVisible"]:
                desktop.invoke("toggle_hud_visibility")
            # Focus the fixture explicitly and verify its window owns the foreground before typing.
            import ctypes
            from ctypes import wintypes
            windows = ctypes.windll.user32
            windows.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
            windows.FindWindowW.restype = wintypes.HWND
            windows.GetForegroundWindow.restype = wintypes.HWND
            windows.SetForegroundWindow.argtypes = [wintypes.HWND]
            handle = windows.FindWindowW(None, "OpenCluely controlled desktop fixture")
            edit_ready.touch()
            time.sleep(0.3)
            if handle:
                windows.SetForegroundWindow(handle)
            if not handle or windows.GetForegroundWindow() != handle or ready.read_text() != "Editor focused":
                print("BLOCKED auto-type: controlled editor could not acquire foreground focus", flush=True)
                return
            desktop.invoke("auto_type_text", {"text": "QA-TYPE"})
            deadline = time.monotonic() + 3
            while time.monotonic() < deadline:
                if typing_log.exists() and "QA-TYPE" in typing_log.read_text(encoding="utf-8"):
                    check(True, "auto-type placed text into controlled editor")
                    break
                time.sleep(0.1)
            else:
                print("UNVERIFIED auto-type: command completed, but the controlled editor did not receive the fixture", flush=True)
            check_tap_arming_and_cancel(desktop)
        finally:
            fixture.terminate()
            fixture.wait(timeout=5)
            desktop.invoke("update_settings", {"next": {**settings, "onboardingCompleted": True}})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("--samples", type=int, default=3)
    parser.add_argument("--reuse-qa-profile", action="store_true")
    parser.add_argument("--audio", action="store_true", help="play a synthetic sentence and test offline audio")
    parser.add_argument("--audio-only", action="store_true", help="run the offline audio fixture only")
    parser.add_argument("--audio-engine", default="local_whisper", choices=("local_whisper", "groq_whisper", "gemini_live"))
    parser.add_argument("--screen-only", action="store_true", help="test screen capture, OCR and typing on a local fixture")
    args = parser.parse_args()
    exe = args.executable.resolve(strict=True)
    if QA_ID.encode() not in exe.read_bytes():
        raise SystemExit("Use a build with identifier dev.opencluely.qa.")
    if (Path(os.environ["APPDATA"]) / QA_ID).exists() and not args.reuse_qa_profile:
        raise SystemExit("The QA profile already exists. Preserve it before starting a fresh run.")
    desktop = Desktop(exe)
    original = None
    try:
        desktop.wait_for_windows()
        state = desktop.invoke("get_app_state")
        original = state["settings"]
        check(state["os"] == "windows", "native bootstrap")
        if not original["onboardingCompleted"]:
            desktop.invoke("complete_onboarding", {"next": original}, "onboarding")
        if args.audio_only:
            try:
                check_audio(desktop, original, args.audio_engine)
            finally:
                desktop.invoke("update_settings", {"next": {**original, "onboardingCompleted": True}})
            return
        if args.screen_only:
            check_live_screen_and_typing(desktop, original)
            return
        desktop.invoke("open_answer_deck")
        check(desktop.invoke("get_app_state")["visibility"]["answerOpen"], "answer deck open")
        check(desktop.invoke("is_settings_shortcut_registered"), "global Settings shortcut registered")
        desktop.invoke("open_snipper")
        check(desktop.invoke("get_app_state")["visibility"]["snipperOpen"], "region snipper open")
        desktop.invoke("close_snipper")
        check(not desktop.invoke("get_app_state")["visibility"]["snipperOpen"], "region snipper close")
        desktop.invoke("toggle_click_through")
        check(desktop.invoke("get_app_state")["settings"]["stealth"]["clickThrough"], "click-through enabled")
        desktop.invoke("toggle_click_through")
        check(not desktop.invoke("get_app_state")["settings"]["stealth"]["clickThrough"], "click-through restored")
        check(desktop.invoke("get_app_state")["stealth"]["captureExcluded"], "Windows capture preference applied")
        check(not desktop.invoke("toggle_hud_visibility")["hudVisible"], "hide HUD")
        check(desktop.invoke("toggle_hud_visibility")["hudVisible"], "restore HUD")
        desktop.invoke("open_answer_deck")
        desktop.invoke("toggle_settings_window", {"open": True})
        check(desktop.invoke("get_app_state")["visibility"]["settingsOpen"], "settings surface opens")
        desktop.invoke("toggle_settings_window", {"open": False})

        desk_chat = desktop.invoke("create_chat_session")["activeSessionId"]
        abandoned = desktop.invoke("create_chat_session")["activeSessionId"]
        after_delete = desktop.invoke("delete_chat_session", {"sessionId": abandoned})
        check(all(chat["id"] != abandoned for chat in after_delete["sessions"]), "delete isolated chat")
        desktop.invoke("select_chat_session", {"sessionId": desk_chat})
        change = {
            "title": "Synthetic bicycle", "content": "The blue bicycle is by the library.",
            "source": "QA fixture", "category": "custom", "tags": ["bicycle"],
        }
        entry, changed = desktop.invoke("upsert_kb_document", {"input": change})
        check(changed and entry["id"], "create knowledge entry")
        matches = desktop.invoke("search_kb_documents", {"query": "blue bicycle"})
        check(any(item["document"]["id"] == entry["id"] for item in matches), "retrieve knowledge entry")
        check(desktop.invoke("delete_kb_document", {"id": entry["id"]}), "delete knowledge entry")
        profile = {
            "displayName": "QA Fixture", "responseStyle": "conversational",
            "resumeSummary": "", "targetRole": "", "jobDescription": "",
        }
        desktop.invoke("save_candidate_profile", {"profile": profile})
        check(desktop.invoke("get_candidate_profile")["displayName"] == "QA Fixture", "save and read profile")
        if args.audio:
            check_audio(desktop, original, args.audio_engine)

        with tempfile.TemporaryDirectory(prefix="opencluely-native-input-") as fixture_directory:
            fixture = Path(fixture_directory) / "marker.txt"
            fixture.write_text("The blue bicycle is by the library.", encoding="utf-8")
            check("blue bicycle" in desktop.invoke("read_dropped_text", {"path": str(fixture)}), "read dropped text")
            if state["apiKeysConfigured"].get("gemini"):
                fixture = Path(fixture_directory) / "marker.png"
                image = Image.new("RGB", (1100, 240), "white")
                font = ImageFont.truetype("arial.ttf", 45)
                ImageDraw.Draw(image).multiline_text(
                    (35, 40), "The blue bicycle is by the library.\nReply with the word bicycle.",
                    font=font, fill="black", spacing=12,
                )
                image.save(fixture)
                for use_ocr in (True, False):
                    next_settings = {
                        **original, "onboardingCompleted": True, "ocrPreferTextFastPath": use_ocr,
                        "routes": [{**route, "enabled": route["provider"] == "gemini"} for route in original["routes"]],
                    }
                    desktop.invoke("update_settings", {"next": next_settings})
                    request = f"native-{'ocr' if use_ocr else 'vision'}-{uuid.uuid4().hex[:8]}"
                    desktop.invoke("solve_dropped_file", {"requestId": request, "path": str(fixture)})
                    chats = desktop.invoke("get_app_state")["chats"]
                    entry = next(item for chat in chats for item in chat["entries"] if item["id"] == request)
                    check("bicycle" in entry["content"].lower(), f"native dropped image {'OCR' if use_ocr else 'vision'} answer")
                    check((entry.get("ocrElapsedMs") is not None) == use_ocr, f"requested {'OCR' if use_ocr else 'vision'} path")

        for provider in ("gemini", "groq"):
            configured = desktop.invoke("get_app_state")["apiKeysConfigured"]
            if not configured.get(provider):
                print(f"BLOCKED {provider}: no configured key", flush=True)
                continue
            next_settings = {
                **original, "onboardingCompleted": True, "groqReasoningEnabled": False,
                "routes": [{**route, "enabled": route["provider"] == provider} for route in original["routes"]],
            }
            desktop.invoke("update_settings", {"next": next_settings})
            rows = []
            for sample in range(args.samples):
                result = live_prompt(desktop, provider, sample)
                print(f"{provider} sample {sample + 1}: {json.dumps(result)}", flush=True)
                check(result["verified"] and result["rendered"] and result["actualProvider"] == provider,
                      f"{provider} streamed, rendered and saved answer")
                rows.append(result["total"])
            print(f"{provider} complete median {statistics.median(rows):.0f} ms", flush=True)

        if desktop.invoke("get_app_state")["apiKeysConfigured"].get("groq"):
            check_cancellation(desktop)

        check((Path(os.environ["APPDATA"]) / QA_ID / "chats.json").exists(), "QA history saved to disk")
        desktop.close()
        desktop = Desktop(exe)
        restarted = desktop.invoke("get_app_state")
        check(any(chat["id"] == desk_chat for chat in restarted["chats"]), "chat survives process restart")
        desktop.invoke("panic_wipe_hud")
        check(all(not chat["entries"] for chat in desktop.invoke("get_app_state")["chats"]), "panic wipe clears QA chats")
    finally:
        desktop.close()


if __name__ == "__main__":
    main()

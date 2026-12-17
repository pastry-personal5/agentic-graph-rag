"""Loopback pages for tst_GooglePhotosBrowser.qml. Stop it with Control-C.

With arguments, runs them as a command while serving, then exits with its status:
`python3 tests/viewer_server.py qmltestrunner -input tests`."""

import http.server
import json
import os
import pathlib
import signal
import ssl
import subprocess
import sys
import tempfile
import threading

PAGES, OUTSIDE, UNTRUSTED = 18731, 18732, 18733
hits = []
PAGE = b"""<!doctype html><title>fixture</title><body><iframe src="/frame"></iframe>
<button id="b" style="position:fixed;left:0;top:0;width:100%;height:60px">run</button>
<input id="i" value="text" style="position:fixed;left:0;top:80px">fixture</body>"""


def end_page(pid):
    """Ends a page process, and nothing else."""
    name = subprocess.run(["ps", "-p", str(int(pid)), "-o", "comm="], capture_output=True, text=True).stdout
    if not name.strip().endswith("/QtWebEngineProcess"):
        return False
    os.kill(int(pid), signal.SIGKILL)
    return True


class Pages(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        port = self.server.server_address[1]
        if self.path == "/setup":
            return self.reply(json.dumps({"root": root}).encode(), "application/json")
        if self.path == "/playback-script":
            source = pathlib.Path(__file__).resolve().parents[1] / "src"
            return self.reply(json.dumps({
                "script": (source / "viewer-playback.js").read_text(),
                "details": (source / "viewer-details.js").read_text(),
            }).encode(), "application/json")
        if self.path == "/hits":
            return self.reply(json.dumps(hits).encode(), "application/json")
        if self.path.startswith("/end-page/"):
            return self.reply(json.dumps(end_page(self.path.rpartition("/")[2])).encode(), "application/json")
        hits.append(f"{port}{self.path}")
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", f"http://127.0.0.1:{OUTSIDE}/landed")
            return self.end_headers()
        if self.path == "/download":
            return self.reply(b"x" * 32, "application/octet-stream", "attachment; filename=fixture.bin")
        self.reply(PAGE, "text/html")

    def reply(self, body, kind, disposition=None):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        if disposition:
            self.send_header("Content-Disposition", disposition)
        self.end_headers()
        self.wfile.write(body)


signal.signal(signal.SIGTERM, signal.default_int_handler)  # `kill` cleans up like Control-C
with tempfile.TemporaryDirectory(prefix="agr-viewer-") as root:
    key, certificate = pathlib.Path(root, "key.pem"), pathlib.Path(root, "certificate.pem")
    subprocess.run(
        ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=localhost",
         "-keyout", key, "-out", certificate],
        check=True, capture_output=True)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certificate, key)
    servers = [http.server.ThreadingHTTPServer(("127.0.0.1", port), Pages) for port in (PAGES, OUTSIDE, UNTRUSTED)]
    servers[2].socket = context.wrap_socket(servers[2].socket, server_side=True)
    for server in servers:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    print("Serving browser fixtures", flush=True)
    if len(sys.argv) > 1:
        # Its own group, so leftover page processes can't hold the caller's output open.
        child = subprocess.Popen(sys.argv[1:], start_new_session=True)
        try:
            status = child.wait()
        finally:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        sys.exit(status)
    try:
        threading.Event().wait()
    except KeyboardInterrupt:
        pass

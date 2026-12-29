"""One-shot RAM deployment for an already running Linux session. No remote execution."""
import argparse
import errno
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import time

APP = Path(__file__).resolve().parents[1] / "build/apps/repados-ui-0.1.5"
HOST = "172.16.42.2"
DEVICE = "172.16.42.1"


def payload():
    blob = APP.read_bytes()
    digest = hashlib.sha256(blob).hexdigest()
    if digest != APP.with_name(APP.name + ".sha256").read_text().split()[0]:
        raise SystemExit("Artifact hash mismatch")
    if blob[:6] != b"\x7fELF\x02\x01" or blob[18:20] != b"\xb7\x00":
        raise SystemExit("Expected a little-endian ARM64 ELF")
    return blob, digest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serve", action="store_true", help="bind USB IP for one download")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--partial", action="store_true", help="select the v0.1.3 persistent test")
    modes.add_argument("--trial", action="store_true", help="select the manual J81 refresher trial script instead of the UI")
    args = parser.parse_args()
    if args.trial or args.partial:
        blob = Path(__file__).with_name("j81-partial-trial.sh" if args.partial else "j81-refresher-trial.sh").read_bytes()
        digest = hashlib.sha256(blob).hexdigest()
    else:
        blob, digest = payload()
    print(f"{len(blob)} bytes, SHA-256 {digest}")
    if not args.serve:
        return
    url = "/trial.sh" if args.trial or args.partial else f"/{digest}/repados-ui"
    done = False

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            nonlocal done
            if self.path != url or self.client_address[0] != DEVICE:
                self.send_error(403)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(len(blob)))
            self.end_headers()
            self.wfile.write(blob)
            done = True

    class Server(HTTPServer):
        def get_request(self):
            conn, peer = super().get_request()
            conn.settimeout(10)
            return conn, peer

    try:
        listener = Server((HOST, 8042), Handler)
    except OSError as exc:
        if exc.errno == errno.EADDRINUSE:
            raise SystemExit("Port 8042 is busy. Check the existing server with lsof -nP -iTCP:8042 -sTCP:LISTEN") from None
        raise
    with listener as server:
        server.timeout = 1
        if args.trial or args.partial:
            print(f"Manual download only: http://{HOST}:8042{url}", flush=True)
        else:
            print("Copy the following single line from this terminal to a clean Linux prompt. Staging only.")
            print(f"""( cd /tmp && case "$(stat -f -c %T .)" in tmpfs|ramfs) ;; *) echo 'Unverified RAM filesystem'; exit 1;; esac && d=$(mktemp -d ./repados.XXXXXX) && cd "$d" && wget -O ui http://{HOST}:8042{url} && printf '%s  ui\\n' '{digest}' | sha256sum -c - && chmod 700 ui && pwd )""", flush=True)
        end = time.monotonic() + 120
        while not done and time.monotonic() < end:
            server.handle_request()
        if not done:
            raise SystemExit("No completed download")
        print("Sent. Confirm checksum and directory on the tablet before use.")


if __name__ == "__main__":
    main()

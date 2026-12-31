"""One disposable VM, a public video-only test, no CDM access, no request logs."""
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import platform
import subprocess
import tempfile
import time

class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path not in self.server.assets:
            self.send_error(404)
            return
        data=self.server.assets[self.path]
        self.send_response(200)
        self.send_header("Content-Type","text/html" if self.path=="/" else "application/javascript")
        self.send_header("Content-Security-Policy",
            "default-src 'none'; script-src 'self'; media-src blob:; connect-src 'self' "
            "https://storage.googleapis.com/shaka-demo-assets/angel-one-widevine-hls/ "
            "https://proxy.uat.widevine.com/proxy")
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        if self.path!="/result" or self.headers.get("Origin")!=self.server.origin:
            self.send_error(403)
            return
        try:
            n=int(self.headers["Content-Length"])
            if not 0<n<=256:
                raise ValueError()
            d=json.loads(self.rfile.read(n))
            if (set(d)!={"status","code","encrypted","frames","seconds"} or
                d["status"] not in ("config","error","player","timeout","played","unverified") or
                type(d["encrypted"]) is not bool or any(type(d[k]) is not int for k in ("code","frames","seconds"))):
                raise ValueError()
        except (ValueError,TypeError):
            self.send_error(400)
            return
        self.server.result=d
        self.send_response(204)
        self.end_headers()


def main():
    if (platform.machine()!="aarch64" or platform.node()!="rmc-lab" or
        os.geteuid()==0 or not os.getenv("WAYLAND_DISPLAY")):
        raise SystemExit("lab VM only")
    bundle=Path("/mnt/rmc/shaka.js").read_bytes()
    if hashlib.sha256(bundle).hexdigest()!="de7daaa75b29b6a916587723b5d5f3848d256e1be698c80a2c280218de6a260e":
        raise SystemExit("unreviewed player")
    with HTTPServer(("127.0.0.1",0),Handler) as server, tempfile.TemporaryDirectory() as profile:
        server.assets={"/":b'<!doctype html><video playsinline></video><script src="/shaka.js"></script><script src="/test.js"></script>',
                       "/shaka.js":bundle,"/test.js":Path("/mnt/rmc/authorized.js").read_bytes()}
        server.origin="http://127.0.0.1:"+str(server.server_port)
        server.result=None
        server.timeout=1
        args=["/usr/bin/google-chrome-stable","--ozone-platform=wayland","--user-data-dir="+profile,
              "--disable-sync","--no-first-run","--disable-background-networking","--no-default-browser-check",
              "--autoplay-policy=no-user-gesture-required",server.origin+"/"]
        with subprocess.Popen(args,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL) as browser:
            try:
                deadline=time.monotonic()+120
                while not server.result and browser.poll() is None and time.monotonic()<deadline:
                    server.handle_request()
            finally:
                if browser.poll() is None:
                    browser.terminate()
                    try:
                        browser.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        browser.kill()
        # The renderer may finish writing preferences after the main process exits.
        time.sleep(3)
        print(json.dumps(server.result))
        d=server.result
        return 0 if d and d["status"]=="played" and d["encrypted"] and d["frames"]>30 and d["seconds"]>=6 else 1


if __name__=="__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Two independent encrypted view-only processes; default inert fixture.
The explicit live X11 variant runs only on an isolated CI display.
"""
import socket
import sys
import time
from test_lan_diagnostic import start, expect

# Adapt the existing harness to an explicit, synthetic-only profile.
def spawn(exe, mode, address, display=None):
    import queue
    import subprocess
    import threading
    profile=["--test"] if display is None else (["--screen",display] if mode=="--listen" else ["--view"])
    proc = subprocess.Popen([exe, mode, address, *profile, "--desktop-session"], stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
    messages = queue.Queue()
    def reader():
        for line in proc.stdout:
            line = line.rstrip()
            print(f"{mode}: {line}", flush=True)
            messages.put(line)
        messages.put(None)
    threading.Thread(target=reader, daemon=True).start()
    return proc, messages

def approve(pair, peer, consent="ALLOW TEST VIEW"):
    pair[0].stdin.write(peer + "\n"+consent+"\n")
    pair[0].stdin.flush()

def main():
    exe = sys.argv[1]
    display=None
    if len(sys.argv)!=2:
        if len(sys.argv)!=4 or sys.argv[2]!="--live-x11" or not sys.argv[3].isdigit():raise RuntimeError("Use --live-x11 DISPLAY_ID on disposable Xvfb")
        import os
        if os.environ.get("RUNNER_ENVIRONMENT")!="github-hosted" or os.environ.get("XDG_SESSION_TYPE")!="x11" or not os.environ.get("DISPLAY"):raise RuntimeError("Live fixture must run in isolated GitHub Xvfb")
        display=sys.argv[3]
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    address = f"127.0.0.1:{port}"
    peers = []
    deadline = time.monotonic() + (220 if display is not None else 75)
    try:
        host = spawn(exe, "--listen", address,display)
        peers.append(host)
        hk = expect(host, "KEY ", deadline)
        controller = spawn(exe, "--connect", address,display)
        peers.append(controller)
        ck = expect(controller, "KEY ", deadline)
        approve(host, ck,"SHARE SCREEN" if display is not None else "ALLOW TEST VIEW")
        expect(host, "LISTENING ", deadline)
        approve(controller, hk,"ALLOW SCREEN VIEW" if display is not None else "ALLOW TEST VIEW")
        if display is not None:
            expect(host,"CONNECTED SCREEN VIEW",deadline)
            expect(controller,"CONNECTED SCREEN VIEW",deadline)
            until=time.monotonic()+125
            while time.monotonic()<until:
                if host[0].poll() is not None or controller[0].poll() is not None:raise RuntimeError("Live LAN view ended before local disconnect")
                time.sleep(.25)
            controller[0].stdin.close()
        result=expect(controller, "PASS CONTROLLER VIEW:", deadline)
        if display is not None and int(result.split("decoded_frames=")[-1])<100:raise RuntimeError("Missing live LAN video frames")
        expect(host, "PASS HOST VIEW:", deadline)
        for proc, _ in peers:
            if proc.wait(timeout=5) != 0:
                raise RuntimeError("view process failed")
        print("PASS: live LAN view sustained 125 seconds, verified DTLS, real X11 frames and explicit confirmed stop" if display is not None else "PASS: encrypted view-only test, actual DTLS certificate pinning and decoded native frames")
    finally:
        import subprocess
        for proc, _ in peers:
            if proc.poll() is None:
                proc.terminate()
                try: proc.wait(timeout=3)
                except subprocess.TimeoutExpired: proc.kill(); proc.wait()
if __name__ == "__main__":
    main()

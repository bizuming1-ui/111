#!/usr/bin/env python3
"""End-to-end test of the PairLink signaling API (stdlib only).

    python3 tools/e2e_api_test.py [base_url]    # default http://127.0.0.1:3000

Checks: one-shot QR claiming under a 16-way race, role/auth enforcement,
role-restricted message kinds, long-poll wake-up, per-direction message
visibility, and that terminal states wipe the relayed ciphertext.
"""
import json
import secrets
import sys
import threading
import time
import urllib.error
import urllib.request

BASE = (sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:3000").rstrip("/")
passed = failed = 0


def call(method, path, body=None, token=None, timeout=30):
    data = json.dumps(body).encode() if body is not None else None
    headers = {"content-type": "application/json"}
    if token:
        headers["x-pl-token"] = token
    req = urllib.request.Request(BASE + path, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, json.loads(r.read() or b"{}")
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read() or b"{}")


def check(name, cond, detail=""):
    global passed, failed
    if cond:
        passed += 1
        print(f"  ✓ {name}")
    else:
        failed += 1
        print(f"  ✗ {name} {detail}")


def new_session():
    st, s = call("POST", "/api/sessions")
    assert st == 200, (st, s)
    return s["id"], s["hostToken"]


print("health")
st, h = call("GET", "/api/health")
check("health ok", st == 200 and h.get("ok") is True)

print("ice config")
st, ice = call("GET", "/api/ice")
check("ice servers present", st == 200 and len(ice["iceServers"]) >= 1)

print("claim race (16 phones scan the same QR)")
sid, host = new_session()
results, lock = [], threading.Lock()


def scan(i):
    st, body = call("POST", f"/api/sessions/{sid}/claim", {"label": f"iPhone-{i}"})
    with lock:
        results.append((st, body))


threads = [threading.Thread(target=scan, args=(i,)) for i in range(16)]
[t.start() for t in threads]
[t.join() for t in threads]
winners = [b for st, b in results if st == 200]
losers = [st for st, _ in results if st != 200]
check("exactly one winner", len(winners) == 1, str(sorted(st for st, _ in results)))
check("all others get 409", losers.count(409) == 15, str(losers))
guest = winners[0]["guestToken"]

print("authorization")
st, _ = call("GET", f"/api/sessions/{sid}/signals?after=0")
check("no token → 403", st == 403)
st, _ = call("GET", f"/api/sessions/{sid}/signals?after=0", token="x" * 32)
check("bad token → 403", st == 403)
st, _ = call("POST", f"/api/sessions/{sid}/signals", {"kind": "offer", "payload": "abc"}, token=guest)
check("guest cannot send offer", st == 403)
st, _ = call("POST", f"/api/sessions/{sid}/signals", {"kind": "answer", "payload": "abc"}, token=host)
check("host cannot send answer", st == 403)
st, _ = call("POST", f"/api/sessions/{sid}/signals", {"kind": "nope", "payload": "abc"}, token=host)
check("unknown kind → 400", st == 400)
st, _ = call("POST", f"/api/sessions/{sid}/signals", {"kind": "ice", "payload": "A" * 30000}, token=host)
check("oversized payload → 413", st == 413)
st, _ = call("GET", "/api/sessions/not-a-valid-id!/signals", token=host)
check("malformed id → 404", st == 404)

print("signal relay")
ct_offer = secrets.token_urlsafe(64)
st, _ = call("POST", f"/api/sessions/{sid}/signals", {"kind": "offer", "payload": ct_offer}, token=host)
check("host posts offer", st == 200)
st, g = call("GET", f"/api/sessions/{sid}/signals?after=0", token=guest)
check("guest sees the offer", st == 200 and [s["payload"] for s in g["signals"]] == [ct_offer] and g["role"] == "guest")
st, hh = call("GET", f"/api/sessions/{sid}/signals?after=0", token=host)
check("host does not see its own messages", st == 200 and hh["signals"] == [] and hh["guestLabel"].startswith("iPhone-"))

print("long-poll wake-up")
cursor = g["signals"][-1]["id"]
box = {}


def waiter():
    t0 = time.time()
    box["resp"] = call("GET", f"/api/sessions/{sid}/signals?after={cursor}&wait=10000&st=claimed", token=host)
    box["dt"] = time.time() - t0


th = threading.Thread(target=waiter)
th.start()
time.sleep(1.0)
ct_ans = secrets.token_urlsafe(48)
call("POST", f"/api/sessions/{sid}/signals", {"kind": "answer", "payload": ct_ans}, token=guest)
th.join()
check("long-poll returns promptly with the answer", box["dt"] < 4 and [s["payload"] for s in box["resp"][1]["signals"]] == [ct_ans], f"dt={box.get('dt')}")

print("terminal state wipes ciphertext")
call("POST", f"/api/sessions/{sid}/signals", {"kind": "connected", "payload": ""}, token=host)
st, g2 = call("GET", f"/api/sessions/{sid}/signals?after=0", token=guest)
check("status=connected and signals wiped", st == 200 and g2["status"] == "connected" and g2["signals"] == [])
st, _ = call("POST", f"/api/sessions/{sid}/signals", {"kind": "ice", "payload": "x"}, token=host)
check("no more signaling after connect → 409", st == 409)
st, _ = call("POST", f"/api/sessions/{sid}/claim", {})
check("connected session cannot be claimed", st == 409)

print("unknown session")
st, _ = call("POST", "/api/sessions/" + secrets.token_urlsafe(16) + "/claim", {})
check("claim on unknown id → 404", st == 404)

print("bye handling")
sid2, host2 = new_session()
st, c = call("POST", f"/api/sessions/{sid2}/claim", {"label": "x" * 200})
check("claim ok, label truncated server-side", st == 200)
call("POST", f"/api/sessions/{sid2}/signals", {"kind": "bye", "payload": ""}, token=c["guestToken"])
st, h2 = call("GET", f"/api/sessions/{sid2}/signals?after=0", token=host2)
check("host sees closed", st == 200 and h2["status"] == "closed" and len(h2["guestLabel"]) == 40)

print(f"\n{passed} passed, {failed} failed")
sys.exit(1 if failed else 0)

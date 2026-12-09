#!/usr/bin/env python3
"""Release gate for Helios: JS kernel (helios14.js) == C kernel (helios.c) byte for byte on the REAL terrain.  usage: python3 check_kernel.py [path-to-mc] [q]"""
import sys, os, re, json, ctypes, subprocess, tempfile, shutil, time
here = os.path.dirname(os.path.abspath(__file__)); root = os.path.dirname(here)
mc = sys.argv[1] if len(sys.argv) > 1 else os.path.join(root, "..", "mc"); q = sys.argv[2] if len(sys.argv) > 2 else "3"
src = open(mc, encoding="utf-8").read(); a = src.index("C_SOURCE = r'''") + len("C_SOURCE = r'''"); csrc = src[a:src.index("'''", a)]
d = tempfile.mkdtemp(prefix="hx_"); open(d + "/terrain.c", "w").write(csrc); shutil.copy(os.path.join(root, "native", "helios.c"), d + "/helios.c")
r = subprocess.run(["gcc", "-O3", "-march=native", "-ffp-contract=off", "-shared", "-fPIC", d + "/helios.c", "-o", d + "/libhelios.so", "-lm"], capture_output=True, text=True)
if r.returncode: print(r.stderr); sys.exit(2)
lib = ctypes.CDLL(d + "/libhelios.so"); N, S, P = 256, 2, 48; G = N + 2 * P
H = (ctypes.c_uint8 * (G * G))(); lib.hx_heights(ctypes.c_uint32(20240607), -256 - P * S, 100 - P * S, G, S, H, 0, G); open(d + "/H.bin", "wb").write(bytes(H))
subprocess.run(["node", os.path.join(here, "kernel_dump.mjs"), d + "/H.bin", d, q], check=True)
p = json.load(open(d + "/params.json")); dirs = open(d + "/dirs.bin", "rb").read(); sun = open(d + "/sun.bin", "rb").read()
dp = (ctypes.c_double * (len(dirs) // 8)).from_buffer_copy(dirs); sp = (ctypes.c_double * (len(sun) // 8)).from_buffer_copy(sun)
out = (ctypes.c_uint8 * (N * N * 2))(); lib.hx_bake.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_double, ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_double, ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
t0 = time.time(); lib.hx_bake(ctypes.addressof(H), N, S, P, ctypes.addressof(dp), p["ND"], p["NS"], p["DS"], ctypes.addressof(sp), p["SD"], p["NT"], p["DT"], ctypes.addressof(out), 0, N); ms = (time.time() - t0) * 1000
js = open(d + "/js_out.bin", "rb").read(); c = bytes(out); bad = sum(1 for x, y in zip(js, c) if x != y)
print("helios kernel q=%s | JS %d ms | C %.0f ms | selftest %r | mismatching bytes: %d / %d | R mean %.1f G mean %.1f" % (q, p["ms"], ms, p["selftest"], bad, len(js), sum(js[0::2]) / (N * N), sum(js[1::2]) / (N * N)))
shutil.rmtree(d, ignore_errors=True); sys.exit(0 if bad == 0 and p["selftest"] == "" else 1)

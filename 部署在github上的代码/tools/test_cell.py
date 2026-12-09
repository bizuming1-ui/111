# -*- coding: utf-8 -*-
# native verification of the fixed loader against the REAL GitHub repo
import os, sys, tempfile, shutil, importlib.util
CELL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "public", "repo", "v13", "kaggle_cell.py")
which = sys.argv[1]
os.environ["MK13_NO_RUN"] = "1"
tmp = tempfile.mkdtemp(prefix="mkt_")
os.chdir(tmp)


def load():
    spec = importlib.util.spec_from_file_location("cell", CELL)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    m.CACHE_DIR = os.path.join(tmp, ".mk13_cache")
    return m


if which == "full":          # T1: whole chain, the v11 core really runs (without apt/rustup auto-install: AUTO_INSTALL False)
    m = load()
    m.CONFIG13["V11"] = {"AUTO_INSTALL": False, "SHOW": False, "BAKE_CHUNKS": 12}
    ns = m.run_v13()
    print("RESULT game html:", ns.get("GAME_PATH"), os.path.getsize(ns["GAME_PATH"]))
    pk = ns.get("V12_PACK")
    print("RESULT pack embedded:", bool(pk), (pk or {}).get("name"))
elif which == "discover":    # T2: wrong folders only -> must be discovered
    m = load()
    m.CONFIG13["ROOTS"] = ["", "public/repo/", "部署在github的代码/public/repo/"]   # the OLD, broken configuration
    b = m.fetch("mc")
    print("RESULT discovered root:", m.CONFIG13["ROOTS"][0], len(b))
    assert len(b) == 483485
elif which == "offline":     # T3: Internet off + a dataset with the repo folder attached
    m = load()
    m.CONFIG13["OFFLINE"] = True
    d = os.path.join(tmp, "input", "ds", "部署在github上的代码", "public", "repo")
    shutil.copytree(os.path.join(os.path.dirname(CELL), ".."), d)
    m._KI.append([os.path.join(dp, f) for dp, _, fs in os.walk(os.path.join(tmp, "input")) for f in fs])
    import hashlib
    b = m.fetch("mc")
    assert hashlib.sha256(b).hexdigest() == "765b129be49d4796f08fc75f9f803f8ce098d72f84b818bf98152fe82e6a1856"
    mf = m.load_json(m.fetch("v13/manifest.json"))
    meta = mf["files"]["v13/js/perf13.js"]
    m.fetch("v13/js/perf13.js", meta["sha256"], meta["size"])
    print("RESULT offline dataset: ok")
elif which == "nonet":       # T4: failure message is explanatory
    m = load()
    m.CONFIG13["MIRRORS"] = []
    m.CONFIG13["REPO"] = "bizuming1-ui/does-not-exist"
    try:
        m.fetch("mc")
    except IOError as e:
        print("RESULT error text:", e)

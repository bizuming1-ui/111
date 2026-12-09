def run_v15():
    global CACHE_DIR
    c = CONFIG15
    CACHE_DIR = os.path.join(work_dir(), ".mk15_cache")
    res = resources() if not EMSCRIPTEN else {"threads": 1, "quota": None, "ram_total": 0, "ram_avail": 0}
    say("MineKaggle v15 Helios II loader | Python %s | %s | repo %s@%s | %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, c["REPO"], c["REF"], "OFFLINE (cache only)" if c["OFFLINE"] else "streaming from GitHub"))
    if not EMSCRIPTEN:
        say("governor: %d threads%s | RAM %.1f GB total, %.1f GB free | AUTO_WINDOW %s" % (res["threads"], (" (cgroup quota %.1f cores)" % res["quota"]) if res["quota"] else "", res["ram_total"] / 2.0 ** 30, res["ram_avail"] / 2.0 ** 30, "ON" if c.get("AUTO_WINDOW") else "off"))
        if c.get("AUTO_WINDOW") and "BAKE_CHUNKS" not in (c.get("V11") or {}):
            c.setdefault("V11", {})["BAKE_CHUNKS"] = plan_window(res)
            say("AUTO_WINDOW: pre-baked window = %dx%d chunks" % (c["V11"]["BAKE_CHUNKS"], c["V11"]["BAKE_CHUNKS"]))
    # ---- core: verified when some layer manifest knows its hash, otherwise taken as is
    known_sha, known_size = None, None
    for layer in c["LAYERS"]:
        mf = get_manifest(layer)
        if mf:
            meta = mf.get("files", {}).get(c["CORE"], {})
            known_sha, known_size = meta.get("sha256"), meta.get("size")
            if known_sha:
                break
    core = fetch(c["CORE"], known_sha, known_size, required=False) if known_sha else None
    core_known = core is not None
    if core is None:
        core = fetch(c["CORE"])        # unverified (repo edited since the manifest) or no manifest at all
    core_src = core.decode("utf-8")
    patched_src, pack_dict, note = core_src, None, "plain v11 core"
    used, forge = None, None
    for layer in c["LAYERS"]:
        try:
            res_l = build_layer(layer, core, core_src, core_known)
        except Exception as e:
            say("%s layer failed (%s) -> next" % (layer, e))
            res_l = None
        if res_l:
            patched_src, pack_dict, note = res_l
            used = layer
            break
    page_name = "minekaggle_v13.html"
    if c.get("V14", True) and used == "v13":
        try:
            r15 = apply_v15(patched_src)
        except Exception as e:
            say("v14/v15 layers failed (%s) -> v13 stays" % e)
            r15 = None
        if r15:
            patched_src, v15_files, v15_ok = r15
            forge = make_forge15(v15_files)
            note = ("v15 Helios II layer over v14 Helios over " if v15_ok else "v14 Helios layer over ") + note
            page_name = "minekaggle_v15.html" if v15_ok else "minekaggle_v14.html"
    say("running: %s%s" % (note, " + Aurora HD pack" if pack_dict else ""))
    ns = {"__name__": "__main__", "__file__": "mc", "V12_PACK": pack_dict, "V12_CONFIG": dict(c.get("V11") or {}), "FORGE14": forge}
    code = compile(patched_src, "mc-v15", "exec")
    exec(code, ns)
    gp = ns.get("GAME_PATH")
    try:
        if gp and os.path.isfile(gp):
            dst = os.path.join(os.path.dirname(gp), page_name)
            shutil.copyfile(gp, dst)
            say("saved a copy as %s  (download it, open in Chrome / Edge: best frame rate, full GPU)" % dst)
    except Exception:
        pass
    say("done in %.1fs" % (time.time() - _T0))
    return ns


if not (os.environ.get("MK15_NO_RUN") or os.environ.get("MK14_NO_RUN") or os.environ.get("MK13_NO_RUN") or os.environ.get("MK12_NO_RUN")):
    CACHE_DIR = os.path.join(work_dir(), ".mk15_cache")
    NS15 = run_v15()

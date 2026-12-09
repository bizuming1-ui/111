# 环境自检: Python / 标准库 / 到本站镜像与 GitHub 的网络 (运行在浏览器里的 Pyodide)
import sys, time, hashlib, zlib
from urllib.parse import quote
print("Python", sys.version.split()[0], "| platform:", sys.platform)
print("zlib ok:", len(zlib.compress(b"x" * 1000)) < 100, "| sha256 ok:", hashlib.sha256(b"a").hexdigest()[:8] == "ca978112")
from js import XMLHttpRequest, location

def probe(url):
    t = time.time()
    try:
        x = XMLHttpRequest.new(); x.open("GET", url, False); x.send()
        return "HTTP %s  %d bytes  %.0f ms" % (x.status, len(str(x.responseText)), (time.time() - t) * 1000)
    except Exception as e:
        return "FAILED " + str(e)[:80]

G = "https://raw.githubusercontent.com/bizuming1-ui/111/main/"
rows = [
    ("本站镜像 mc", str(location.origin) + "/repo/mc"),
    ("本站镜像 材质包", str(location.origin) + "/repo/v12/packs/aurora.mkp"),
    ("GitHub 正确目录 (部署在github上的代码)", G + quote("部署在github上的代码/public/repo/mc")),
    ("GitHub 旧版错误目录 (部署在github的代码)", G + quote("部署在github的代码/public/repo/mc")),
    ("jsDelivr 正确目录", "https://cdn.jsdelivr.net/gh/bizuming1-ui/111@main/" + quote("部署在github上的代码/public/repo/mc")),
    ("本站 GitHub 代理 /api/gh", str(location.origin) + "/api/gh?path=mc"),
]
for name, u in rows:
    print("%-40s %s" % (name, probe(u)))
print("done")

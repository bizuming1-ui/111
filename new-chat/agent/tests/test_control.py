"""控制代理的离线单元测试（不连网）：python3 agent/tests/test_control.py"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from native import Input
from control import Agent

inp = Input()
if sys.platform == "win32":
    assert inp.supported, "Windows 上 inputsim.dll 应可用"
    w, h = inp.screen()
    assert w > 0 and h > 0
    assert any(x["title"] for x in inp.windows())
else:
    assert not inp.supported, "非 Windows 应是占位桩"
    try:
        inp.move(1, 1)
        raise SystemExit("桩函数应抛出 RuntimeError")
    except RuntimeError:
        pass

ag = Agent("http://localhost:3000", "abc", "tok")
assert ag.base == "http://localhost:3000/api/control/abc"
assert ag.vk("ctrl") == 0x11 and ag.vk("Enter") == 0x0D and ag.vk("f5") == 0x74 and ag.vk("F12") == 0x7B
try:
    ag.vk("nonsense")
    raise SystemExit("未知按键应报错")
except ValueError:
    pass
try:
    ag.do({"type": "ui_tree", "args": {}}, 0)
    raise SystemExit("ui_tree 在 Python 代理应不支持")
except RuntimeError as e:
    assert "不支持" in str(e) or "C 输入库" in str(e)
print("OK")

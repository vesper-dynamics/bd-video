"""Synthetic native input and real compositor screenshots in private namespaces."""
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time

from PIL import Image, ImageChops

host = os.environ | {"WAYLAND_DISPLAY": "bd-host"}
nested = os.environ | {"WAYLAND_DISPLAY": "bd-dragon-1"}
logs = Path(os.environ["LOGS"])
target = Path(os.environ["TARGET"])
comp = os.environ["COMPPID"]
assert Path(os.environ["WORK"]).name.startswith("bd-video-smoke.")
assert os.environ["BD_VIDEO_TEST"] == "private"


def wait(check, label):
    for _ in range(100):
        try:
            result = check()
            if result:
                return result
        except (ValueError, OSError, KeyError):
            pass
        time.sleep(.1)
    raise RuntimeError(label)


def snapshot():
    for pid in Path(f"/proc/{comp}/task/{comp}/children").read_text().split():
        env = dict(x.split(b"=",1) for x in Path(f"/proc/{pid}/environ").read_bytes().split(b"\0") if b"=" in x)
        path, token = env.get(b"BD_CONTROL_SOCKET"), env.get(b"BD_CONTROL_TOKEN")
        if not path or not token:
            continue
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(1)
            s.connect(path)
            s.sendall((json.dumps({"version":1,"token":token.decode(),"action":{"kind":"snapshot"}})+"\n").encode())
            return json.loads(s.makefile("rb").readline())
    return None


def capture(name):
    path=logs/(name+".png")
    subprocess.run([target/"debug/examples/appearance-capture",path],env=nested,check=True,timeout=5)
    return path


def command(name,*args):
    subprocess.run([target/"debug/examples/overview-input",name,*map(str,args)],env=host,check=True,timeout=4)
    time.sleep(.25)


def input_click(x,y):
    command("click",x,y)


state=wait(lambda: (s if (s:=snapshot()) and len(s.get("windows",[]))==1 else None),"video window mapped")
assert state["windows"][0].get("geometry")
time.sleep(1)
first=capture("paused")
# Query only the synthetic nested compositor window in the private KWin.
query=subprocess.Popen(["busctl","--address",os.environ["DBUS_SESSION_BUS_ADDRESS"],"call","org.kde.KWin","/KWin","org.kde.KWin","queryWindowInfo"],stdout=subprocess.PIPE)
time.sleep(.3)
input_click(720,450)
info=query.communicate(timeout=3)[0].decode()
assert '"caption" s "Baby Dragon nested compositor"' in info
g={k:float(re.search(rf'"{k}" d (-?[0-9.]+)',info)[1]) for k in ("x","y","width","height")}
assert g["width"]==state["output_width"]
offset=(g["x"],g["y"]+g["height"]-state["output_height"])
geom=state["windows"][0]["geometry"]
# Actual compositor fullscreen request, real pointer motion and idle timeout.
# The fixture is paused, so changes are only due to the controls, never frames.
# Header More uses the familiar hamburger beside the native window controls.
input_click(offset[0]+geom["x"]+geom["width"]-125,offset[1]+geom["y"]+21)
opened=capture("windowed-more")
input_click(offset[0]+geom["x"]+geom["width"]//2,offset[1]+geom["y"]+300)
dismissed=capture("windowed-dismissed")
with Image.open(first) as a, Image.open(opened) as b, Image.open(dismissed) as c:
    a,b,c=[x.convert("RGB") for x in (a,b,c)]
    box=(geom["x"]+geom["width"]-330,geom["y"]+45,geom["x"]+geom["width"]-110,geom["y"]+154)
    assert ImageChops.difference(a.crop(box),b.crop(box)).getbbox(), "hamburger menu did not open"
    assert not ImageChops.difference(a.crop(box),c.crop(box)).getbbox(), "hamburger menu did not dismiss"
input_click(offset[0]+geom["x"]+geom["width"]-159,offset[1]+geom["y"]+21)
fs=wait(lambda: (s if (s:=snapshot()) and s["windows"][0]["placement"]=="fullscreen" else None),"fullscreen placement")
time.sleep(.6)
full=fs["windows"][0]["geometry"]
assert full["width"]==fs["output_width"] and full["height"]==fs["output_height"],full
hidden=capture("fullscreen-clean")
command("motion",offset[0]+full["width"]//2,offset[1]+full["height"]//2)
shown=capture("fullscreen-controls")
# Click an actual fullscreen control (volume up). The paused video must
# remain identical and keyboard escape must still work after the bar fades.
input_click(offset[0]+full["width"]-27,offset[1]+full["height"]-21)
adjusted=capture("fullscreen-volume")
with Image.open(shown) as a, Image.open(adjusted) as b:
    w,h=a.size
    volume=(w-100,h-37,w-46,h-5)
    assert ImageChops.difference(a.convert("RGB").crop(volume),b.convert("RGB").crop(volume)).getbbox(), "fullscreen volume control did not respond"
time.sleep(3.2)
hidden_later=capture("fullscreen-clean-later")
with Image.open(hidden) as a, Image.open(shown) as b, Image.open(hidden_later) as c:
    a,b,c=[x.convert("RGB") for x in (a,b,c)]
    assert a.size==b.size==c.size
    w,h=a.size
    # Top and bottom overlays were revealed, then returned to precisely the
    # same unobstructed frame. The middle of the video must never resize.
    top=(0,0,w,50)
    bottom=(0,h-120,w,h)
    middle=(0,130,w,h-150)
    for box in (top,bottom):
        assert ImageChops.difference(a.crop(box),b.crop(box)).getbbox(), "fullscreen controls did not reveal"
        assert not ImageChops.difference(a.crop(box),c.crop(box)).getbbox(), "fullscreen controls did not disappear"
    assert not ImageChops.difference(a.crop(middle),b.crop(middle)).getbbox(), "movie viewport jumped when controls appeared"
    assert not ImageChops.difference(a.crop(middle),c.crop(middle)).getbbox(), "movie viewport jumped when controls hid"
command("escape")
restored=wait(lambda: (s if (s:=snapshot()) and s["windows"][0]["placement"]=="floating" else None),"Esc did not exit fullscreen")
geom=restored["windows"][0]["geometry"]
time.sleep(.5)
capture("windowed-restored")
print("PASS fullscreen fills output, pointer reveals overlay without shifting video, idle fade hides it, Esc restores")

# Click Play in the last row, below the timeline.
input_click(offset[0]+geom["x"]+36,offset[1]+geom["y"]+geom["height"]-21)
time.sleep(1.2)
second=capture("playing")
time.sleep(1.2)
third=capture("playing-later")
rect=(max(geom["x"]+240,240),max(geom["y"]+130,130),
      min(geom["x"]+geom["width"]-240,state["output_width"]-240),
      min(geom["y"]+geom["height"]-150,state["output_height"]-150))
with Image.open(second) as a, Image.open(third) as b:
    pa=a.convert("RGB").crop(rect)
    pb=b.convert("RGB").crop(rect)
    assert ImageChops.difference(pa,pb).getbbox() is not None,"video did not advance in actual native window"
print("PASS actual native Wayland movie window mapped and rendered changing video frames after Play")

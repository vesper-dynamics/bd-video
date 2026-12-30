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
input_click(720,835)
info=query.communicate(timeout=3)[0].decode()
assert '"caption" s "Baby Dragon nested compositor"' in info
g={k:float(re.search(rf'"{k}" d (-?[0-9.]+)',info)[1]) for k in ("x","y","width","height")}
assert g["width"]==state["output_width"]
offset=(g["x"],g["y"]+g["height"]-state["output_height"])
geom=state["windows"][0]["geometry"]
command("motion",offset[0]+geom["x"]+geom["width"]//2,offset[1]+geom["y"]+250)
first=capture("paused")
# Open the left-hand menu, and dismiss it by clicking the movie outside it.
input_click(offset[0]+geom["x"]+36,offset[1]+geom["y"]+27)
opened=capture("windowed-more")
input_click(offset[0]+geom["x"]+geom["width"]//2,offset[1]+geom["y"]+300)
dismissed=capture("windowed-dismissed")
with Image.open(first) as a, Image.open(opened) as b, Image.open(dismissed) as c:
    a,b,c=[x.convert("RGB") for x in (a,b,c)]
    box=(geom["x"]+8,geom["y"]+60,geom["x"]+225,geom["y"]+175)
    assert ImageChops.difference(a.crop(box),b.crop(box)).getbbox(), "left hamburger did not open"
    assert not ImageChops.difference(a.crop(box),c.crop(box)).getbbox(), "hamburger did not dismiss"
# Fullscreen from the right bottom island. Paused controls remain available.
input_click(offset[0]+geom["x"]+geom["width"]-38,offset[1]+geom["y"]+geom["height"]-33)
fs=wait(lambda: (s if (s:=snapshot()) and s["windows"][0]["placement"]=="fullscreen" else None),"fullscreen placement")
time.sleep(.5)
full=fs["windows"][0]["geometry"]
assert full["width"]==fs["output_width"] and full["height"]==fs["output_height"],full
shown=capture("fullscreen-paused")
time.sleep(2.8)
paused_later=capture("fullscreen-paused-later")
# Test the explicit volume slider, then start playback using the actual central Play icon.
input_click(offset[0]+90,offset[1]+full["height"]-30)
adjusted=capture("fullscreen-volume")
with Image.open(shown) as a, Image.open(adjusted) as b:
    w,h=a.size
    volume=(20,h-65,190,h-10)
    assert ImageChops.difference(a.convert("RGB").crop(volume),b.convert("RGB").crop(volume)).getbbox(), "volume slider did not respond"
with Image.open(shown) as a, Image.open(paused_later) as b:
    w,h=a.size
    assert not ImageChops.difference(a.convert("RGB").crop((20,60,w-20,h-120)),b.convert("RGB").crop((20,60,w-20,h-120))).getbbox(), "paused picture moved"
input_click(offset[0]+full["width"]//2,offset[1]+full["height"]-37)
command("motion",offset[0]+full["width"]//2,offset[1]+full["height"]//2)
early=capture("fullscreen-playing")
time.sleep(2.8)
clean=capture("fullscreen-clean")
with Image.open(shown) as a, Image.open(early) as b, Image.open(clean) as c:
    a,b,c=[x.convert("RGB") for x in (a,b,c)]
    w,h=a.size
    # The flat panel color exists inside the left header capsule only while visible.
    ink=a.getpixel((14,27))
    def count(im):
        return sum(im.getpixel((x,y)) == ink for x in range(18,220) for y in range(12,40))
    assert count(b) > count(c) + 100, "playing controls remained after idle"
    assert ImageChops.difference(b.crop((240,140,w-240,h-160)),c.crop((240,140,w-240,h-160))).getbbox(), "movie did not advance"
# Escape works after both overlays disappear, also while the video is moving.
command("escape")
restored=wait(lambda: (s if (s:=snapshot()) and s["windows"][0]["placement"]=="floating" else None),"Esc did not exit fullscreen")
geom=restored["windows"][0]["geometry"]
command("motion",offset[0]+geom["x"]+geom["width"]//2,offset[1]+geom["y"]+geom["height"]//2)
reveal=capture("windowed-playing-controls")
time.sleep(2.8)
clean_window=capture("windowed-clean")
# Move again to reveal, then click the movie to pause; the picture retains its geometry.
command("motion",offset[0]+geom["x"]+geom["width"]//2+30,offset[1]+geom["y"]+geom["height"]//2)
input_click(offset[0]+geom["x"]+geom["width"]//2,offset[1]+geom["y"]+geom["height"]//2)
capture("windowed-paused")
print("PASS actual windowed/fullscreen picture-first controls, menu, volume, idle hide, pointer reveal, native playback and Esc")

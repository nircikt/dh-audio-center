# -*- coding: utf-8 -*-
"""戴灵厂商效果状态存储（C:\\ProgramData\\SOMIC\\DAILING）。

这是厂商程序与 APO 之间的活合约面：
  Profiles.json                       各档位（Default/FPS/MOBA/MMORPG）的 54 项播放 + 24 项录音参数
  EffectStatus\\EffectStatus_*.json    当前设备已生效的效果属性（Properties）
  Settings.json                       当前档位 CurrentProfileName
写入前自动备份到本应用数据目录，便于回滚。
"""
import hashlib
import io
import json
import os
import shutil
import time

ROOT = os.environ.get("SOMIC_DAILING_ROOT", r"C:\ProgramData\SOMIC\DAILING")
BACKUP_DIR = os.path.join(os.environ.get("DH_DATA_DIR") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "data"), "vendor_backup")


def _path(*parts):
    return os.path.join(ROOT, *parts)


def sha256(path):
    try:
        return hashlib.sha256(open(path, "rb").read()).hexdigest()
    except Exception:
        return ""


def _load(path):
    with io.open(path, encoding="utf-8-sig") as f:
        return json.load(f)


def _dump(path, obj):
    tmp = path + ".tmp"
    with io.open(tmp, "w", encoding="utf-8") as f:
        f.write(json.dumps(obj, ensure_ascii=False, indent=2) + "\n")
    os.replace(tmp, path)


def backup(tag="auto"):
    """把三个文件复制到备份目录，返回备份路径列表。"""
    stamp = time.strftime("%Y%m%d-%H%M%S")
    dst = os.path.join(BACKUP_DIR, "%s-%s" % (tag, stamp))
    os.makedirs(dst, exist_ok=True)
    out = []
    for rel in (("Profiles.json",), ("Settings.json",),
                ("EffectStatus", "EffectStatus_0x3654_0x4255_CJT_Headphone.json"),
                ("EffectStatus", "EffectStatus_0x3654_0x4255_CJT_Microphone.json")):
        src = _path(*rel)
        if os.path.isfile(src):
            t = os.path.join(dst, os.path.join(*rel))
            os.makedirs(os.path.dirname(t), exist_ok=True)
            shutil.copy2(src, t)
            out.append(t)
    return out


def read_all():
    """返回档位、当前设备效果状态、设置与文件哈希。"""
    res = {"root": ROOT, "available": os.path.isdir(ROOT)}
    try:
        prof = _load(_path("Profiles.json"))
        res["profiles"] = [{"name": p.get("ProfileName"),
                            "vendor_id": p["Templates"][0].get("VendorID"),
                            "product_id": p["Templates"][0].get("ProductID"),
                            "playback": p["Templates"][0].get("PlaybackProperties", {}),
                            "capture": p["Templates"][0].get("CaptureProperties", {})}
                           for p in prof]
    except Exception as e:
        res["profiles"] = []
        res["profiles_error"] = str(e)
    try:
        res["effect_status"] = [
            {"file": os.path.basename(p), "data": _load(p)}
            for p in sorted(_glob("EffectStatus", "*.json"))
        ]
    except Exception as e:
        res["effect_status"] = []
        res["effect_status_error"] = str(e)
    try:
        res["settings"] = _load(_path("Settings.json"))
    except Exception as e:
        res["settings"] = {}
        res["settings_error"] = str(e)
    res["hashes"] = {"Profiles.json": sha256(_path("Profiles.json")),
                     "Settings.json": sha256(_path("Settings.json"))}
    names = [p.get("name") for p in res.get("profiles", [])]
    cur = (res.get("settings") or {}).get("CurrentProfileName", "")
    res["effective_profile"] = cur if cur in names else ("Default" if "Default" in names else "")
    return res


def _glob(dirname, pattern):
    import glob
    return glob.glob(_path(dirname, pattern))


def active_profile():
    try:
        return _load(_path("Settings.json")).get("CurrentProfileName", "")
    except Exception:
        return ""


def set_props(props, live_only=True, profile=None, tag="dh", scope=None):
    """写效果属性。live_only=True 只写 EffectStatus（当前设备已生效）；
    profile 给定档位名时，同时把属性写进该档位的播放/录音参数。
    scope="playback" 只写耳机端点，scope="capture" 只写麦克风端点，None 写两者。"""
    backups = backup(tag)
    written = []
    if live_only:
        for p in _glob("EffectStatus", "*.json"):
            name = os.path.basename(p)
            is_mic = "Microphone" in name
            if scope == "playback" and is_mic:
                continue
            if scope == "capture" and not is_mic:
                continue
            data = _load(p)
            props_map = data.setdefault("Properties", {})
            props_map.update(props)
            _dump(p, data)
            written.append(name)
    if profile:
        prof = _load(_path("Profiles.json"))
        hit = next((x for x in prof if x.get("ProfileName") == profile), None)
        if hit is None:
            return {"ok": False, "error": "未知档位 %s" % profile, "backups": backups}
        tpl = hit["Templates"][0]
        pb, cap = tpl.get("PlaybackProperties", {}), tpl.get("CaptureProperties", {})
        for k, v in props.items():
            if scope == "capture":
                if k in cap:
                    cap[k] = v
            elif scope == "playback":
                if k in pb:
                    pb[k] = v
            elif k in pb:
                pb[k] = v
            elif k in cap:
                cap[k] = v
        _dump(_path("Profiles.json"), prof)
        written.append("Profiles.json:" + profile)
    return {"ok": True, "written": written, "backups": backups,
            "hashes": {"Profiles.json": sha256(_path("Profiles.json"))}}


def profile_eq(name):
    """读取某档位的 10 段 EQ（EqBnad1..10 + Equalizer10Bands），供双向同步使用。"""
    try:
        prof = _load(_path("Profiles.json"))
    except Exception:
        return None
    hit = next((x for x in prof if x.get("ProfileName") == name), None)
    if hit is None:
        return None
    pb = hit["Templates"][0].get("PlaybackProperties", {})
    vals = []
    for i in range(1, 11):
        key = "EqBnad%d" % i
        v = pb.get(key)
        vals.append(int(round(float(v))) if isinstance(v, (int, float)) else 0)
    return {"name": name, "eqbnad": vals, "equalizer10bands": int(pb.get("Equalizer10Bands", 0) or 0)}


def set_active_profile(name):
    backups = backup("profile")
    st = _load(_path("Settings.json"))
    st["CurrentProfileName"] = name
    _dump(_path("Settings.json"), st)
    return {"ok": True, "current": name, "backups": backups,
            "hashes": {"Settings.json": sha256(_path("Settings.json"))}}

#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
DH Audio Center · 本地后端
只做三件事：读 SpectralAudio APO 运行时状态、写它的参数、枚举 Windows 输出端点 + 官网驱动版本比对。
不注入游戏进程、不读写游戏内存、不分发第三方驱动/APO 二进制。
"""
import json, os, re, subprocess, glob, time, sys, threading
import urllib.request as _urlreq
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse

try:
    import vendorstore as vs
except Exception:  # 厂商存储不可用时不影响 APO 控制面
    vs = None

try:
    import hid_status as hs
except Exception:  # 只读 HID 不可用时不影响控制面
    hs = None

try:
    import winendpoint as we
except Exception:  # 非 Windows / COM 不可用时端点控制降级
    we = None

try:
    import hid_endpoint_map as hem
except Exception:  # HID->端点只读映射不可用时降级
    hem = None

try:
    import eq_wizard as ew
except Exception:  # 本地 EQ 向导不可用时降级
    ew = None

try:
    import asr_local as al
except Exception:  # 离线 ASR 骨架不可用时降级
    al = None

try:
    import hid_battery as hbat
except Exception:  # 电量查询通道不可用时降级
    hbat = None

HOST, PORT = "127.0.0.1", 8737
WEB_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "web")
PF = os.environ.get("ProgramFiles", r"C:\Program Files")
PROGRAMDATA = os.environ.get("ProgramData", r"C:\ProgramData")
DRIVER_API = "https://api.dailing.top/front/driverSoftware/list"


def find_install_dir():
    for p in sorted(glob.glob(os.path.join(PF, "SpectralAudio", "*"))):
        if os.path.isfile(os.path.join(p, "spectral_apo_runtime.exe")):
            return p
    return None


INSTALL_DIR = find_install_dir()


def cli(*args, timeout=15):
    if not INSTALL_DIR:
        return False, "", "未找到 SpectralAudio 安装目录"
    exe = os.path.join(INSTALL_DIR, "spectral_apo_runtime.exe")
    try:
        argv = []
        for a in args:
            if isinstance(a, float) and a.is_integer():
                argv.append(str(int(a)))
            else:
                argv.append(str(a))
        r = subprocess.run([exe, *argv], capture_output=True, timeout=timeout)
        return (r.returncode == 0), r.stdout.decode("utf-8", "replace").strip(), r.stderr.decode("utf-8", "replace").strip()
    except Exception as e:
        return False, "", str(e)


# ---------- settings 位域（与 SpectralAudio-Panel.ps1 一致，实测 100%=97538 / 75%=89538） ----------
def decode(word):
    w = int(word) & 0xFFFFFFFF
    return {
        "game": (w & 3) | ((w >> 13) & 4),
        "level": ((w >> 2) & 3) | ((w >> 14) & 4),
        "bypass": bool((w >> 4) & 1),
        "gain": (w >> 5) & 1023,
        "strength10": 1000 if not ((w >> 27) & 1) else (((w >> 17) & 1023) | ((w >> 18) & 1024)),
    }


def encode(d):
    g, lv = int(d["game"]), int(d["level"])
    w = (g & 3) | ((g & 4) << 13) | ((lv & 3) << 2) | ((lv & 4) << 14)
    if d.get("bypass"):
        w |= 1 << 4
    w |= (int(d["gain"]) & 1023) << 5
    s10 = int(d.get("strength10", 1000))
    if s10 != 1000:
        w |= ((s10 & 1023) << 17) | ((s10 & 1024) << 18) | (1 << 27)
    return w & 0xFFFFFFFF


def get_status_raw():
    ok, out, err = cli("status")
    if not ok or not out:
        return None
    try:
        return json.loads(out)
    except Exception:
        return None


def read_install_meta():
    try:
        with open(os.path.join(PROGRAMDATA, "SpectralAudio", "install.json"), encoding="utf-8-sig") as f:
            return json.load(f)
    except Exception:
        return {}


def live_instance(st):
    inst = [i for i in st.get("instances", []) if i.get("frames")]
    return max(inst, key=lambda i: i.get("frames", 0)) if inst else {}


def api_status():
    st = get_status_raw()
    meta = read_install_meta()
    if not st or st.get("error"):
        return {"connected": False, "device": meta.get("endpoint_name", ""), "rate": 48000, "channels": 2,
                "gain": 100.0, "bypass": False, "drc": {"enabled": False, "mode": 0},
                "eq": {"enabled": False, "bands": [0] * 10, "raw_unit": 1.0},
                "stats": {"callbacks": 0, "faults": 0, "max_callback_us": 0}}
    d = decode(st.get("settings", 0))
    li = live_instance(st)
    eq = st.get("eq", {}) or {}
    raw_bands = [float(x) for x in (eq.get("bands") or [0] * 10)][:10]
    unit = 100.0 if any(abs(b) > 6 for b in raw_bands) else 1.0
    bands = [round(b / unit, 2) for b in raw_bands]
    while len(bands) < 10:
        bands.append(0.0)
    return {"connected": True, "device": meta.get("endpoint_name", ""),
            "rate": li.get("rate") or 48000, "channels": li.get("channels") or 2,
            "gain": round(d["strength10"] / 10.0, 1), "bypass": d["bypass"],
            "drc": {
                "enabled": bool((st.get("drc") or {}).get("enabled")),
                "mode": int((st.get("drc") or {}).get("mode") or 0),
                "code": (int(st.get("settings", 0)) >> 29) & 7,
            },
            "eq": {"enabled": bool(eq.get("enabled")), "bands": bands, "raw_unit": unit},
            "stats": {"callbacks": li.get("callbacks", 0), "faults": li.get("faults", 0),
                      "max_callback_us": li.get("max_callback_us", 0)},
            "settings": st.get("settings")}


def apply_settings(mutator):
    st = get_status_raw()
    if not st:
        return False, "读取状态失败"
    d = decode(st.get("settings", 0))
    mutator(d)
    ok, out, err = cli("set", encode(d))
    return (ok, "" if ok else (err or out or "写入失败（需要管理员权限）"))


def vendor_eq_to_apo(values, unit=None):
    """厂商 EqBnad 整数 -> APO eq 原始值。unit 由 APO 当前刻度决定（默认启发式）。"""
    vals = [int(round(float(v))) for v in values][:10]
    while len(vals) < 10:
        vals.append(0)
    if unit is None:
        unit = 100.0 if any(abs(v) > 6 for v in vals) else 1.0
    return unit, [int(round(v * unit)) for v in vals]


def apo_eq_to_vendor(bands):
    """APO eq 归一化分贝 -> 厂商 EqBnad 整数（厂商档位用 ±6..±10 的整数刻度）。"""
    out = []
    for b in bands[:10]:
        v = int(round(float(b)))
        out.append(max(-12, min(12, v)))
    while len(out) < 10:
        out.append(0)
    return out


def eq_unit():
    st = get_status_raw() or {}
    raw = [float(x) for x in ((st.get("eq") or {}).get("bands") or [0] * 10)]
    return 100.0 if any(abs(b) > 6 for b in raw) else 1.0


PRESETS = {
    "均衡": {"gain": 100, "drc": [False, 0], "eq": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "eq_enabled": False},
    "脚步": {"gain": 120, "drc": [False, 0], "eq": [0, 0, 1, 2, 2, 1, 0, -1, -1, 0], "eq_enabled": True},
    "夜间": {"gain": 80, "drc": [True, 1], "eq": [0, 0, 0, 0, 0, 0, 0, -2, -2, -1], "eq_enabled": True},
    "7.1定位": {"gain": 120, "drc": [False, 0], "eq": [0, 0, 1, 2, 3, 2, 1, 0, -1, -1], "eq_enabled": True},
}


def api_devices():
    if not INSTALL_DIR:
        return []
    exe = os.path.join(INSTALL_DIR, "spectral_apo_measure.exe")
    try:
        r = subprocess.run([exe, "--list"], capture_output=True, timeout=20)
        txt = r.stdout.decode("utf-8", "replace")
        start = txt.find("[")
        return json.loads(txt[start:]) if start >= 0 else []
    except Exception:
        return []


# ---------- 厂商参数库（从 D:\DAILING\UI\Configs 静态提取，仅数据） ----------
DATA_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data", "vendor")


def load_vendor(name):
    try:
        with open(os.path.join(DATA_DIR, name), encoding="utf-8-sig") as f:
            return json.load(f)
    except Exception:
        return []


# ---------- 效果模块规格（rewrite 模块 -> 厂商存储键） ----------
# 范围标注：证到的写实值，未证到的写"保守刻度"并在 UI 标注。switch = 0/1。
MODULE_SPEC = [
    {"id": "vss", "name": "7.1 虚拟音箱位移", "scope": "playback", "controls": [
        {"key": "SpeakerShifter", "label": "虚拟音箱", "type": "switch"},
        {"key": "LF_ANGLE", "label": "LF 角度", "type": "int", "min": -180, "max": 180},
        {"key": "RF_ANGLE", "label": "RF 角度", "type": "int", "min": -180, "max": 180},
        {"key": "LS_ANGLE", "label": "LS 角度", "type": "int", "min": -180, "max": 180},
        {"key": "RS_ANGLE", "label": "RS 角度", "type": "int", "min": -180, "max": 180},
        {"key": "LB_ANGLE", "label": "LB 角度", "type": "int", "min": -180, "max": 180},
        {"key": "RB_ANGLE", "label": "RB 角度", "type": "int", "min": -180, "max": 180},
        {"key": "C_ANGLE", "label": "C 角度", "type": "int", "min": -180, "max": 180},
        {"key": "LFE_ANGLE", "label": "LFE 角度", "type": "int", "min": -180, "max": 180},
        {"key": "LF_DIST", "label": "LF 距离", "type": "int", "min": -10, "max": 10},
        {"key": "RF_DIST", "label": "RF 距离", "type": "int", "min": -10, "max": 10},
        {"key": "LS_DIST", "label": "LS 距离", "type": "int", "min": -10, "max": 10},
        {"key": "RS_DIST", "label": "RS 距离", "type": "int", "min": -10, "max": 10},
        {"key": "LB_DIST", "label": "LB 距离", "type": "int", "min": -10, "max": 10},
        {"key": "RB_DIST", "label": "RB 距离", "type": "int", "min": -10, "max": 10},
        {"key": "C_DIST", "label": "C 距离", "type": "int", "min": -10, "max": 10},
        {"key": "LFE_DIST", "label": "LFE 距离", "type": "int", "min": -10, "max": 10},
    ]},
    {"id": "environment", "name": "环境仿真音效", "scope": "playback", "controls": [
        {"key": "EnvironmentEffects", "label": "环境音效", "type": "switch"},
        {"key": "EnvironmentEffects_Mode", "label": "环境预设(0-27)", "type": "int", "min": 0, "max": 27},
        {"key": "EnvironmentEffects_Room", "label": "房间大小", "type": "int", "min": 0, "max": 2},
    ]},
    {"id": "surround_headphone", "name": "Xear 7.1 环绕", "scope": "playback", "controls": [
        {"key": "XearSurroundHeadphone", "label": "环绕", "type": "switch"},
        {"key": "XearSurroundHeadphone_Mode", "label": "模式", "type": "int", "min": 0, "max": 1},
        {"key": "XearSurroundHeadphone_Room", "label": "房间大小", "type": "int", "min": 0, "max": 2},
    ]},
    {"id": "smart_volume", "name": "智能音量", "scope": "playback", "controls": [
        {"key": "XearSmartVolume", "label": "智能音量", "type": "switch"},
        {"key": "XearSmartVolume_Level", "label": "等级", "type": "int", "min": 0, "max": 100},
        {"key": "XearSmartVolume_Mode", "label": "模式", "type": "int", "min": 0, "max": 1},
    ]},
    {"id": "voice_clarity", "name": "人声清晰化", "scope": "playback", "controls": [
        {"key": "XearVoiceClarity", "label": "人声清晰化", "type": "switch"},
        {"key": "XearVoiceClarity_Level", "label": "等级", "type": "int", "min": 0, "max": 10},
        {"key": "XearVoiceClarity_NSLevel", "label": "噪音抑制", "type": "int", "min": 0, "max": 10},
    ]},
    {"id": "audio_brilliant", "name": "音频明亮化", "scope": "playback", "controls": [
        {"key": "XearAudioBrilliant", "label": "明亮化", "type": "switch"},
        {"key": "XearAudioBrilliant_Level", "label": "等级", "type": "int", "min": 0, "max": 10},
    ]},
    {"id": "dynamic_bass", "name": "动态低频", "scope": "playback", "controls": [
        {"key": "XearDynamicBass", "label": "动态低频", "type": "switch"},
        {"key": "XearDynamicBass_Level", "label": "等级", "type": "int", "min": 0, "max": 10},
        {"key": "XearDynamicBass_Freq", "label": "截取频率(Hz)", "type": "int", "min": 50, "max": 500},
    ]},
    {"id": "miceq", "name": "麦克风均衡器", "scope": "capture", "controls": [
        {"key": "Equalizer10Bands", "label": "麦克风 EQ 开关", "type": "switch"},
        {"key": "EqBnad1", "label": "63Hz", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad2", "label": "125Hz", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad3", "label": "250Hz", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad4", "label": "500Hz", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad5", "label": "1k", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad6", "label": "2k", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad7", "label": "4k", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad8", "label": "6k", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad9", "label": "8k", "type": "int", "min": -12, "max": 12},
        {"key": "EqBnad10", "label": "16k", "type": "int", "min": -12, "max": 12},
    ]},
    {"id": "noise_reduction", "name": "麦克风降噪", "scope": "capture", "controls": [
        {"key": "NoiseReduction", "label": "降噪", "type": "switch"},
        {"key": "NoiseReduction_Level", "label": "强度", "type": "int", "min": 0, "max": 30},
    ]},
    {"id": "hd_noise_reduction", "name": "HD 降噪", "scope": "capture", "controls": [
        {"key": "HDNoiseReduction", "label": "HD 降噪", "type": "switch"},
    ]},
    {"id": "recording_effect", "name": "麦克风录音特效", "scope": "capture", "controls": [
        {"key": "Compressor", "label": "压缩器", "type": "switch"},
        {"key": "NoiseGate", "label": "噪声门", "type": "switch"},
        {"key": "LDR", "label": "长距离录音", "type": "switch"},
    ]},
    {"id": "singfx_echo", "name": "Xear SingFX 回音", "scope": "capture", "controls": [
        {"key": "XearSingFX_Echo", "label": "回音", "type": "switch"},
        {"key": "XearSingFX_Echo_Level", "label": "强度", "type": "int", "min": 0, "max": 100},
    ]},
    {"id": "singfx_keyshifting", "name": "Xear SingFX 音阶", "scope": "capture", "controls": [
        {"key": "XearSingFX_KeyShifting", "label": "音阶升降", "type": "switch"},
        {"key": "XearSingFX_KeyShifting_Level", "label": "半音", "type": "int", "min": -12, "max": 12},
    ]},
    {"id": "singfx_vocalfading", "name": "Xear SingFX 原音消除", "scope": "capture", "controls": [
        {"key": "XearSingFX_VocalFading", "label": "原音消除", "type": "switch"},
        {"key": "XearSingFX_VocalFading_Level", "label": "人声↔无人声", "type": "int", "min": 0, "max": 100},
    ]},
    {"id": "xear_magic_voice", "name": "Xear 魔幻音效", "scope": "capture", "controls": [
        {"key": "XearSingFX_MagicVoice", "label": "魔幻音效", "type": "switch"},
        {"key": "XearSingFX_MagicVoice_Mode", "label": "模式", "type": "int", "min": 0, "max": 3},
        {"key": "AIMagicVoice", "label": "AI 魔幻音效", "type": "switch"},
    ]},
    {"id": "surround_max", "name": "环绕扩增", "scope": "playback", "controls": [
        {"key": "SurroundMax", "label": "环绕扩增", "type": "switch"},
    ]},
    {"id": "ai_nr_playback", "name": "AI 降噪（播放）", "scope": "playback", "controls": [
        {"key": "AINoiseReduction", "label": "AI 降噪", "type": "switch"},
        {"key": "AINoiseReduction_Level", "label": "等级 0-3", "type": "int", "min": 0, "max": 3},
    ]},
    {"id": "ai_nr_capture", "name": "AI 降噪（录音）", "scope": "capture", "controls": [
        {"key": "AINoiseReduction", "label": "AI 降噪", "type": "switch"},
        {"key": "AINoiseReduction_Level", "label": "等级 0-3", "type": "int", "min": 0, "max": 3},
    ]},
    {"id": "head_tracking", "name": "3D 头追", "scope": "playback", "controls": [
        {"key": "HeadTracking", "label": "头部追踪", "type": "switch"},
        {"key": "HeadTracking_Reverb", "label": "空间混响", "type": "switch"},
    ]},
]


def module_lookup(mid):
    return next((m for m in MODULE_SPEC if m["id"] == mid), None)


def api_modules():
    """返回模块规格 + 当前档位值 + 当前生效值。"""
    cur = vs.active_profile() or "Default"
    prof = None
    try:
        allp = vs.read_all()["profiles"]
        prof = next((p for p in allp if p["name"] == cur), None)
        if prof is None:
            prof = next((p for p in allp if p["name"] == "Default"), None)
            cur = "Default" if prof else cur
    except Exception:
        prof = None
    live, live_mic = {}, {}
    try:
        for es in vs.read_all().get("effect_status", []):
            props = es["data"].get("Properties", {}) or {}
            if "Headphone" in es["file"]:
                live.update(props)
            else:
                live_mic.update(props)
    except Exception:
        pass
    out = []
    for m in MODULE_SPEC:
        vals = {}
        for c in m["controls"]:
            eff = live_mic if m["scope"] == "capture" else live
            if prof is None:
                v = eff.get(c["key"])
            else:
                src = prof["capture"] if m["scope"] == "capture" else prof["playback"]
                v = eff.get(c["key"], src.get(c["key"]))
            vals[c["key"]] = v
        out.append({"id": m["id"], "name": m["name"], "scope": m["scope"],
                    "controls": m["controls"], "values": vals})
    return {"profile": cur, "modules": out}


def api_catalog():
    """返回 30 个模块的实现矩阵 + 厂商 3 套场景档位 + 12 组 EQ 预设。"""
    docs = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "docs", "features.json")
    mods = []
    try:
        with open(os.path.normpath(docs), encoding="utf-8") as f:
            mods = json.load(f).get("modules", [])
    except Exception:
        pass
    profiles = []
    for p in load_vendor("DefaultProfiles.json"):
        tpl = (p.get("Templates") or [{}])[0]
        pb = tpl.get("PlaybackProperties") or {}
        profiles.append({
            "name": p.get("ProfileName"),
            "eq": [pb.get("EqBnad%d" % i, 0) for i in range(1, 11)],
            "eq_enabled": bool(pb.get("Equalizer10Bands")),
            "shifter": bool(pb.get("SpeakerShifter")),
            "surroundmax": bool(pb.get("SurroundMax")),
            "brilliant": [pb.get("XearAudioBrilliant"), pb.get("XearAudioBrilliant_Level")],
            "dynamic_bass": [pb.get("XearDynamicBass"), pb.get("XearDynamicBass_Level"), pb.get("XearDynamicBass_Freq")],
            "angles": {k: pb.get(k) for k in ("LF_ANGLE", "RF_ANGLE", "C_ANGLE", "LS_ANGLE", "RS_ANGLE", "LB_ANGLE", "RB_ANGLE")},
        })
    return {
        "modules": [{"id": m.get("id"), "name": m.get("name_zh") or m.get("id"),
                     "source": m.get("source"), "impl": m.get("impl"), "reuse": m.get("reuse"),
                     "params": m.get("params")} for m in mods],
        "vendor_profiles": profiles,
        "vendor_eq": load_vendor("EQ2Preset.json"),
        "counts": {k: sum(1 for m in mods if m.get("reuse") == k)
                   for k in ("rewrite", "reuse_public_api", "not_possible")},
    }


# ---------- 官网驱动列表 ----------
_driver_cache = {"ts": 0, "data": None}


def fetch_driver_list(max_age=6 * 3600):
    if _driver_cache["data"] and time.time() - _driver_cache["ts"] < max_age:
        return _driver_cache["data"]
    try:
        req = _urlreq.Request(DRIVER_API, headers={"User-Agent": "DHAudioCenter/0.1"})
        with _urlreq.urlopen(req, timeout=12) as r:
            rows = json.loads(r.read().decode("utf-8", "replace")).get("rows") or []
        _driver_cache.update(ts=time.time(), data=rows)
        return rows
    except Exception:
        return _driver_cache["data"] or []


def installed_driver():
    import winreg
    roots = [r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
             r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"]
    best = {}
    for root in roots:
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, root) as k:
                for i in range(winreg.QueryInfoKey(k)[0]):
                    try:
                        with winreg.OpenKey(k, winreg.EnumKey(k, i)) as sub:
                            dn = str(winreg.QueryValueEx(sub, "DisplayName")[0])
                            if "DAILING" not in dn.upper():
                                continue
                            item = {"name": dn}
                            for f in ("DisplayVersion", "InstallLocation", "InstallDate"):
                                try:
                                    item[f] = winreg.QueryValueEx(sub, f)[0]
                                except Exception:
                                    pass
                            if "version" not in best:
                                best = {"name": dn, "version": item.get("DisplayVersion", ""),
                                        "location": item.get("InstallLocation", ""),
                                        "install_date": str(item.get("InstallDate", ""))}
                    except Exception:
                        continue
        except Exception:
            continue
    return best


def api_driver():
    """官网 driverVersion 是占位符（如 1.0.20.1），不可比大小：按 releaseDate 取最新。"""
    local = installed_driver()
    rows = sorted(fetch_driver_list(), key=lambda r: str(r.get("releaseDate") or ""))
    latest = rows[-1] if rows else None
    rel = str((latest or {}).get("releaseDate") or "").replace("-", "")
    ins = str(local.get("install_date") or "")
    newer = bool(rel and ins and rel > ins)
    return {"installed": local, "latest": latest, "update_available": newer,
            "catalog": [{"name": r.get("driverName"), "version": r.get("driverVersion"),
                         "size_mb": round((r.get("fileSize") or 0) / 1048576, 1),
                         "date": r.get("releaseDate"), "url": r.get("downloadUrl")} for r in rows]}


LED_MODES = [
    {"id": 0, "name": "长亮"},
    {"id": 1, "name": "循环变色"},
    {"id": 2, "name": "呼吸"},
    {"id": 3, "name": "心跳"},
]


def api_led():
    """只读：LEDColorArrayConfig.json 的 128 项插值色表 + Settings.json 的 LED 设备 VID。

    实际下发走厂商 HID 报文（ledKeys / LedMode），本应用不持有该协议，故只做预览。
    """
    out = {"available": False, "colors": [], "vid": None, "modes": LED_MODES}
    try:
        cfg = load_vendor("LEDColorArrayConfig.json")
        raw = cfg.get("ColorArray") if isinstance(cfg, dict) else None
        if not raw:
            out["error"] = "LEDColorArrayConfig.json 缺少 ColorArray"
            return out
        out["colors"] = [str(c) for c in raw]
        out["available"] = True
    except Exception as e:
        out["error"] = str(e)
        return out
    try:
        st = load_vendor("Settings.json")
        if isinstance(st, dict):
            out["vid"] = st.get("LEDControlDevice_VID")
    except Exception as e:
        out["error"] = str(e)
    return out


# ---------- 预设应用（HTTP 与自动切换共用） ----------
def apply_preset(name):
    pr = PRESETS.get(name)
    vendor_names = {p["name"] for p in api_catalog()["vendor_profiles"]}
    if not pr:
        vp = next((x for x in api_catalog()["vendor_profiles"] if x["name"] == name), None)
        if not vp:
            return {"ok": False, "error": "未知预设", "name": name}
        pr = {"gain": 120 if vp["shifter"] else 100, "drc": [False, 0],
              "eq": [max(-15, min(15, int(x))) for x in vp["eq"]],
              "eq_enabled": bool(vp["eq_enabled"])}
    ok1, m1 = apply_settings(lambda d: d.update(strength10=int(pr["gain"] * 10)))
    ok2, o2, e2 = cli("drc", 1 if pr["drc"][0] else 0, pr["drc"][1])
    u = eq_unit()
    ok3, o3, e3 = cli("eq", 1 if pr.get("eq_enabled") else 0, *[int(round(x * u)) for x in pr["eq"]])
    ok, msg = (ok1 and ok2 and ok3), (m1 or e2 or e3 or "")
    synced = False
    # 厂商档位：同时写 SOMIC 存储，非管理员也能让厂商 APO 生效
    if vs and name in vendor_names:
        vals = [max(-12, min(12, int(round(float(x))))) for x in pr["eq"]]
        props = {"Equalizer10Bands": 1 if any(vals) else 0}
        props.update({"EqBnad%d" % (i + 1): v for i, v in enumerate(vals)})
        vr = vs.set_props(props, live_only=True, profile=None, tag="dh-preset", scope="playback")
        synced = bool(vr.get("ok"))
        if synced:
            ok = True
            msg = "已同步厂商存储" + (" · APO 写入失败（需管理员）" if not ok3 else "")
    return {"ok": ok, "error": "" if ok else msg, "name": name,
            "vendor_synced": synced, "apo_ok": bool(ok1 and ok2 and ok3)}


# ---------- 自定义配置档（本应用侧，不动厂商文件） ----------
APP_DIR = os.path.dirname(os.path.abspath(__file__))
WRITE_DIR = os.environ.get("DH_DATA_DIR") or os.path.join(APP_DIR, "data")
USER_DIR = os.path.join(WRITE_DIR, "user_profiles")


def _user_path(name):
    safe = re.sub(r'[\\/:*?"<>|]+', "_", str(name)).strip()[:48]
    return os.path.join(USER_DIR, safe + ".json"), safe


def _readable(path):
    with open(path, encoding="utf-8-sig") as f:
        return json.load(f)


def save_user_profile(name):
    if not vs:
        return {"ok": False, "error": "vendorstore 未加载"}
    path, safe = _user_path(name)
    if not safe:
        return {"ok": False, "error": "配置档名称不能为空"}
    allp = vs.read_all()
    cur = allp.get("effective_profile") or "Default"
    prof = next((p for p in allp.get("profiles", []) if p["name"] == cur), None)
    if prof is None:
        return {"ok": False, "error": "读不到厂商档位 %s" % cur}
    st = api_status()
    snap = {"name": safe, "saved_at": time.strftime("%Y-%m-%d %H:%M:%S"),
            "source_profile": cur,
            "playback": prof.get("playback") or {},
            "capture": prof.get("capture") or {},
            "apo": {"gain": st.get("gain"), "drc": st.get("drc"),
                    "eq": st.get("eq"), "bypass": st.get("bypass")}}
    os.makedirs(USER_DIR, exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(json.dumps(snap, ensure_ascii=False, indent=2) + "\n")
    os.replace(tmp, path)
    return {"ok": True, "name": safe, "path": path,
            "playback_keys": len(snap["playback"]), "capture_keys": len(snap["capture"])}


def list_user_profiles():
    out = []
    if os.path.isdir(USER_DIR):
        for p in sorted(glob.glob(os.path.join(USER_DIR, "*.json"))):
            try:
                d = _readable(p)
            except Exception:
                continue
            out.append({"name": d.get("name") or os.path.basename(p)[:-5],
                        "saved_at": d.get("saved_at", ""),
                        "source_profile": d.get("source_profile", ""),
                        "playback_keys": len(d.get("playback") or {}),
                        "capture_keys": len(d.get("capture") or {})})
    return out


def apply_user_profile(name, target=None):
    path, safe = _user_path(name)
    if not os.path.isfile(path):
        return {"ok": False, "error": "配置档不存在"}
    if not vs:
        return {"ok": False, "error": "vendorstore 未加载"}
    snap = _readable(path)
    pb = snap.get("playback") or {}
    cap = snap.get("capture") or {}
    steps = {}
    if pb:
        steps["playback"] = vs.set_props(pb, live_only=True, profile=target or None,
                                         tag="dh-userprofile", scope="playback")
    if cap:
        steps["capture"] = vs.set_props(cap, live_only=True, profile=target or None,
                                        tag="dh-userprofile", scope="capture")
    apo = snap.get("apo") or {}
    if apo.get("gain") is not None:
        ok, msg = apply_settings(lambda d: d.update(strength10=int(round(float(apo["gain"]) * 10))))
        steps["gain"] = {"ok": ok, "error": msg}
    if apo.get("drc"):
        ok, out, err = cli("drc", 1 if apo["drc"].get("enabled") else 0, int(apo["drc"].get("mode") or 0))
        steps["drc"] = {"ok": ok, "error": "" if ok else (err or out)}
    if apo.get("eq") and apo["eq"].get("bands"):
        u = eq_unit()
        bands = [int(round(float(x) * u)) for x in apo["eq"]["bands"]][:10]
        ok, out, err = cli("eq", 1 if apo["eq"].get("enabled") else 0, *bands)
        steps["eq"] = {"ok": ok, "error": "" if ok else (err or out)}
    vendor_ok = any(v.get("ok") for k, v in steps.items() if k in ("playback", "capture"))
    return {"ok": bool(vendor_ok), "name": safe, "target": target or "", "steps": steps,
            "error": "" if vendor_ok else "厂商存储写入失败"}


def import_user_profile(name, data, apply_now=False):
    if not isinstance(data, dict):
        return {"ok": False, "error": "data 必须是 JSON 对象"}
    path, safe = _user_path(name or data.get("name") or "")
    if not safe:
        return {"ok": False, "error": "配置档名称不能为空"}
    snap = {"name": safe, "saved_at": time.strftime("%Y-%m-%d %H:%M:%S"),
            "source_profile": str(data.get("source_profile") or "import"),
            "playback": data.get("playback") or {}, "capture": data.get("capture") or {},
            "apo": data.get("apo") or {}}
    os.makedirs(USER_DIR, exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(json.dumps(snap, ensure_ascii=False, indent=2) + "\n")
    res = {"ok": True, "name": safe, "path": path}
    if apply_now:
        res["apply"] = apply_user_profile(safe)
    return res


# ---------- 串联游戏自动切换（本应用侧调度，不写 AutoSwitches.json） ----------
AUTO_CFG = os.path.join(WRITE_DIR, "autoswitch.json")
_auto_lock = threading.Lock()


def load_autoswitch():
    try:
        cfg = _readable(AUTO_CFG)
    except Exception:
        cfg = {}
    cfg.setdefault("enabled", False)
    cfg.setdefault("rules", [])
    return cfg


def save_autoswitch(cfg):
    os.makedirs(os.path.dirname(AUTO_CFG), exist_ok=True)
    tmp = AUTO_CFG + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(json.dumps(cfg, ensure_ascii=False, indent=2) + "\n")
    os.replace(tmp, AUTO_CFG)
    return cfg


def foreground_exe():
    try:
        import ctypes
        from ctypes import wintypes
        user32 = ctypes.WinDLL("user32", use_last_error=True)
        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        user32.GetForegroundWindow.restype = wintypes.HWND
        pid = wintypes.DWORD()
        user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
        user32.GetWindowThreadProcessId(user32.GetForegroundWindow(), ctypes.byref(pid))
        kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        kernel32.OpenProcess.restype = wintypes.HANDLE
        h = kernel32.OpenProcess(0x1000, False, pid.value)
        if not h:
            return ""
        try:
            buf = ctypes.create_unicode_buffer(1024)
            size = wintypes.DWORD(1024)
            kernel32.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD,
                                                            wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
            if kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
                return os.path.basename(buf.value)
        finally:
            kernel32.CloseHandle(h)
    except Exception:
        pass
    return ""


def autoswitch_loop():
    last = ""
    while True:
        try:
            cfg = load_autoswitch()
            exe = foreground_exe()
            if cfg.get("enabled") and exe and cfg.get("rules"):
                rule = next((r for r in cfg["rules"]
                             if str(r.get("exe", "")).lower() == exe.lower()), None)
                key = (exe + "|" + str(rule.get("preset", ""))) if rule else ""
                if rule and key != last:
                    res = apply_preset(str(rule.get("preset", "")))
                    with _auto_lock:
                        cfg["last"] = {"exe": exe, "preset": rule.get("preset"), "at": time.strftime("%H:%M:%S"),
                                       "ok": bool(res.get("ok")), "error": res.get("error", "")}
                        try:
                            save_autoswitch(cfg)
                        except Exception:
                            pass
                    last = key
                elif not rule:
                    last = ""
        except Exception:
            pass
        time.sleep(3)


def start_autoswitch():
    threading.Thread(target=autoswitch_loop, daemon=True, name="dh-autoswitch").start()


# ---------- 固件（只读检测 / 文件元数据校验；刷写仍由官方 HUB 完成） ----------
FW_FIELDS = ("ProjectID", "ModelName", "FirmwareVersion", "FirmwareType")


def hub_exe():
    for p in (r"D:\DAILING HUB\dailing_hub.exe",
              os.path.join(PF, "DAILING HUB", "dailing_hub.exe"),
              os.path.join(PF, "DaiLing HUB", "dailing_hub.exe")):
        if os.path.isfile(p):
            return p
    return ""


def api_firmware():
    drv = api_driver()
    latest = drv.get("latest") or {}
    return {"hub": hub_exe(), "hub_found": bool(hub_exe()),
            "latest": {"name": latest.get("driverName"), "version": latest.get("driverVersion"),
                       "date": latest.get("releaseDate"), "url": latest.get("downloadUrl")},
            "fields": list(FW_FIELDS), "battery": None, "battery_threshold": 50,
            "write_supported": False,
            "note": "只做检测、下载与文件校验。刷写走厂商 HID（CmFirmwareUpdateSDK / Bootloader），本应用不持有该协议。"}


def inspect_firmware(path):
    path = str(path or "")
    if not path or not os.path.isfile(path):
        return {"ok": False, "error": "文件不存在：%s" % path}
    size = os.path.getsize(path)
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    with open(path, "rb") as f:
        head = f.read(4 << 20)
    found = {}
    for enc in ("latin-1", "utf-16-le"):
        try:
            text = head.decode(enc, "ignore")
        except Exception:
            continue
        for k in FW_FIELDS:
            if k in found:
                continue
            m = re.search(k + r'["\']?\s*[:=]\s*["\']?([A-Za-z0-9._\-]{1,48})', text)
            if m:
                found[k] = m.group(1)
    return {"ok": True, "path": path, "name": os.path.basename(path), "size": size,
            "sha256": h.hexdigest(), "ext": os.path.splitext(path)[1].lower(),
            "metadata": found, "metadata_complete": len(found) == len(FW_FIELDS),
            "note": "元数据为文件内字符串启发式提取，仅用于核对；不执行任何刷写。"}


# ---------- Windows 端点控制 ----------
def api_endpoints():
    if not we:
        return {"ok": False, "error": "winendpoint 未加载（仅 Windows 可用）", "devices": []}
    return we.list_endpoints()


EQ_PRESET_FILE = os.path.join(WRITE_DIR, "eq_presets.json")


def _eq_store():
    try:
        d = _readable(EQ_PRESET_FILE)
        return d if isinstance(d, dict) else {}
    except Exception:
        return {}


def _eq_write(d):
    os.makedirs(os.path.dirname(EQ_PRESET_FILE), exist_ok=True)
    tmp = EQ_PRESET_FILE + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(json.dumps(d, ensure_ascii=False, indent=2) + "\n")
    os.replace(tmp, EQ_PRESET_FILE)


def list_eq_presets():
    out = []
    for name, v in _eq_store().items():
        if not isinstance(v, dict):
            continue
        out.append({"name": name, "bands": v.get("bands") or [0] * 10,
                    "enabled": bool(v.get("enabled")), "saved_at": v.get("saved_at", "")})
    out.sort(key=lambda x: x.get("saved_at", ""), reverse=True)
    return out


def save_eq_preset(name, bands, enabled):
    name = str(name or "").strip()[:32]
    if not name:
        return {"ok": False, "error": "预设名称不能为空"}
    vals = []
    for x in (bands or [])[:10]:
        try:
            vals.append(round(max(-6.0, min(6.0, float(x))), 1))
        except Exception:
            vals.append(0.0)
    while len(vals) < 10:
        vals.append(0.0)
    store = _eq_store()
    overwrite = name in store
    store[name] = {"bands": vals, "enabled": bool(enabled),
                   "saved_at": time.strftime("%Y-%m-%d %H:%M:%S")}
    _eq_write(store)
    return {"ok": True, "name": name, "bands": vals, "overwrite": overwrite,
            "count": len(store)}


def delete_eq_preset(name):
    name = str(name or "").strip()
    store = _eq_store()
    if name not in store:
        return {"ok": False, "error": "预设不存在"}
    store.pop(name)
    _eq_write(store)
    return {"ok": True, "name": name, "count": len(store)}


def apply_eq_preset(name):
    name = str(name or "").strip()
    v = _eq_store().get(name)
    if not isinstance(v, dict):
        return {"ok": False, "error": "预设不存在"}
    bands = [max(-6.0, min(6.0, float(x))) for x in (v.get("bands") or [0] * 10)][:10]
    while len(bands) < 10:
        bands.append(0.0)
    enabled = bool(v.get("enabled"))
    u = eq_unit()
    ok, out, err = cli("eq", 1 if enabled else 0, *[int(round(x * u)) for x in bands])
    synced = False
    if vs:
        vals = [max(-12, min(12, int(round(x)))) for x in bands]
        props = {"Equalizer10Bands": 1 if enabled else 0}
        props.update({"EqBnad%d" % (i + 1): val for i, val in enumerate(vals)})
        vr = vs.set_props(props, live_only=True, tag="dh-eqpreset", scope="playback")
        synced = bool(vr.get("ok"))
    return {"ok": bool(ok or synced), "name": name, "bands": bands, "enabled": enabled,
            "apo_ok": bool(ok), "vendor_synced": synced,
            "error": "" if (ok or synced) else (err or out or "写入失败（需要管理员权限）")}


def api_eqvendor():
    """原厂 EQ2Preset.json 的 12 组曲线（Index 0-11）。"""
    out = []
    for r in load_vendor("EQ2Preset.json"):
        out.append({"index": r.get("Index"), "gain": r.get("Gain") or [0] * 10,
                    "freq": r.get("Frequency") or [], "q": r.get("Quality Factor") or [],
                    "filter": r.get("Filter Type") or []})
    out.sort(key=lambda x: x["index"] if x["index"] is not None else 0)
    return {"ok": True, "presets": out}


def apply_vendor_eq(index):
    rows = api_eqvendor()["presets"]
    hit = next((x for x in rows if x["index"] == index), None)
    if not hit:
        return {"ok": False, "error": "原厂 EQ 序号不存在"}
    bands = [max(-12.0, min(12.0, float(v))) for v in hit["gain"]][:10]
    while len(bands) < 10:
        bands.append(0.0)
    enabled = any(abs(v) > 0.01 for v in bands)
    u = eq_unit()
    ok, out, err = cli("eq", 1 if enabled else 0, *[int(round(max(-6.0, min(6.0, v)) * u)) for v in bands])
    synced = False
    if vs:
        vals = [int(round(v)) for v in bands]
        props = {"Equalizer10Bands": 1 if any(vals) else 0}
        props.update({"EqBnad%d" % (i + 1): v for i, v in enumerate(vals)})
        vr = vs.set_props(props, live_only=True, tag="dh-eqvendor", scope="playback")
        synced = bool(vr.get("ok"))
    return {"ok": bool(ok or synced), "index": index, "bands": bands, "enabled": enabled,
            "apo_ok": bool(ok), "vendor_synced": synced,
            "error": "" if (ok or synced) else (err or out or "写入失败（需要管理员权限）")}


def usb_info():
    """从注册表读 USB 复合设备的 VID/PID/REV（bcdDevice）。"""
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Enum\USB") as k:
            for i in range(winreg.QueryInfoKey(k)[0]):
                name = winreg.EnumKey(k, i)
                if "VID_3654" not in name.upper():
                    continue
                with winreg.OpenKey(k, name) as sub:
                    for j in range(winreg.QueryInfoKey(sub)[0]):
                        inst = winreg.EnumKey(sub, j)
                        with winreg.OpenKey(sub, inst) as ik:
                            try:
                                hw = str(winreg.QueryValueEx(ik, "HardwareID")[0])
                            except Exception:
                                hw = ""
                            m = re.search(r"REV_([0-9A-Fa-f]{4})", hw)
                            return {"ok": True, "id": name, "instance": inst,
                                    "rev": m.group(1) if m else "",
                                    "firmware": ("%d.%02d" % (int(m.group(1), 16) >> 8, int(m.group(1), 16) & 0xFF)) if m else ""}
    except Exception as e:
        return {"ok": False, "error": str(e)}
    return {"ok": False, "error": "未找到 VID_3654 USB 设备"}


HUB_FEATURES = [
    {"id": "ai_eq", "name": "AI EQ", "status": "hub_only",
     "evidence": "app.so: ai_eq_state / ai_eq_bloc / EqUserConfigDto / eq_community",
     "note": "曲线推荐与社区配置由 HUB 的云端/模型提供；本应用已有 10 段 EQ + 原厂 12 组 + 自定义预设。"},
    {"id": "anc", "name": "ANC 模式段", "status": "hub_only",
     "evidence": "app.so: AncMode / AncModeSegment",
     "note": "走 HUB 自有 HID 报文，旧版 DAILING Audio Center 无此功能。"},
    {"id": "spatial", "name": "空间音频页", "status": "partial",
     "evidence": "app.so: spatialAudio / spatialRoomSize / spatial_page.dart",
     "note": "本应用用「7.1 虚拟音箱位移 + 头追开关 + 环境仿真」覆盖同等能力。"},
    {"id": "asr_tts", "name": "离线 ASR / TTS", "status": "hub_only",
     "evidence": "onnxruntime.dll + sherpa-onnx-c-api.dll；模型从阿里云 OSS ota_models 拉取",
     "note": "需要 HUB 的 onnx/sherpa 模型与推理管线。"},
    {"id": "dongle_ota", "name": "加密狗固件 OTA", "status": "hub_only",
     "evidence": "libdongle.dll: ota_update_client / ota_update_dongle / ota_update_dongle_single_post",
     "note": "需加密狗 HID 分块协议与官方固件包。"},
]


def api_hub():
    exe = hub_exe()
    info = {"ok": True, "exe": exe, "found": bool(exe), "features": HUB_FEATURES}
    if exe:
        try:
            info["size"] = os.path.getsize(exe)
            info["mtime"] = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(os.path.getmtime(exe)))
        except Exception:
            pass
    return info


def _eqlist_paths():
    root = getattr(vs, "ROOT", os.path.join(PROGRAMDATA, "SOMIC", "DAILING"))
    return (os.path.join(root, "EndpointListOrder.json"), os.path.join(root, "EndpointListShow.json"))


def api_endpointlist():
    order_p, show_p = _eqlist_paths()
    try:
        order = _readable(order_p)
    except Exception:
        order = {}
    try:
        show = _readable(show_p)
    except Exception:
        show = {}
    return {"ok": True, "order": order, "show": show,
            "files": {"order": order_p, "show": show_p}}


def save_endpointlist(order, show):
    order_p, show_p = _eqlist_paths()
    if not isinstance(order, dict) or not isinstance(show, dict):
        return {"ok": False, "error": "order/show 必须是对象"}
    if len(order) > 64 or len(show) > 64:
        return {"ok": False, "error": "条目过多"}
    stamp = time.strftime("%Y%m%d-%H%M%S")
    dst = os.path.join(getattr(vs, "BACKUP_DIR", os.path.join(APP_DIR, "data", "vendor_backup")),
                       "endpointlist-" + stamp)
    os.makedirs(dst, exist_ok=True)
    import shutil
    for p in (order_p, show_p):
        if os.path.isfile(p):
            shutil.copy2(p, os.path.join(dst, os.path.basename(p)))
    for p, obj in ((order_p, order), (show_p, show)):
        tmp = p + ".tmp"
        with open(tmp, "w", encoding="utf-8-sig") as f:
            f.write(json.dumps(obj, ensure_ascii=False, indent=2) + "\n")
        os.replace(tmp, p)
    return {"ok": True, "backup": dst, "order": order, "show": show}


I18N_FILE = os.path.join(APP_DIR, "data", "i18n.json") if not os.environ.get("DH_DATA_DIR") else os.path.join(WRITE_DIR, "i18n.json")
if not os.path.isfile(I18N_FILE):
    # 安装版把可写数据放在 %LOCALAPPDATA%，语言包仍随安装包走，缺文件时回落到安装目录。
    _fallback_i18n = os.path.join(APP_DIR, "data", "i18n.json")
    if os.path.isfile(_fallback_i18n):
        I18N_FILE = _fallback_i18n
I18N_STATE = os.path.join(WRITE_DIR, "i18n_state.json")
UI_STRINGS = {
    "ui.nav.overview": "概览", "ui.nav.enhance": "增强", "ui.nav.equalizer": "均衡器",
    "ui.nav.devices": "设备", "ui.nav.profiles": "配置档", "ui.nav.catalog": "参数库", "ui.nav.about": "关于",
    "ui.page.overview": "概览", "ui.page.enhance": "增强", "ui.page.equalizer": "均衡器",
    "ui.page.devices": "设备", "ui.page.profiles": "配置档", "ui.page.catalog": "参数库", "ui.page.about": "关于",
    "ui.btn.refresh": "刷新", "ui.btn.save": "保存", "ui.btn.apply": "应用", "ui.btn.delete": "删除",
    "ui.btn.reset": "全部归零", "ui.btn.enable": "启用", "ui.btn.disable": "禁用",
    "ui.btn.export": "导出", "ui.btn.import": "导入",
    "ui.status.error": "错误", "ui.hubnew.readOnly": "只读",
    "ui.drc.desc1": "模式 1：轻度压缩，保留动态，仅压低突发峰值。",
    "ui.drc.desc2": "模式 2：中度压缩，人声更靠前，枪声更短促。",
    "ui.drc.desc3": "模式 3：较强压缩，脚步与换弹更容易分辨。",
    "ui.drc.desc4": "模式 4：最强压缩，适合长时间对战，注意疲劳。",
    "ui.nav.hubnew": "HUB 新能力",
    "ui.hubnew.title": "HUB 新能力（本地迁移）",
    "ui.hubnew.desc": "只读 HID→端点映射、本地 5 步听感校准向导与离线 ASR 适配骨架；不运行官方 HUB、不写 HID、不上传云端。",
    "ui.hubnew.noCloudTitle": "全部本地运行，不上传云端",
    "ui.hubnew.hidTitle": "HID → CoreAudio 端点只读映射",
    "ui.hubnew.hidDesc": "GET /api/hid/endpoints · SetupAPI 枚举 + ContainerID / hidLoc / VID_PID 关联，只读、不写 HID。",
    "ui.hubnew.hidSummary": "匹配结果",
    "ui.hubnew.hidNote": "只读枚举与匹配；无 HID 写操作、无云端上传。",
    "ui.hubnew.hidListEmpty": "未发现 HID 端点。",
    "ui.hubnew.eqTitle": "本地 5 步听感校准向导",
    "ui.hubnew.eqDesc": "本地替代算法，非厂商 AI_EQ · GET/POST /api/eqwizard · 输出 10 段 [-6,+6] dB 建议值。",
    "ui.hubnew.localReplacement": "本地替代算法",
    "ui.hubnew.eqWarning": "本地替代算法，非厂商 AI_EQ。",
    "ui.hubnew.eqNoCloud": "不调用厂商云服务，不上传音频。",
    "ui.hubnew.eqIdle": "完成 5 步 A/B 选择后生成建议 EQ；可手动应用到 /api/eq。",
    "ui.hubnew.eqResult": "建议 EQ", "ui.hubnew.eqInRange": "在范围内",
    "ui.hubnew.asrTitle": "离线 ASR 适配骨架",
    "ui.hubnew.asrDesc": "GET /api/asr/status · 只读检查 HUB 缓存 ONNX 模型与公开 Sherpa-onnx C ABI 证据。",
    "ui.hubnew.asrModel": "缓存模型",
    "ui.hubnew.asrNote": "ready: false · 需显式 opt-in 且由用户提供公开 Sherpa 共享库；不复制厂商 DLL、不上传录音、无远端降级。",
    "ui.hubnew.notReady": "未就绪", "ui.hubnew.matches": "匹配", "ui.hubnew.missing": "缺失",
    "ui.hubnew.noMatches": "无匹配项", "ui.hubnew.abiEvidence": "ABI 证据", "ui.hubnew.navTitle": "HUB 新能力",
    "ui.status.connected": "已连接", "ui.state.active": "活动", "ui.state.default": "默认",
    "ui.state.muted": "已静音", "ui.state.unmuted": "未静音",
}


def i18n_data():
    try:
        return _readable(I18N_FILE) or {}
    except Exception:
        return {}


def i18n_lang():
    try:
        st = _readable(I18N_STATE) or {}
        lang = str(st.get("lang", "zh-CN"))
        if (lang in i18n_data().get("locales", [])) or lang == "zh-CN":
            return lang
    except Exception:
        pass
    return "zh-CN"


def api_i18n():
    d = i18n_data()
    locales = d.get("locales") or ["zh-CN"]
    lang = i18n_lang()
    strings = dict(UI_STRINGS)
    strings.update(d.get("strings", {}).get("zh-CN", {}))
    strings.update(d.get("strings", {}).get(lang, {}))
    strings.update(d.get("ui", {}).get("zh-CN", {}))
    strings.update(d.get("ui", {}).get(lang, {}))
    return {"ok": True, "lang": lang, "languages": locales,
            "displayNames": d.get("displayNames", {}), "strings": strings}


class Handler(BaseHTTPRequestHandler):
    server_version = "DHAudioCenter/0.1"
    # 桌面端健康检查按 HTTP/1.1 判定，这里显式声明；每个响应都带 Content-Length。
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        pass

    def _json(self, obj, code=200):
        body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        # Tauri WebView 的页面来源是 tauri.localhost，跨源访问 127.0.0.1:8737 需要放行。
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _static(self, path):
        if path in ("/", ""):
            path = "/index.html"
        fp = os.path.normpath(os.path.join(WEB_DIR, path.lstrip("/")))
        if not fp.startswith(WEB_DIR) or not os.path.isfile(fp):
            self.send_error(404)
            return
        ctype = ("text/html; charset=utf-8" if fp.endswith(".html") else
                 "application/javascript" if fp.endswith(".js") else
                 "text/css" if fp.endswith(".css") else "application/octet-stream")
        data = open(fp, "rb").read()
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def _body(self):
        n = int(self.headers.get("Content-Length") or 0)
        if not n:
            return {}
        try:
            return json.loads(self.rfile.read(n).decode("utf-8"))
        except Exception:
            return {}

    def do_OPTIONS(self):
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Methods", "GET,POST,OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Content-Type")
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self):
        u = urlparse(self.path)
        p = u.path
        if p == "/api/status":
            return self._json(api_status())
        if p == "/api/devices":
            return self._json(api_devices())
        if p == "/api/presets":
            return self._json(PRESETS)
        if p == "/api/driver":
            return self._json(api_driver())
        if p == "/api/catalog":
            return self._json(api_catalog())
        if p == "/api/vendor":
            return self._json(vs.read_all() if vs else {"available": False, "error": "vendorstore 未加载"})
        if p == "/api/modules":
            return self._json(api_modules())
        if p == "/api/led":
            return self._json(api_led())
        if p == "/api/endpoint":
            return self._json(api_endpoints())
        if p == "/api/endpoint/meter":
            if not we:
                return self._json({"ok": False, "error": "winendpoint 未加载"}, 500)
            from urllib.parse import parse_qs
            did = (parse_qs(u.query).get("id") or [""])[0]
            return self._json(we.meter(did))
        if p == "/api/endpoint/events":
            try:
                import endpoint_notify
                from urllib.parse import parse_qs
                q = parse_qs(u.query)
                return self._json(endpoint_notify.poll_events(
                    (q.get("since") or [0])[0], (q.get("wait") or [20])[0]))
            except Exception as e:
                return self._json({"ok": False, "error": str(e)}, 500)
        if p == "/api/session":
            if not we:
                return self._json({"ok": False, "error": "winendpoint 未加载"}, 500)
            return self._json({
                "ok": True,
                "sessions": [],
                "reason": "音频会话控制未启用（枚举 vtable 与本机 Windows 11 构建不一致）",
            })
        if p == "/api/hid/status":
            return self._json(hs.status() if hs else {
                "ok": False, "mode": "read-only", "method": "GET",
                "error": "hid_status 未加载", "feature": None, "errors": []
            })
        if p == "/api/hid/endpoints":
            return self._json(hem.map_endpoints() if hem else {
                "ok": False, "mode": "read-only", "error": "hid_endpoint_map 未加载", "matches": []
            })
        if p == "/api/hid/battery":
            # GET 只做能力探测（不写任何东西）；真正发查询帧走 POST。
            return self._json(hbat.probe() if hbat else {
                "ok": False, "mode": "probe (no write)", "error": "hid_battery 未加载"
            })
        if p == "/api/eqwizard":
            return self._json(ew.steps_metadata() if ew else {
                "ok": False, "error": "eq_wizard 未加载", "steps": []
            })
        if p == "/api/asr/status":
            return self._json(al.status() if al else {
                "ok": False, "ready": False, "error": "asr_local 未加载"
            })
        if p == "/api/firmware":
            return self._json(api_firmware())
        if p == "/api/userprofile":
            return self._json({"ok": True, "profiles": list_user_profiles(), "dir": USER_DIR})
        if p == "/api/userprofile/export":
            from urllib.parse import parse_qs
            name = (parse_qs(u.query).get("name") or [""])[0]
            path, safe = _user_path(name)
            if not os.path.isfile(path):
                return self._json({"ok": False, "error": "配置档不存在"}, 404)
            return self._json({"ok": True, "name": safe, "data": _readable(path)})
        if p == "/api/autoswitch":
            names = sorted(set(list(PRESETS.keys()) +
                               [x["name"] for x in api_catalog()["vendor_profiles"] if x.get("name")]))
            return self._json({"ok": True, "config": load_autoswitch(),
                               "foreground": foreground_exe(), "presets": names})
        if p == "/api/eqpreset":
            return self._json({"ok": True, "presets": list_eq_presets()})
        if p == "/api/eqvendor":
            return self._json(api_eqvendor())
        if p == "/api/hub":
            return self._json(api_hub())
        if p == "/api/endpointlist":
            return self._json(api_endpointlist())
        if p == "/api/deviceinfo":
            return self._json({"ok": True, "usb": usb_info(), "hub": hub_exe()})
        if p == "/api/i18n":
            return self._json(api_i18n())
        return self._static(p)

    def do_POST(self):
        if urlparse(self.path).path == "/api/hid/status":
            return self._json({"ok": False, "error": "method not allowed"}, 405)
        if urlparse(self.path).path == "/api/hid/battery":
            # 唯一会写 HID 的接口：COL02 rid=2 单帧 55 65 01 00 + 4 s 监听。
            if not hbat:
                return self._json({"ok": False, "error": "hid_battery 未加载"}, 500)
            r = hbat.query()
            return self._json(r, 200 if r.get("ok") else 202)
        if urlparse(self.path).path == "/api/eqwizard":
            if not ew:
                return self._json({"ok": False, "error": "eq_wizard 未加载"}, 500)
            b = self._body()
            r = ew.recommend(b.get("answers") or {}, gain=b.get("gain", 0.85))
            return self._json(r, 200 if r.get("ok") else 400)
        p = urlparse(self.path).path
        b = self._body()
        try:
            if p == "/api/gain":
                pct = max(0, min(200, float(b.get("percent", 100))))
                ok, msg = apply_settings(lambda d: d.update(strength10=int(round(pct * 10))))
            elif p == "/api/bypass":
                en = bool(b.get("enabled"))
                ok, msg = apply_settings(lambda d: d.update(bypass=en))
            elif p == "/api/drc":
                # 官方面板 SpectrumAudio-Panel.ps1：SelectedIndex 0..4 → CLI drc code 0..4，
                # 其中 code=1 是「默认曲线」，code=2..4 对应「模式 1..3」；
                # 实测 CLI 即使返回 error 5，settings bits 29..31 仍常成功写入并回读，
                # 因此以回读的 settings 为准判定是否生效，避免误报失败。
                enabled = bool(b.get("enabled"))
                mode = max(1, min(4, int(b.get("mode", 1))))
                code = (mode + 1) if enabled else 0
                ok, out, err = cli("drc", 1 if enabled else 0, code)
                st = get_status_raw() or {}
                applied = (int(st.get("settings", 0)) >> 29) & 7
                if applied == code:
                    ok, msg = True, ""
                else:
                    msg = (err or out) or ("DRC 写入未生效：回读 code=%d，期望=%d" % (applied, code))
            elif p == "/api/eq":
                bands = [max(-6, min(6, float(x))) for x in (b.get("bands") or [0] * 10)][:10]
                while len(bands) < 10:
                    bands.append(0.0)
                u = eq_unit()
                ok, out, err = cli("eq", 1 if b.get("enabled") else 0, *[int(round(x * u)) for x in bands])
                msg = "" if ok else (err or out)
            elif p == "/api/preset":
                r = apply_preset(str(b.get("name", "")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/vendor/prop":
                if not vs:
                    return self._json({"ok": False, "error": "vendorstore 未加载"}, 500)
                props = b.get("props") or {}
                r = vs.set_props(props, live_only=bool(b.get("live_only", True)),
                                 profile=b.get("profile") or None, tag="dh-api")
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/vendor/eq_sync":
                if not vs:
                    return self._json({"ok": False, "error": "vendorstore 未加载"}, 500)
                dest = b.get("to", "vendor")
                if dest == "vendor":
                    st = get_status_raw() or {}
                    raw = [float(x) for x in ((st.get("eq") or {}).get("bands") or [0] * 10)][:10]
                    u = eq_unit()
                    vals = apo_eq_to_vendor([x / u for x in raw])
                    props = {"Equalizer10Bands": 1 if any(vals) else 0}
                    props.update({"EqBnad%d" % (i + 1): v for i, v in enumerate(vals)})
                    r = vs.set_props(props, live_only=bool(b.get("live_only", True)),
                                     profile=b.get("profile") or None, tag="dh-eqsync",
                                     scope="playback")
                    r["eqbnad"] = vals
                    return self._json(r, 200 if r.get("ok") else 400)
                name = b.get("profile") or vs.active_profile() or "Default"
                prof = vs.profile_eq(name)
                if prof is None:
                    return self._json({"ok": False, "error": "未知档位 %s" % name}, 400)
                if not prof.get("equalizer10bands") and not any(prof["eqbnad"]):
                    return self._json({"ok": False, "error": "该档位 EQ 全为 0，无需写入", "profile": name}, 400)
                unit = eq_unit()  # 沿用 APO 当前刻度，避免单位错配
                _, raw = vendor_eq_to_apo(prof["eqbnad"], unit=unit)
                ok, out, err = cli("eq", 1, *raw)
                return self._json({"ok": ok, "error": "" if ok else (err or out or "写入失败（需要管理员权限）"),
                                   "profile": name, "eqbnad": prof["eqbnad"], "apo_raw": raw, "unit": unit})
            elif p == "/api/module":
                if not vs:
                    return self._json({"ok": False, "error": "vendorstore 未加载"}, 500)
                m = module_lookup(str(b.get("id", "")))
                if not m:
                    return self._json({"ok": False, "error": "未知模块"}, 400)
                values = b.get("values") or {}
                allowed = {c["key"] for c in m["controls"]}
                props = {}
                for k, v in values.items():
                    if k not in allowed:
                        continue
                    try:
                        props[k] = int(round(float(v)))
                    except Exception:
                        continue
                if not props:
                    return self._json({"ok": False, "error": "没有可写参数"}, 400)
                r = vs.set_props(props, live_only=bool(b.get("live_only", True)),
                                 profile=b.get("profile") or None, tag="dh-mod-" + m["id"],
                                 scope=m["scope"])
                r["module"] = m["id"]
                r["props"] = props
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/vendor/profile":
                if not vs:
                    return self._json({"ok": False, "error": "vendorstore 未加载"}, 500)
                r = vs.set_active_profile(str(b.get("name", "")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/endpoint/default":
                if not we:
                    return self._json({"ok": False, "error": "winendpoint 未加载"}, 500)
                r = we.set_default(str(b.get("id", "")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/endpoint/volume":
                if not we:
                    return self._json({"ok": False, "error": "winendpoint 未加载"}, 500)
                r = we.set_volume(str(b.get("id", "")),
                                  percent=b.get("percent"),
                                  mute=(None if b.get("mute") is None else bool(b.get("mute"))))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/endpoint/state":
                if not we:
                    return self._json({"ok": False, "error": "winendpoint 未加载"}, 500)
                r = we.set_enabled(str(b.get("id", "")), bool(b.get("enabled")),
                                   restart=bool(b.get("restart", False)))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/userprofile/save":
                r = save_user_profile(str(b.get("name", "")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/userprofile/apply":
                r = apply_user_profile(str(b.get("name", "")), b.get("profile") or None)
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/userprofile/delete":
                path, safe = _user_path(str(b.get("name", "")))
                if not os.path.isfile(path):
                    return self._json({"ok": False, "error": "配置档不存在"}, 404)
                os.remove(path)
                return self._json({"ok": True, "name": safe})
            elif p == "/api/userprofile/import":
                r = import_user_profile(str(b.get("name", "")), b.get("data") or {},
                                        apply_now=bool(b.get("apply")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/autoswitch":
                cfg = load_autoswitch()
                if "enabled" in b:
                    cfg["enabled"] = bool(b.get("enabled"))
                if isinstance(b.get("rules"), list):
                    clean = []
                    for r in b["rules"][:50]:
                        exe = os.path.basename(str(r.get("exe", "")).strip())
                        preset = str(r.get("preset", "")).strip()
                        if exe and preset:
                            clean.append({"exe": exe, "preset": preset})
                    cfg["rules"] = clean
                save_autoswitch(cfg)
                return self._json({"ok": True, "config": cfg})
            elif p == "/api/firmware/inspect":
                r = inspect_firmware(str(b.get("path", "")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/eqpreset/save":
                r = save_eq_preset(str(b.get("name", "")), b.get("bands"),
                                   bool(b.get("enabled", True)))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/eqpreset/delete":
                r = delete_eq_preset(str(b.get("name", "")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/eqpreset/apply":
                r = apply_eq_preset(str(b.get("name", "")))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/eqvendor/apply":
                try:
                    idx = int(b.get("index"))
                except Exception:
                    return self._json({"ok": False, "error": "index 必须是 0-11"}, 400)
                r = apply_vendor_eq(idx)
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/endpoint/balance":
                if not we:
                    return self._json({"ok": False, "error": "winendpoint 未加载"}, 500)
                r = we.set_balance(str(b.get("id", "")), float(b.get("balance", 0)))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/endpointlist":
                r = save_endpointlist(b.get("order"), b.get("show"))
                return self._json(r, 200 if r.get("ok") else 400)
            elif p == "/api/i18n/set":
                lang = str(b.get("lang", ""))
                locales = i18n_data().get("locales") or ["zh-CN"]
                if lang not in locales:
                    return self._json({"ok": False, "error": "不支持的语言 " + lang}, 400)
                tmp = I18N_STATE + ".tmp"
                with open(tmp, "w", encoding="utf-8") as f:
                    f.write(json.dumps({"lang": lang}, ensure_ascii=False) + "\n")
                os.replace(tmp, I18N_STATE)
                return self._json({"ok": True, "lang": lang})
            elif p == "/api/session":
                if not we:
                    return self._json({"ok": False, "error": "winendpoint 未加载"}, 500)
                try:
                    pid = int(b.get("pid"))
                except Exception:
                    return self._json({"ok": False, "error": "pid 必须是整数"}, 400)
                r = we.set_session(pid, str(b.get("endpoint_id", "")),
                                   percent=b.get("percent"),
                                   mute=(None if b.get("mute") is None else bool(b.get("mute"))))
                return self._json(r, 200 if r.get("ok") else 400)
            else:
                return self._json({"ok": False, "error": "not found"}, 404)
            return self._json({"ok": ok, "error": None if ok else msg, "status": api_status()})
        except Exception as e:
            return self._json({"ok": False, "error": str(e)}, 500)


def main():
    print(f"[dh] http://{HOST}:{PORT}  install={INSTALL_DIR}")
    start_autoswitch()
    try:
        import endpoint_notify
        endpoint_notify.start()
    except Exception:
        endpoint_notify = None
    try:
        srv = ThreadingHTTPServer((HOST, PORT), Handler)
        srv.daemon_threads = True
        srv.serve_forever()
    finally:
        if endpoint_notify is not None:
            endpoint_notify.stop()


if __name__ == "__main__":
    main()

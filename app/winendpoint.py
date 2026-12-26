# -*- coding: utf-8 -*-
"""Windows Core Audio 端点控制（纯 ctypes，无第三方依赖）。

能力：
  list()                 枚举全部渲染端点（含已禁用/未插入），带默认标记、音量、静音、状态
  set_default(device_id) 通过 IPolicyConfig 把端点设为 Console/Multimedia/Communications 默认
  set_volume(id, ...)    通过 IAudioEndpointVolume 写主音量 / 静音
  set_enabled(id, bool)  写 MMDevices 注册表 DeviceState（需管理员），可选重启音频服务

所有调用失败都返回 {"ok": False, "error": ...}，不抛异常到 HTTP 层。
"""
import ctypes
import os
import subprocess
import sys
from ctypes import wintypes

HRESULT = ctypes.c_long
REFIID = ctypes.POINTER


class GUID(ctypes.Structure):
    _fields_ = [("Data1", ctypes.c_ulong), ("Data2", ctypes.c_ushort),
                ("Data3", ctypes.c_ushort), ("Data4", ctypes.c_ubyte * 8)]

    def __init__(self, text=""):
        super().__init__()
        if text:
            if ole32.CLSIDFromString(text, ctypes.byref(self)) != 0:
                raise ValueError("bad guid %s" % text)


class PROPERTYKEY(ctypes.Structure):
    _fields_ = [("fmtid", GUID), ("pid", ctypes.c_ulong)]


class PROPVARIANT(ctypes.Structure):
    _fields_ = [("vt", ctypes.c_ushort), ("r1", ctypes.c_ushort), ("r2", ctypes.c_ushort),
                ("r3", ctypes.c_ushort), ("data", ctypes.c_byte * 16)]


ole32 = ctypes.WinDLL("ole32", use_last_error=True)
ole32.CoInitializeEx.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
ole32.CoInitializeEx.restype = HRESULT
ole32.CoUninitialize.argtypes = []
ole32.CoUninitialize.restype = None
ole32.CoCreateInstance.argtypes = [ctypes.POINTER(GUID), ctypes.c_void_p, ctypes.c_ulong,
                                   ctypes.POINTER(GUID), ctypes.POINTER(ctypes.c_void_p)]
ole32.CoCreateInstance.restype = HRESULT
ole32.CLSIDFromString.argtypes = [wintypes.LPCWSTR, ctypes.POINTER(GUID)]
ole32.CLSIDFromString.restype = HRESULT
ole32.CoTaskMemFree.argtypes = [ctypes.c_void_p]
ole32.CoTaskMemFree.restype = None
ole32.PropVariantClear.argtypes = [ctypes.POINTER(PROPVARIANT)]
ole32.PropVariantClear.restype = HRESULT

CLSID_MMDeviceEnumerator = GUID("{BCDE0395-E52F-467C-8E3D-C4579291692E}")
IID_IMMDeviceEnumerator = GUID("{A95664D2-9614-4F35-A746-DE8DB63617E6}")
IID_IAudioEndpointVolume = GUID("{5CDF2C82-841E-4546-9722-0CF74078229A}")
CLSID_CPolicyConfigClient = GUID("{870AF99C-171D-4F9E-AF0D-E63DF40C2BC9}")
IID_IPolicyConfig = GUID("{F8679F50-850A-41CF-9C72-430F290290C8}")
PKEY_FriendlyName = PROPERTYKEY(GUID("{A45C254E-DF1C-4EFD-8020-67D146A850E0}"), 14)
PKEY_DeviceDesc = PROPERTYKEY(GUID("{A45C254E-DF1C-4EFD-8020-67D146A850E0}"), 2)

CLSCTX_INPROC_SERVER = 1
CLSCTX_ALL = 23
STGM_READ = 0
DEVICE_STATE = {1: "active", 2: "disabled", 4: "notpresent", 8: "unplugged"}
ROLE_NAMES = {0: "console", 1: "multimedia", 2: "communications"}


def _vt(ptr, index, restype, *argtypes):
    table = ctypes.cast(ptr, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p)))[0]
    proto = ctypes.WINFUNCTYPE(restype, ctypes.c_void_p, *argtypes)
    return proto(table[index])


def _release(ptr):
    if ptr:
        try:
            _vt(ptr, 2, ctypes.c_ulong)(ptr)
        except Exception:
            pass


class _Com:
    def __enter__(self):
        self.hr = ole32.CoInitializeEx(None, 2)  # COINIT_APARTMENTTHREADED
        return self

    def __exit__(self, *exc):
        if self.hr in (0, 1):
            ole32.CoUninitialize()
        return False


def _prop(pstore, key):
    pv = PROPVARIANT()
    hr = _vt(pstore, 5, HRESULT, ctypes.POINTER(PROPERTYKEY), ctypes.POINTER(PROPVARIANT))(
        pstore, ctypes.byref(key), ctypes.byref(pv))
    if hr != 0:
        return None
    try:
        if pv.vt == 31:  # VT_LPWSTR
            addr = ctypes.cast(ctypes.byref(pv, 8), ctypes.POINTER(ctypes.c_void_p)).contents.value
            return ctypes.cast(addr, ctypes.c_wchar_p).value if addr else None
        return None
    finally:
        ole32.PropVariantClear(ctypes.byref(pv))


def _device_id(dev):
    out = ctypes.c_wchar_p()
    hr = _vt(dev, 5, HRESULT, ctypes.POINTER(ctypes.c_wchar_p))(dev, ctypes.byref(out))
    if hr != 0 or not out.value:
        return ""
    value = out.value
    ole32.CoTaskMemFree(ctypes.cast(out, ctypes.c_void_p))
    return value


def _friendly(dev):
    store = ctypes.c_void_p()
    hr = _vt(dev, 4, HRESULT, ctypes.c_ulong, ctypes.POINTER(ctypes.c_void_p))(dev, STGM_READ, ctypes.byref(store))
    if hr != 0 or not store:
        return ""
    try:
        return _prop(store, PKEY_FriendlyName) or _prop(store, PKEY_DeviceDesc) or ""
    finally:
        _release(store)


def _state(dev):
    st = ctypes.c_ulong(0)
    hr = _vt(dev, 6, HRESULT, ctypes.POINTER(ctypes.c_ulong))(dev, ctypes.byref(st))
    return st.value if hr == 0 else 0


def _volume(dev):
    """返回 (volume 0..100, mute) 或 (None, None)。"""
    ptr = ctypes.c_void_p()
    hr = _vt(dev, 3, HRESULT, REFIID(GUID), ctypes.c_ulong, ctypes.c_void_p,
             ctypes.POINTER(ctypes.c_void_p))(dev, ctypes.byref(IID_IAudioEndpointVolume),
                                              CLSCTX_ALL, None, ctypes.byref(ptr))
    if hr != 0 or not ptr:
        return None, None
    try:
        level = ctypes.c_float(0.0)
        mute = ctypes.c_int(0)
        ok1 = _vt(ptr, 9, HRESULT, ctypes.POINTER(ctypes.c_float))(ptr, ctypes.byref(level)) == 0
        ok2 = _vt(ptr, 15, HRESULT, ctypes.POINTER(ctypes.c_int))(ptr, ctypes.byref(mute)) == 0
        return (round(level.value * 100.0, 1) if ok1 else None, bool(mute.value) if ok2 else None)
    finally:
        _release(ptr)


def _policy():
    ptr = ctypes.c_void_p()
    hr = ole32.CoCreateInstance(ctypes.byref(CLSID_CPolicyConfigClient), None, CLSCTX_INPROC_SERVER,
                                ctypes.byref(IID_IPolicyConfig), ctypes.byref(ptr))
    if hr != 0 or not ptr:
        return None, "CoCreateInstance(IPolicyConfig) 失败 0x%08X" % (hr & 0xFFFFFFFF)
    return ptr, ""


def list_endpoints():
    with _Com():
        en = ctypes.c_void_p()
        hr = ole32.CoCreateInstance(ctypes.byref(CLSID_MMDeviceEnumerator), None, CLSCTX_INPROC_SERVER,
                                    ctypes.byref(IID_IMMDeviceEnumerator), ctypes.byref(en))
        if hr != 0 or not en:
            return {"ok": False, "error": "MMDeviceEnumerator 创建失败 0x%08X" % (hr & 0xFFFFFFFF), "devices": []}
        try:
            default_ids = {}
            for role in (0, 1, 2):
                dev = ctypes.c_void_p()
                if _vt(en, 4, HRESULT, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_void_p))(
                        en, 0, role, ctypes.byref(dev)) == 0 and dev:
                    default_ids[role] = _device_id(dev)
                    _release(dev)
            coll = ctypes.c_void_p()
            if _vt(en, 3, HRESULT, ctypes.c_int, ctypes.c_ulong, ctypes.POINTER(ctypes.c_void_p))(
                    en, 0, 0xF, ctypes.byref(coll)) != 0 or not coll:
                return {"ok": False, "error": "EnumAudioEndpoints 失败", "devices": []}
            try:
                count = ctypes.c_uint(0)
                _vt(coll, 3, HRESULT, ctypes.POINTER(ctypes.c_uint))(coll, ctypes.byref(count))
                out = []
                for i in range(count.value):
                    dev = ctypes.c_void_p()
                    if _vt(coll, 4, HRESULT, ctypes.c_uint, ctypes.POINTER(ctypes.c_void_p))(
                            coll, i, ctypes.byref(dev)) != 0 or not dev:
                        continue
                    try:
                        did = _device_id(dev)
                        vol, mute = _volume(dev)
                        state = _state(dev)
                        out.append({"id": did, "name": _friendly(dev),
                                    "state": DEVICE_STATE.get(state, str(state)),
                                    "is_default": did in default_ids.values(),
                                    "default_roles": [ROLE_NAMES[r] for r, v in default_ids.items() if v == did],
                                    "volume": vol, "mute": mute})
                    finally:
                        _release(dev)
                return {"ok": True, "devices": out}
            finally:
                _release(coll)
        finally:
            _release(en)


def set_default(device_id):
    if not device_id:
        return {"ok": False, "error": "缺少 device id"}
    with _Com():
        ptr, err = _policy()
        if not ptr:
            return {"ok": False, "error": err}
        try:
            roles = []
            for role in (0, 1, 2):
                hr = _vt(ptr, 10, HRESULT, ctypes.c_wchar_p, ctypes.c_int)(ptr, device_id, role)
                roles.append({"role": ROLE_NAMES[role], "hr": hr & 0xFFFFFFFF, "ok": hr >= 0})
            ok = all(r["ok"] for r in roles)
            return {"ok": ok, "roles": roles,
                    "error": "" if ok else "SetDefaultEndpoint 失败（角色 " + ", ".join(
                        r["role"] for r in roles if not r["ok"]) + "）"}
        finally:
            _release(ptr)


def set_volume(device_id, percent=None, mute=None):
    with _Com():
        en = ctypes.c_void_p()
        hr = ole32.CoCreateInstance(ctypes.byref(CLSID_MMDeviceEnumerator), None, CLSCTX_INPROC_SERVER,
                                    ctypes.byref(IID_IMMDeviceEnumerator), ctypes.byref(en))
        if hr != 0 or not en:
            return {"ok": False, "error": "MMDeviceEnumerator 创建失败"}
        try:
            dev = ctypes.c_void_p()
            if _vt(en, 5, HRESULT, ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_void_p))(
                    en, device_id, ctypes.byref(dev)) != 0 or not dev:
                return {"ok": False, "error": "找不到端点"}
            try:
                vp = ctypes.c_void_p()
                if _vt(dev, 3, HRESULT, REFIID(GUID), ctypes.c_ulong, ctypes.c_void_p,
                       ctypes.POINTER(ctypes.c_void_p))(dev, ctypes.byref(IID_IAudioEndpointVolume),
                                                        CLSCTX_ALL, None, ctypes.byref(vp)) != 0 or not vp:
                    return {"ok": False, "error": "IAudioEndpointVolume 不可用"}
                try:
                    if percent is not None:
                        pct = max(0.0, min(100.0, float(percent)))
                        if _vt(vp, 7, HRESULT, ctypes.c_float, ctypes.c_void_p)(
                                vp, ctypes.c_float(pct / 100.0), None) < 0:
                            return {"ok": False, "error": "SetMasterVolumeLevelScalar 失败"}
                    if mute is not None:
                        if _vt(vp, 14, HRESULT, ctypes.c_int, ctypes.c_void_p)(
                                vp, 1 if mute else 0, None) < 0:
                            return {"ok": False, "error": "SetMute 失败"}
                    return {"ok": True}
                finally:
                    _release(vp)
            finally:
                _release(dev)
        finally:
            _release(en)


def _is_admin():
    try:
        return ctypes.windll.shell32.IsUserAnAdmin() != 0
    except Exception:
        return False


def _render_key(device_id):
    # {0.0.0.00000000}.{guid} -> {guid}
    if "." in device_id:
        return device_id.rsplit(".", 1)[-1]
    return device_id


def set_enabled(device_id, enabled, restart=True):
    if not _is_admin():
        return {"ok": False, "error": "写 DeviceState 需要管理员权限（run-as-admin.bat）"}
    import winreg
    guid = _render_key(device_id)
    path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\%s" % guid
    value = 1 if enabled else 0x10000001
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, path, 0, winreg.KEY_SET_VALUE) as k:
            winreg.SetValueEx(k, "DeviceState", 0, winreg.REG_DWORD, value)
    except Exception as e:
        return {"ok": False, "error": "写注册表失败：%s" % e, "key": path}
    restarted = False
    if restart:
        try:
            r = subprocess.run(["powershell", "-NoProfile", "-Command",
                                "Restart-Service AudioEndpointBuilder -Force -ErrorAction Stop; Restart-Service Audiosrv -Force -ErrorAction Stop"],
                               capture_output=True, timeout=40)
            restarted = r.returncode == 0
        except Exception:
            restarted = False
    return {"ok": True, "device_state": value, "restarted": restarted,
            "note": "已写入 DeviceState；音频服务重启%s" % ("成功" if restarted else "未完成，需手动重启 Audiosrv/AudioEndpointBuilder")}


if __name__ == "__main__":
    import json
    print(json.dumps(list_endpoints(), ensure_ascii=False, indent=1))

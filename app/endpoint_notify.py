# -*- coding: utf-8 -*-
"""Windows Core Audio 端点变更通知（轻量 COM 签名轮询，只读）。

原生 IMMNotificationClient ctypes vtable 回调在本机与 winendpoint 枚举并发时
触发访问冲突，因此改用 2 秒级轻量签名探测：只枚举端点 ID / 状态 / 默认设备，
不查询音量接口；变更时递增版本号并唤醒 GET /api/endpoint/events 长轮询。
"""
import ctypes
import threading
import time

try:
    import winendpoint as we
except Exception:
    we = None

HRESULT = ctypes.c_long
_enum_lock = threading.RLock()
_changed = threading.Condition(threading.Lock())
_version = 0
_pending = None
_watcher = None


def poll_events(since=0, wait=20.0):
    global _version, _pending
    try:
        since = int(since)
    except Exception:
        since = 0
    try:
        wait = max(1.0, min(25.0, float(wait)))
    except Exception:
        wait = 20.0
    deadline = time.time() + wait
    with _changed:
        while _version <= since:
            remaining = deadline - time.time()
            if remaining <= 0:
                break
            _changed.wait(timeout=min(0.25, remaining))
        if _version > since:
            return {"ok": True, "version": _version, "changed": True,
                    "event": _pending, "enabled": bool(_watcher and _watcher.enabled)}
        return {"ok": True, "version": _version, "changed": False,
                "enabled": bool(_watcher and _watcher.enabled)}


def _emit(kind, summary):
    global _version, _pending
    with _changed:
        _version += 1
        _pending = {"version": _version, "kind": kind, "summary": summary, "at": time.time()}
        _changed.notify_all()


def _signature():
    """轻量端点签名：仅设备 ID、状态、默认角色，不触碰音量/混音接口。"""
    if we is None:
        return None
    with _enum_lock:
        hr = we.ole32.CoInitializeEx(None, 2)
        if hr not in (0, 1):
            return None
        try:
            en = ctypes.c_void_p()
            hr = we.ole32.CoCreateInstance(ctypes.byref(we.CLSID_MMDeviceEnumerator), None,
                                           we.CLSCTX_INPROC_SERVER,
                                           ctypes.byref(we.IID_IMMDeviceEnumerator), ctypes.byref(en))
            if hr != 0 or not en:
                return None
            try:
                defaults = {}
                for role in (0, 1, 2):
                    dev = ctypes.c_void_p()
                    if we._vt(en, 4, HRESULT, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_void_p))(
                            en, 0, role, ctypes.byref(dev)) == 0 and dev:
                        defaults[role] = we._device_id(dev)
                        we._release(dev)
                coll = ctypes.c_void_p()
                if we._vt(en, 3, HRESULT, ctypes.c_int, ctypes.c_ulong, ctypes.POINTER(ctypes.c_void_p))(
                        en, 0, 0xF, ctypes.byref(coll)) != 0 or not coll:
                    return None
                try:
                    count = ctypes.c_uint(0)
                    we._vt(coll, 3, HRESULT, ctypes.POINTER(ctypes.c_uint))(coll, ctypes.byref(count))
                    items = []
                    for i in range(count.value):
                        dev = ctypes.c_void_p()
                        if we._vt(coll, 4, HRESULT, ctypes.c_uint, ctypes.POINTER(ctypes.c_void_p))(
                                coll, i, ctypes.byref(dev)) != 0 or not dev:
                            continue
                        try:
                            st = ctypes.c_ulong(0)
                            we._vt(dev, 6, HRESULT, ctypes.POINTER(ctypes.c_ulong))(dev, ctypes.byref(st))
                            items.append((we._device_id(dev), st.value))
                        finally:
                            we._release(dev)
                    return (tuple(sorted(defaults.items())), tuple(sorted(items)))
                finally:
                    we._release(coll)
            finally:
                we._release(en)
        finally:
            we.ole32.CoUninitialize()


class _Watcher:
    def __init__(self, interval=2.0):
        self.enabled = False
        self._interval = interval
        self._stop = threading.Event()
        self._thread = None
        self._last = None

    def start(self):
        if self._thread and self._thread.is_alive():
            return
        self._stop.clear()
        self.enabled = True
        self._last = _signature()
        self._thread = threading.Thread(target=self._run, name="dh-endpoint-watch", daemon=True)
        self._thread.start()

    def stop(self):
        self._stop.set()
        self.enabled = False
        if self._thread:
            self._thread.join(timeout=5)

    def _run(self):
        while not self._stop.wait(self._interval):
            try:
                sig = _signature()
            except Exception:
                continue
            if sig is None:
                continue
            prev = self._last
            self._last = sig
            if prev is None:
                continue
            if sig[0] != prev[0]:
                _emit("default", {"before": dict(prev[0]), "after": dict(sig[0])})
            elif sig[1] != prev[1]:
                before = dict(prev[1])
                after = dict(sig[1])
                changed = sorted(k for k in set(before) | set(after) if before.get(k) != after.get(k))
                _emit("state", {"devices": changed[:8], "count": len(changed)})


def start():
    global _watcher
    if we is None:
        return {"ok": False, "enabled": False, "error": "winendpoint 未加载"}
    if _watcher is None:
        _watcher = _Watcher()
    _watcher.start()
    return {"ok": _watcher.enabled, "enabled": _watcher.enabled, "mode": "signature-poll"}


def stop():
    global _watcher
    if _watcher:
        _watcher.stop()
        _watcher = None

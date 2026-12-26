#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Read-only Windows HID device instance -> CoreAudio endpoint mapping.

Migration of the Windows-side association idea observed in HUB's
``cs_protocol_plugin.dll`` (``getAudioEndpointByHidUnit``, ``hidLoc=``,
``VID_%04X&PID_%04X``, ``container.usb=``).  Pure stdlib/ctypes:

* enumerate HID device instance IDs via SetupAPI (DIGCF_PRESENT |
  DIGCF_DEVICEINTERFACE, no device handle opened);
* read ``ContainerID`` from the device registry properties;
* enumerate CoreAudio render endpoints via ``winendpoint.list_endpoints()``;
* correlate via the Windows MMDevices ``ContainerId`` / ``DeviceInterfacePath``
  registry values plus VID/PID, hidLoc and USB instance-token substring checks.

No HID writes, no vendor DLLs, no official HUB launch, no cloud calls.
"""

from __future__ import annotations

import ctypes
import json
import os
import re
import struct
import winreg
from ctypes import wintypes as wt

try:
    import winendpoint
except Exception:  # pragma: no cover - non-Windows / COM failure degrades gracefully
    winendpoint = None

GUID_HID_DEVICE_INTERFACE = "{4D1E55B2-F16F-11CF-88CB-001111000030}"
DIGCF_PRESENT = 0x00000002
DIGCF_DEVICEINTERFACE = 0x00000010
ERROR_NO_MORE_ITEMS = 259
ERROR_INSUFFICIENT_BUFFER = 122
KEY_READ = 0x00020019
SPDRP_HARDWAREID = 0x00000001
SPDRP_COMPATIBLEIDS = 0x00000002
SPDRP_DEVICE_INSTANCE_ID = 0x00000008

# HUB new-only USB composite target (also the read-only hid_status target).
TARGET_VID_PID = (0x3654, 0x4255)
VIDPID_RE = re.compile(r"VID_([0-9A-Fa-f]{4})&PID_([0-9A-Fa-f]{4})", re.I)
CONTAINER_RE = re.compile(r"\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}")

ULONG_PTR = ctypes.c_size_t


class GUID(ctypes.Structure):
    _fields_ = [("Data1", wt.DWORD), ("Data2", wt.WORD),
                ("Data3", wt.WORD), ("Data4", ctypes.c_ubyte * 8)]

    def __init__(self, text=""):
        super().__init__()
        if text:
            if ctypes.windll.ole32.CLSIDFromString(text, ctypes.byref(self)) != 0:
                raise ValueError("bad GUID: %s" % text)

    @property
    def text(self):
        return ("{%08X-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}" % (
            self.Data1, self.Data2, self.Data3, *self.Data4)).upper()


class SP_DEVICE_INTERFACE_DATA(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("InterfaceClassGuid", GUID),
                ("Flags", wt.DWORD), ("Reserved", ULONG_PTR)]


class SP_DEVINFO_DATA(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("ClassGuid", GUID),
                ("DevInst", wt.DWORD), ("Reserved", ULONG_PTR)]


class SP_DEVICE_INTERFACE_DETAIL_DATA_W(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("DevicePath", wt.WCHAR * 1)]


class PROPERTYKEY(ctypes.Structure):
    _fields_ = [("fmtid", GUID), ("pid", wt.DWORD)]


_setupapi = ctypes.WinDLL("setupapi", use_last_error=True)
_setupapi.SetupDiGetClassDevsW.argtypes = [ctypes.POINTER(GUID), wt.LPCWSTR,
                                           wt.HWND, wt.DWORD]
_setupapi.SetupDiGetClassDevsW.restype = wt.HANDLE
_setupapi.SetupDiEnumDeviceInterfaces.argtypes = [wt.HANDLE, ctypes.c_void_p,
                                                  ctypes.POINTER(GUID), wt.DWORD,
                                                  ctypes.POINTER(SP_DEVICE_INTERFACE_DATA)]
_setupapi.SetupDiEnumDeviceInterfaces.restype = wt.BOOL
_setupapi.SetupDiGetDeviceInterfaceDetailW.argtypes = [
    wt.HANDLE, ctypes.POINTER(SP_DEVICE_INTERFACE_DATA),
    ctypes.c_void_p, wt.DWORD,
    ctypes.POINTER(wt.DWORD), ctypes.POINTER(SP_DEVINFO_DATA)]
_setupapi.SetupDiGetDeviceInterfaceDetailW.restype = wt.BOOL
_setupapi.SetupDiGetDeviceRegistryPropertyW.argtypes = [
    wt.HANDLE, ctypes.POINTER(SP_DEVINFO_DATA), wt.DWORD, ctypes.POINTER(wt.DWORD),
    ctypes.c_ubyte * 4096, wt.DWORD, ctypes.POINTER(wt.DWORD)]
_setupapi.SetupDiGetDeviceRegistryPropertyW.restype = wt.BOOL
_setupapi.SetupDiGetDeviceInstanceIdW.argtypes = [
    wt.HANDLE, ctypes.POINTER(SP_DEVINFO_DATA), wt.LPWSTR, wt.DWORD, ctypes.POINTER(wt.DWORD)]
_setupapi.SetupDiGetDeviceInstanceIdW.restype = wt.BOOL
_setupapi.SetupDiGetDevicePropertyW.argtypes = [
    wt.HANDLE, ctypes.POINTER(SP_DEVINFO_DATA), ctypes.POINTER(PROPERTYKEY),
    ctypes.POINTER(wt.DWORD), ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD), wt.DWORD]
_setupapi.SetupDiGetDevicePropertyW.restype = wt.BOOL
_setupapi.SetupDiDestroyDeviceInfoList.argtypes = [wt.HANDLE]
_setupapi.SetupDiDestroyDeviceInfoList.restype = wt.BOOL

DEVPKEY_DEVICE_CONTAINER_ID = PROPERTYKEY(
    GUID("{A45C254E-DF1C-4EFD-8020-67D146A850E0}"), 29)
DEVPROP_TYPE_STRING = 0x00000012
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value

MM_PKEY_ContainerId = (winendpoint.PROPERTYKEY(winendpoint.GUID("{8C7ED206-3F8A-4827-B3AB-AE9E1FAEFC6B}"), 2)
                       if winendpoint else None)
MM_PKEY_EnumeratorName = (winendpoint.PROPERTYKEY(winendpoint.GUID("{B3F8FA53-0004-438E-9003-51A46E139BFC}"), 2)
                          if winendpoint else None)
MM_PKEY_FriendlyName = (winendpoint.PROPERTYKEY(winendpoint.GUID("{A45C254E-DF1C-4EFD-8020-67D146A850E0}"), 14)
                        if winendpoint else None)

DEVGUID = GUID(GUID_HID_DEVICE_INTERFACE)
MM_RENDER = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"
MM_CAPTURE = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture"
DEVICE_PROPERTIES = r"SYSTEM\CurrentControlSet\Control\DeviceContainers"


def _reg_str(key, names):
    for name in names:
        try:
            val, kind = winreg.QueryValueEx(key, name)
            if kind in (winreg.REG_SZ, winreg.REG_EXPAND_SZ) and val:
                return str(val)
            if kind == winreg.REG_BINARY and val:
                return val.decode("utf-16-le", "replace").rstrip("\x00")
        except OSError:
            continue
    return ""


def _container_of_devinst(devinst):
    """Read ContainerID from DeviceContainers/{instance}/Properties/{GUID}.

    Falls back to reading the ``ContainerID`` property from the devnode
    ``Properties`` subkey when SetupAPI/CM APIs do not expose it directly.
    """
    path = os.path.join(DEVICE_PROPERTIES, "%08X" % devinst)
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, path, 0, KEY_READ) as k:
            n = winreg.QueryInfoKey(k)[0]
            for i in range(n):
                sub = winreg.EnumKey(k, i)
                try:
                    with winreg.OpenKey(k, sub, 0, KEY_READ) as p:
                        val = _reg_str(p, ("", "ContainerID", "Value"))
                        if val:
                            m = CONTAINER_RE.search(val) or CONTAINER_RE.search(sub)
                            if m:
                                return m.group(0).upper()
                except OSError:
                    continue
    except OSError:
        pass
    return ""


def _container_of_setupapi(handle, devinfo):
    """Read DEVPKEY_Device_ContainerId directly from SetupAPI (read-only)."""
    size = wt.DWORD(0)
    ptype = wt.DWORD(0)
    _setupapi.SetupDiGetDevicePropertyW(
        handle, ctypes.byref(devinfo), ctypes.byref(DEVPKEY_DEVICE_CONTAINER_ID),
        ctypes.byref(ptype), None, 0, ctypes.byref(size), 0)
    if size.value <= 0:
        return ""
    buf = ctypes.create_string_buffer(size.value)
    if not _setupapi.SetupDiGetDevicePropertyW(
            handle, ctypes.byref(devinfo), ctypes.byref(DEVPKEY_DEVICE_CONTAINER_ID),
            ctypes.byref(ptype), buf, size.value, ctypes.byref(size), 0):
        return ""
    raw = buf.raw[:size.value]
    val = (raw.decode("utf-16-le", "replace").rstrip("\x00")
           if ptype.value == DEVPROP_TYPE_STRING else raw.decode("utf-8", "replace"))
    m = CONTAINER_RE.search(val)
    return m.group(0).upper() if m else ""


def _parse_vid_pid(text):
    m = VIDPID_RE.search(text or "")
    if not m:
        return None, None
    return int(m.group(1), 16), int(m.group(2), 16)


def _hid_instances():
    """Read-only SetupAPI enumeration; returns HID instance descriptors."""
    handle = _setupapi.SetupDiGetClassDevsW(ctypes.byref(DEVGUID), None, None,
                                            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE)
    if handle in (None, 0, INVALID_HANDLE_VALUE):
        return [], "SetupDiGetClassDevsW failed"
    out = []
    try:
        idx = 0
        while True:
            iface = SP_DEVICE_INTERFACE_DATA()
            iface.cbSize = ctypes.sizeof(iface)
            if not _setupapi.SetupDiEnumDeviceInterfaces(
                    handle, None, ctypes.byref(DEVGUID), idx, ctypes.byref(iface)):
                if ctypes.get_last_error() == ERROR_NO_MORE_ITEMS:
                    break
                idx += 1
                continue
            idx += 1
            needed = wt.DWORD(0)
            _setupapi.SetupDiGetDeviceInterfaceDetailW(
                handle, ctypes.byref(iface), None, 0, ctypes.byref(needed), None)
            if needed.value == 0:
                continue
            buf = ctypes.create_string_buffer(needed.value + 8)
            struct.pack_into("<I", buf, 0, 8 if ctypes.sizeof(ctypes.c_void_p) == 8 else 5)
            devinfo = SP_DEVINFO_DATA()
            devinfo.cbSize = ctypes.sizeof(devinfo)
            if not _setupapi.SetupDiGetDeviceInterfaceDetailW(
                    handle, ctypes.byref(iface), ctypes.addressof(buf), needed.value,
                    ctypes.byref(needed), ctypes.byref(devinfo)):
                continue
            path = ctypes.wstring_at(ctypes.addressof(buf) + 4)
            iid_buf = ctypes.create_unicode_buffer(512)
            iid_len = wt.DWORD(0)
            _setupapi.SetupDiGetDeviceInstanceIdW(
                handle, ctypes.byref(devinfo), iid_buf, 512, ctypes.byref(iid_len))
            instance_id = iid_buf.value
            clean_iid = re.sub(r"^HID\\", "", instance_id, flags=re.I)
            hwids = []
            for prop in (SPDRP_HARDWAREID, SPDRP_COMPATIBLEIDS):
                pbuf = (ctypes.c_ubyte * 4096)()
                pl = wt.DWORD(0)
                if _setupapi.SetupDiGetDeviceRegistryPropertyW(
                        handle, ctypes.byref(devinfo), prop, None, pbuf,
                        ctypes.sizeof(pbuf), ctypes.byref(pl)) and pl.value:
                    hwids.extend(bytes(pbuf[:pl.value]).decode("utf-16-le", "replace").split("\x00"))
            container = (_container_of_setupapi(handle, devinfo)
                         or _container_of_devinst(devinfo.DevInst))
            tokens = [t for t in re.split(r"[#\\&_]+", instance_id) if t]
            vid, pid = None, None
            if vid is None:
                # HardwareIDs use the canonical VID_%04X&PID_%04X instance format;
                # prefer them over the raw interface path.
                for h in hwids:
                    vid, pid = _parse_vid_pid(h)
                    if vid is not None:
                        break
            if vid is None:
                vid, pid = _parse_vid_pid(path)
            out.append({
                "interface_path": path,
                "instance_id": clean_iid or instance_id,
                "usb_instance_tail": tokens[-3] if len(tokens) >= 3 else "",
                "hardware_ids": [h for h in hwids if h],
                "vid": vid, "pid": pid,
                "container_id": container,
                "devinst": devinfo.DevInst,
            })
        return out, ""
    finally:
        _setupapi.SetupDiDestroyDeviceInfoList(handle)


def _mm_endpoint_meta():
    """Read-only CoreAudio IPropertyStore metadata (ContainerId / USB instance)."""
    meta = {}
    if winendpoint is None:
        return meta
    we = winendpoint
    try:
        with we._Com():
            en = ctypes.c_void_p()
            if we.ole32.CoCreateInstance(ctypes.byref(we.CLSID_MMDeviceEnumerator), None,
                                         we.CLSCTX_INPROC_SERVER,
                                         ctypes.byref(we.IID_IMMDeviceEnumerator),
                                         ctypes.byref(en)) != 0 or not en:
                return meta
            try:
                coll = ctypes.c_void_p()
                if we._vt(en, 3, we.HRESULT, ctypes.c_int, wt.DWORD,
                          ctypes.POINTER(ctypes.c_void_p))(en, 0, 0xF, ctypes.byref(coll)) != 0 or not coll:
                    return meta
                try:
                    count = wt.DWORD(0)
                    we._vt(coll, 3, we.HRESULT, ctypes.POINTER(wt.DWORD))(coll, ctypes.byref(count))
                    for i in range(count.value):
                        dev = ctypes.c_void_p()
                        if we._vt(coll, 4, we.HRESULT, wt.DWORD, ctypes.POINTER(ctypes.c_void_p))(
                                coll, i, ctypes.byref(dev)) != 0 or not dev:
                            continue
                        try:
                            eid = we._device_id(dev)
                            store = ctypes.c_void_p()
                            if we._vt(dev, 4, we.HRESULT, wt.DWORD, ctypes.POINTER(ctypes.c_void_p))(
                                    dev, we.STGM_READ, ctypes.byref(store)) != 0 or not store:
                                continue
                            try:
                                rec = {"container_id": "", "instance_path": "", "friendly": ""}
                                for key, field in ((MM_PKEY_ContainerId, "container_id"),
                                                   (MM_PKEY_EnumeratorName, "instance_path"),
                                                   (MM_PKEY_FriendlyName, "friendly")):
                                    pv = we.PROPVARIANT()
                                    hr = we._vt(store, 5, we.HRESULT, we.PROPERTYKEY,
                                                ctypes.POINTER(we.PROPVARIANT))(
                                        store, key, ctypes.byref(pv))
                                    if hr == 0 and pv.vt == 31:
                                        ptr = ctypes.cast(ctypes.byref(pv, 8),
                                                          ctypes.POINTER(ctypes.c_void_p)).contents.value
                                        val = ctypes.c_wchar_p(ptr).value if ptr else ""
                                        if field == "container_id":
                                            m = CONTAINER_RE.search(val or "")
                                            val = m.group(0).upper() if m else ""
                                        rec[field] = val or ""
                                    we.ole32.PropVariantClear(ctypes.byref(pv))
                                meta[eid.lower()] = rec
                            finally:
                                we._release(store)
                        finally:
                            we._release(dev)
                finally:
                    we._release(coll)
            finally:
                we._release(en)
    except Exception:
        pass
    return meta


def _match(hid, ep, mm):
    """Return (confidence, source, evidence) for one HID/ep pair; None if unmatched."""
    ep_id = ep.get("id") or ""
    guid = ep_id.lower()
    info = mm.get(guid, {})
    cid = (hid.get("container_id") or "").upper()
    ep_cid = (info.get("container_id") or "").upper()
    hid_path = (hid.get("interface_path") or "").lower()
    ep_path = (info.get("instance_path") or "").lower()
    inst = (hid.get("instance_id") or "").upper()
    usb_tail = (hid.get("usb_instance_tail") or "").upper()
    ev = {}

    if cid and ep_cid and cid == ep_cid:
        return "high", "ContainerID", {"container_id": cid, "endpoint_guid": guid,
                                        "registry_key": "MMDevices\\Audio\\Render\\%s\\Properties" % guid}

    # PKEY_Device_EnumeratorName holds "{1}.USB\VID_xxxx&PID_xxxx&MI_00\6&...".
    # The USB parent instance token (e.g. 6&FBB752&0) is shared across all
    # MI_xx composite functions of the same physical device.
    vp = ("vid_%04x&pid_%04x" % (hid["vid"] or 0, hid["pid"] or 0)) if hid["vid"] else ""
    if vp and ep_path and vp in ep_path:
        ev["vid_pid"] = "VID_%04X&PID_%04X" % (hid["vid"], hid["pid"])
        ev["endpoint_instance"] = ep_path
        # Compare the USB serial/instance segment after VID&PID&MI_xx (e.g.
        # HID ...#7&3681914B&0 vs USB ...\6&FBB752&0); same parent device has
        # distinct USB vs HID enumeration tokens, so only VID/PID is proven.
        return "medium", "VID/PID", ev
    if usb_tail and ep_path and usb_tail in ep_path.upper():
        ev["usb_instance"] = usb_tail
        return "medium", "USB instance", ev
    if hid_path and ep_path:
        hid_tail = re.sub(r"^\\\\\?\\", "", hid_path).split("#")[0].lower()
        ep_tail = re.sub(r"^\\\\\?\\", "", ep_path).split("#")[0].lower()
        if hid_tail and hid_tail == ep_tail:
            return "high", "hidLoc", {"hid_loc": hid_tail, "endpoint_guid": guid}

    ep_tokens = set(re.findall(r"[A-Z0-9_]+", (ep_path + " " + (ep.get("name") or "")).upper()))
    hid_tokens = [t for t in re.findall(r"[A-Z0-9_]+", inst) if len(t) >= 4]
    overlap = sorted(ep_tokens.intersection(hid_tokens))
    if overlap and vp and vp.upper() in ep_path.upper():
        ev["shared_tokens"] = overlap[:8]
        ev["vid_pid"] = "VID_%04X&PID_%04X" % (hid["vid"], hid["pid"])
        return "low", "instance-token", ev
    return None


def map_endpoints():
    """Return read-only HID -> CoreAudio endpoint matches with confidence/source."""
    result = {
        "ok": True,
        "mode": "read-only",
        "method": "SetupAPI enumeration + ContainerID / hidLoc / VID_%04X&PID_%04X correlation",
        "no_hid_write": True,
        "no_cloud_upload": True,
        "target": {"vid": TARGET_VID_PID[0], "pid": TARGET_VID_PID[1],
                   "hid_pattern": "VID_%04X&PID_%04X" % TARGET_VID_PID},
        "hid_count": 0,
        "endpoint_count": 0,
        "matches": [],
        "hid_devices": [],
        "warnings": [],
    }
    try:
        hid_list, err = _hid_instances()
    except Exception as e:
        return {**result, "ok": False, "error": "HID 枚举失败: %s" % e}
    if err:
        result["warnings"].append(err)
    result["hid_count"] = len(hid_list)
    result["hid_devices"] = [{
        "instance_id": h["instance_id"], "vid": h["vid"], "pid": h["pid"],
        "container_id": h["container_id"], "interface_path": h["interface_path"],
        "usb_instance_tail": h["usb_instance_tail"],
    } for h in hid_list]

    if winendpoint is None:
        result["ok"] = False
        result["warnings"].append("winendpoint 未加载")
        return result
    eps = winendpoint.list_endpoints()
    if not eps.get("ok"):
        return {**result, "ok": False, "error": eps.get("error") or "端点枚举失败"}
    devices = eps.get("devices") or []
    result["endpoint_count"] = len(devices)
    mm = _mm_endpoint_meta()
    for h in hid_list:
        for ep in devices:
            m = _match(h, ep, mm)
            if not m:
                continue
            confidence, source, evidence = m
            result["matches"].append({
                "confidence": confidence,
                "source": source,
                "evidence": evidence,
                "hid": {
                    "instance_id": h["instance_id"],
                    "vid": h["vid"], "pid": h["pid"],
                    "vid_pid": ("VID_%04X&PID_%04X" % (h["vid"], h["pid"])) if h["vid"] else "",
                    "hidLoc": h["interface_path"],
                    "container_id": h["container_id"],
                },
                "endpoint": {
                    "id": ep.get("id"), "name": ep.get("name"),
                    "state": ep.get("state"), "is_default": ep.get("is_default"),
                },
            })
    priority = {"high": 0, "medium": 1, "low": 2}
    result["matches"].sort(key=lambda x: (priority.get(x["confidence"], 3), x["source"]))
    return result


if __name__ == "__main__":
    print(json.dumps(map_endpoints(), ensure_ascii=False, indent=2))

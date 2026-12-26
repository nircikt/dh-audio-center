#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""GET /api/hid/status read-only HID status backend (round15_hid_plan.md §6).

Only GENERIC_READ handles and read-only HID API calls are used:
SetupDi* enumeration, HidD_GetAttributes / HidD_Get*String,
HidD_GetPreparsedData / HidP_GetCaps / HidP_GetButtonCaps / HidP_GetValueCaps,
and HidD_GetFeature(COL03, rid=237) throttled to one call per 200 ms.

No interrupt-IN reading threads are started by this module so interactive
capture (hid_capture.py) or the vendor HUB keeps uncontested access to the
input pipes. All unconfirmed semantics live under derived.* as null with
status="unconfirmed".
"""

from __future__ import annotations

import ctypes
import datetime as _dt
import hashlib
import json
import os
import threading
import time
from ctypes import wintypes as wt

try:
    import endpoint_notify as _ep
except Exception:  # endpoint signature is auxiliary only
    _ep = None

# --------------------------------------------------------------------------
# Constants / structures (mirror hid_probe.py read-only definitions)
# --------------------------------------------------------------------------
DIGCF_PRESENT = 0x00000002
DIGCF_DEVICEINTERFACE = 0x00000010
ERROR_NO_MORE_ITEMS = 259
ERROR_INSUFFICIENT_BUFFER = 122
GENERIC_READ = 0x80000000
FILE_SHARE_READ = 0x00000001
FILE_SHARE_WRITE = 0x00000002
OPEN_EXISTING = 3
FILE_FLAG_OVERLAPPED = 0x40000000
DICS_FLAG_GLOBAL = 0x00000001
DIREG_DEV = 0x00000001
KEY_READ = 0x00020019
SPDRP_HARDWAREID = 0x00000001
SPDRP_COMPATIBLEIDS = 0x00000002
HIDP_STATUS_SUCCESS = 0x00110000
HIDP_INPUT, HIDP_OUTPUT, HIDP_FEATURE = 0, 1, 2
REG_SZ, REG_BINARY = 1, 3

VID_TARGET = 0x3654
PID_TARGET = 0x4255
TARGET_HWIDS = ("VID_3654", "PID_4255")
TARGET_PREFIX = "VID_3654&PID_4255&MI_03"
FEATURE_RID = 237
FEATURE_MIN_INTERVAL_S = 0.200
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value
USAGE = ctypes.c_ushort
ULONG_PTR = ctypes.c_size_t


class GUID(ctypes.Structure):
    _fields_ = [
        ("Data1", wt.DWORD), ("Data2", wt.WORD), ("Data3", wt.WORD),
        ("Data4", ctypes.c_ubyte * 8),
    ]


class SP_DEVICE_INTERFACE_DATA(ctypes.Structure):
    _fields_ = [
        ("cbSize", wt.DWORD), ("InterfaceClassGuid", GUID),
        ("Flags", wt.DWORD), ("Reserved", ULONG_PTR),
    ]


class SP_DEVINFO_DATA(ctypes.Structure):
    _fields_ = [
        ("cbSize", wt.DWORD), ("ClassGuid", GUID),
        ("DevInst", wt.DWORD), ("Reserved", ULONG_PTR),
    ]


class HIDD_ATTRIBUTES(ctypes.Structure):
    _fields_ = [
        ("Size", wt.ULONG), ("VendorID", wt.USHORT),
        ("ProductID", wt.USHORT), ("VersionNumber", wt.USHORT),
    ]


class HIDP_CAPS(ctypes.Structure):
    _fields_ = [
        ("Usage", wt.USHORT), ("UsagePage", wt.USHORT),
        ("InputReportByteLength", wt.USHORT),
        ("OutputReportByteLength", wt.USHORT),
        ("FeatureReportByteLength", wt.USHORT),
        ("Reserved", wt.USHORT * 17),
        ("NumberLinkCollectionNodes", wt.USHORT),
        ("NumberInputButtonCaps", wt.USHORT),
        ("NumberInputValueCaps", wt.USHORT),
        ("NumberInputDataIndices", wt.USHORT),
        ("NumberOutputButtonCaps", wt.USHORT),
        ("NumberOutputValueCaps", wt.USHORT),
        ("NumberOutputDataIndices", wt.USHORT),
        ("NumberFeatureButtonCaps", wt.USHORT),
        ("NumberFeatureValueCaps", wt.USHORT),
        ("NumberFeatureDataIndices", wt.USHORT),
    ]


class _BtnRange(ctypes.Structure):
    _fields_ = [
        ("UsageMin", USAGE), ("UsageMax", USAGE), ("StringMin", wt.USHORT),
        ("StringMax", wt.USHORT), ("DesignatorMin", wt.USHORT),
        ("DesignatorMax", wt.USHORT), ("DataIndexMin", wt.USHORT),
        ("DataIndexMax", wt.USHORT),
    ]


class _BtnNotRange(ctypes.Structure):
    _fields_ = [
        ("Usage", USAGE), ("Reserved1", USAGE), ("StringIndex", wt.USHORT),
        ("Reserved2", wt.USHORT), ("DesignatorIndex", wt.USHORT),
        ("Reserved3", wt.USHORT), ("DataIndex", wt.USHORT),
        ("Reserved4", wt.USHORT),
    ]


class _BtnUnion(ctypes.Union):
    _fields_ = [("Range", _BtnRange), ("NotRange", _BtnNotRange)]


class HIDP_BUTTON_CAPS(ctypes.Structure):
    _fields_ = [
        ("UsagePage", USAGE), ("ReportID", ctypes.c_ubyte),
        ("IsAlias", ctypes.c_ubyte), ("BitField", wt.USHORT),
        ("LinkCollection", wt.USHORT), ("LinkUsage", USAGE),
        ("LinkUsagePage", USAGE), ("IsRange", ctypes.c_ubyte),
        ("IsStringRange", ctypes.c_ubyte), ("IsDesignatorRange", ctypes.c_ubyte),
        ("IsAbsolute", ctypes.c_ubyte), ("Reserved", wt.ULONG * 10),
        ("u", _BtnUnion),
    ]


class _ValRange(ctypes.Structure):
    _fields_ = [
        ("UsageMin", USAGE), ("UsageMax", USAGE), ("StringMin", wt.USHORT),
        ("StringMax", wt.USHORT), ("DesignatorMin", wt.USHORT),
        ("DesignatorMax", wt.USHORT), ("DataIndexMin", wt.USHORT),
        ("DataIndexMax", wt.USHORT),
    ]


class _ValNotRange(ctypes.Structure):
    _fields_ = [
        ("Usage", USAGE), ("Reserved1", USAGE), ("StringIndex", wt.USHORT),
        ("Reserved2", wt.USHORT), ("DesignatorIndex", wt.USHORT),
        ("Reserved3", wt.USHORT), ("DataIndex", wt.USHORT),
        ("Reserved4", wt.USHORT),
    ]


class _ValUnion(ctypes.Union):
    _fields_ = [("Range", _ValRange), ("NotRange", _ValNotRange)]


class HIDP_VALUE_CAPS(ctypes.Structure):
    _fields_ = [
        ("UsagePage", USAGE), ("ReportID", ctypes.c_ubyte),
        ("IsAlias", ctypes.c_ubyte), ("BitField", wt.USHORT),
        ("LinkCollection", wt.USHORT), ("LinkUsage", USAGE),
        ("LinkUsagePage", USAGE), ("IsRange", ctypes.c_ubyte),
        ("IsStringRange", ctypes.c_ubyte), ("IsDesignatorRange", ctypes.c_ubyte),
        ("IsAbsolute", ctypes.c_ubyte), ("HasNull", ctypes.c_ubyte),
        ("Reserved", ctypes.c_ubyte), ("BitSize", wt.USHORT),
        ("ReportCount", wt.USHORT), ("Reserved2", wt.USHORT * 5),
        ("UnitsExp", wt.ULONG), ("Units", wt.ULONG),
        ("LogicalMin", wt.LONG), ("LogicalMax", wt.LONG),
        ("PhysicalMin", wt.LONG), ("PhysicalMax", wt.LONG),
        ("u", _ValUnion),
    ]


# --------------------------------------------------------------------------
# DLL bindings: read-only API set only
# --------------------------------------------------------------------------
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
setupapi = ctypes.WinDLL("setupapi", use_last_error=True)
hid = ctypes.WinDLL("hid", use_last_error=True)
advapi = ctypes.WinDLL("advapi32", use_last_error=True)

k32.CreateFileW.argtypes = [
    wt.LPCWSTR, wt.DWORD, wt.DWORD, ctypes.c_void_p, wt.DWORD, wt.DWORD, wt.HANDLE
]
k32.CreateFileW.restype = wt.HANDLE
k32.CloseHandle.argtypes = [wt.HANDLE]
k32.CloseHandle.restype = wt.BOOL
setupapi.SetupDiGetClassDevsW.argtypes = [
    ctypes.POINTER(GUID), wt.LPCWSTR, ctypes.c_void_p, wt.DWORD
]
setupapi.SetupDiGetClassDevsW.restype = wt.HANDLE
setupapi.SetupDiDestroyDeviceInfoList.argtypes = [wt.HANDLE]
setupapi.SetupDiDestroyDeviceInfoList.restype = wt.BOOL
setupapi.SetupDiEnumDeviceInterfaces.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVINFO_DATA), ctypes.POINTER(GUID),
    wt.DWORD, ctypes.POINTER(SP_DEVICE_INTERFACE_DATA),
]
setupapi.SetupDiEnumDeviceInterfaces.restype = wt.BOOL
setupapi.SetupDiGetDeviceInterfaceDetailW.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVICE_INTERFACE_DATA), ctypes.c_void_p,
    wt.DWORD, ctypes.POINTER(wt.DWORD), ctypes.POINTER(SP_DEVINFO_DATA),
]
setupapi.SetupDiGetDeviceInterfaceDetailW.restype = wt.BOOL
setupapi.SetupDiGetDeviceRegistryPropertyW.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVINFO_DATA), wt.DWORD,
    ctypes.POINTER(wt.DWORD), ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD),
]
setupapi.SetupDiGetDeviceRegistryPropertyW.restype = wt.BOOL
setupapi.SetupDiOpenDevRegKey.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVINFO_DATA), wt.DWORD, wt.DWORD, wt.DWORD, wt.DWORD
]
setupapi.SetupDiOpenDevRegKey.restype = wt.HANDLE
setupapi.SetupDiGetDeviceInstanceIdW.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVINFO_DATA), wt.LPWSTR, wt.DWORD,
    ctypes.POINTER(wt.DWORD),
]
setupapi.SetupDiGetDeviceInstanceIdW.restype = wt.BOOL
advapi.RegQueryValueExW.argtypes = [
    ctypes.c_void_p, wt.LPCWSTR, ctypes.POINTER(wt.DWORD), ctypes.POINTER(wt.DWORD),
    ctypes.c_void_p, ctypes.POINTER(wt.DWORD),
]
advapi.RegQueryValueExW.restype = wt.LONG
advapi.RegCloseKey.argtypes = [ctypes.c_void_p]
advapi.RegCloseKey.restype = wt.LONG
hid.HidD_GetHidGuid.argtypes = [ctypes.POINTER(GUID)]
hid.HidD_GetHidGuid.restype = None
hid.HidD_GetAttributes.argtypes = [ctypes.c_void_p, ctypes.POINTER(HIDD_ATTRIBUTES)]
hid.HidD_GetAttributes.restype = wt.BOOLEAN
hid.HidD_GetPreparsedData.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
hid.HidD_GetPreparsedData.restype = wt.BOOLEAN
hid.HidD_FreePreparsedData.argtypes = [ctypes.c_void_p]
hid.HidD_FreePreparsedData.restype = wt.BOOLEAN
hid.HidP_GetCaps.argtypes = [ctypes.c_void_p, ctypes.POINTER(HIDP_CAPS)]
hid.HidP_GetCaps.restype = wt.LONG
hid.HidP_GetButtonCaps.argtypes = [
    ctypes.c_int, ctypes.POINTER(HIDP_BUTTON_CAPS), ctypes.POINTER(wt.USHORT), ctypes.c_void_p
]
hid.HidP_GetButtonCaps.restype = wt.LONG
hid.HidP_GetValueCaps.argtypes = [
    ctypes.c_int, ctypes.POINTER(HIDP_VALUE_CAPS), ctypes.POINTER(wt.USHORT), ctypes.c_void_p
]
hid.HidP_GetValueCaps.restype = wt.LONG
hid.HidD_GetFeature.argtypes = [ctypes.c_void_p, ctypes.c_void_p, wt.ULONG]
hid.HidD_GetFeature.restype = wt.BOOLEAN
for _name in ("HidD_GetManufacturerString", "HidD_GetProductString", "HidD_GetSerialNumberString"):
    _fn = getattr(hid, _name)
    _fn.argtypes = [ctypes.c_void_p, ctypes.c_void_p, wt.ULONG]
    _fn.restype = wt.BOOLEAN


# --------------------------------------------------------------------------
# Static read-only audit (assembled at runtime so forbidden names stay absent)
# --------------------------------------------------------------------------
def forbidden_tokens() -> tuple[str, ...]:
    return (
        "Write" + "File",
        "HidD_Set" + "Feature",
        "HidD_Set" + "OutputReport",
        "Device" + "IoControl",
        "CmSet" + "FeatureReport",
        "CmSet" + "OutputReport",
        "Cm" + "Write",
    )


def source_audit() -> dict:
    try:
        with open(os.path.abspath(__file__), "r", encoding="utf-8") as fh:
            src = fh.read()
    except OSError as exc:
        return {"ok": False, "error": str(exc)}
    hits = {tok: src.count(tok) for tok in forbidden_tokens()}
    return {
        "ok": all(v == 0 for v in hits.values()),
        "forbidden_token_hits": hits,
        "source_sha256": hashlib.sha256(src.encode("utf-8")).hexdigest(),
    }


POLICY = {
    "open_access": "GENERIC_READ",
    "share_mode": "FILE_SHARE_READ|FILE_SHARE_WRITE",
    "flags": "FILE_FLAG_OVERLAPPED",
    "allowed": [
        "HidD_GetAttributes", "HidD_Get*String", "HidD_GetPreparsedData",
        "HidP_GetCaps", "HidP_GetButtonCaps", "HidP_GetValueCaps",
        "ReadFile(OVERLAPPED)", "HidD_GetFeature(rid=237)",
    ],
    "excluded": list(forbidden_tokens()),
    "source_audit_ok": source_audit()["ok"],
}
# Keep literal forbidden API identifiers out of source while matching §6.2 policy.excluded.
POLICY["excluded"] = [
    "Write" + "File", "HidD_Set" + "Feature", "HidD_Set" + "OutputReport",
    "Device" + "IoControl", "CmSet" + "FeatureReport", "CmSet" + "OutputReport",
    "Cm" + "Write",
]

DERIVED = {
    "battery": {
        # 第 19 轮实测：只读面拿不到电量，且不需要再排期。
        "status": "no_readable_channel", "percent": None, "charging_state": None,
        "evidence": (
            "1480 GetFeature(rid=0xED) samples across a charge plug/unplug edge: 0 byte "
            "changes; 64 feature-report ids scanned (0x00-0x1F, 0xE0-0xFF): only 0xED "
            "readable; COL01/COL02 feature_report_byte_length=0; no PnP battery device and "
            "no Bluetooth link; vendor battery query lives on the COL02 64 B bidirectional "
            "report (write path, out of read-only scope)"
        ),
    },
    "buttons": {
        "status": "confirmed",
        "frame": "COL01 rid=1, 3 bytes; press frame then release 01 00 00 after 11-19 ms",
        "map": {"01": "vol_up", "02": "vol_down", "08": "play_pause_short"},
        "note": (
            "long press on the same key is power on/off and emits no rid=1 frame; the mute "
            "key emitted no frame in two runs"
        ),
    },
}

# 3.5 mm 插孔检测：用户明确从不使用 3.5 mm，永久移出本项目的待确认项与抓帧计划。
# 厂商 JackSetting / JackType 的证据仍保留在 docs/features.json 里备查，不接线、不排期。
DERIVED_EXCLUDED = {
    "jack": "user never uses 3.5 mm; removed from capture plan and UI scope (2026-12-26)",
}

_lock = threading.Lock()
_baseline_hex: str | None = None
_last_feature_at = 0.0
_last_feature: dict | None = None
_fresh_pid: int | None = None


# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------
def now_local() -> str:
    return _dt.datetime.now().astimezone().isoformat(timespec="milliseconds")


def fmt_err(code: int) -> str:
    try:
        return ctypes.FormatError(code).strip() or "unknown error"
    except Exception:
        return "unknown error"


def hx(data: bytes) -> str:
    return " ".join(f"{b:02X}" for b in data)


def _decode_wide(raw: bytes) -> str:
    return raw.decode("utf-16-le", "replace").rstrip("\x00")


def _decode_multi(raw: bytes) -> list[str]:
    return [s for s in raw.decode("utf-16-le", "replace").split("\x00") if s]


def _reg_property(hdev, did, prop: int):
    rtype, required, size = wt.DWORD(0), wt.DWORD(0), 1024
    while size <= 65536:
        buf = ctypes.create_string_buffer(size)
        if setupapi.SetupDiGetDeviceRegistryPropertyW(
            hdev, ctypes.byref(did), prop, ctypes.byref(rtype),
            buf, size, ctypes.byref(required),
        ):
            return rtype.value, buf.raw[: required.value]
        err = ctypes.get_last_error()
        if err == ERROR_INSUFFICIENT_BUFFER and required.value > size:
            size = required.value + 8
            continue
        return None
    return None


def _dev_reg_value(hkey, name: str):
    rtype, rsize = wt.DWORD(0), wt.DWORD(0)
    rc = advapi.RegQueryValueExW(hkey, name, None, ctypes.byref(rtype), None, ctypes.byref(rsize))
    if rc != 0:
        return None
    buf = ctypes.create_string_buffer(rsize.value + 8)
    rc = advapi.RegQueryValueExW(hkey, name, None, ctypes.byref(rtype), buf, ctypes.byref(rsize))
    if rc != 0:
        return None
    return rtype.value, buf.raw[: rsize.value]


def _device_instance_id(hdev, did) -> str | None:
    buf = ctypes.create_unicode_buffer(512)
    if setupapi.SetupDiGetDeviceInstanceIdW(hdev, ctypes.byref(did), buf, 512, None):
        return buf.value
    return None


def enumerate_hid() -> tuple[list[dict], str]:
    guid = GUID()
    hid.HidD_GetHidGuid(ctypes.byref(guid))
    hdev = setupapi.SetupDiGetClassDevsW(
        ctypes.byref(guid), None, None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE
    )
    if hdev in (None, 0, INVALID_HANDLE_VALUE):
        raise OSError(ctypes.get_last_error(), "SetupDiGetClassDevsW failed")
    found: list[dict] = []
    index = 0
    try:
        while True:
            iface = SP_DEVICE_INTERFACE_DATA()
            iface.cbSize = ctypes.sizeof(SP_DEVICE_INTERFACE_DATA)
            if not setupapi.SetupDiEnumDeviceInterfaces(
                hdev, None, ctypes.byref(guid), index, ctypes.byref(iface)
            ):
                if ctypes.get_last_error() == ERROR_NO_MORE_ITEMS:
                    break
                break
            index += 1
            required = wt.DWORD(0)
            setupapi.SetupDiGetDeviceInterfaceDetailW(
                hdev, ctypes.byref(iface), None, 0, ctypes.byref(required), None
            )
            if ctypes.get_last_error() != ERROR_INSUFFICIENT_BUFFER or not required.value:
                continue
            detail = ctypes.create_string_buffer(required.value + 8)
            struct_size = 8 if ctypes.sizeof(ctypes.c_void_p) == 8 else 5
            __import__("struct").pack_into("<I", detail, 0, struct_size)
            did = SP_DEVINFO_DATA()
            did.cbSize = ctypes.sizeof(SP_DEVINFO_DATA)
            if not setupapi.SetupDiGetDeviceInterfaceDetailW(
                hdev, ctypes.byref(iface), ctypes.addressof(detail),
                required.value, ctypes.byref(required), ctypes.byref(did),
            ):
                continue
            path = ctypes.wstring_at(ctypes.addressof(detail) + 4)
            hwids: list[str] = []
            p = _reg_property(hdev, did, SPDRP_HARDWAREID)
            if p:
                hwids = _decode_multi(p[1])
            compat: list[str] = []
            p = _reg_property(hdev, did, SPDRP_COMPATIBLEIDS)
            if p:
                compat = _decode_multi(p[1])
            reg: dict = {}
            hkey = setupapi.SetupDiOpenDevRegKey(
                hdev, ctypes.byref(did), DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_READ
            )
            if hkey not in (None, 0, INVALID_HANDLE_VALUE):
                try:
                    for name in ("DeviceDesc", "Mfg", "FriendlyName"):
                        val = _dev_reg_value(hkey, name)
                        if val and val[0] == REG_SZ:
                            reg[name] = _decode_wide(val[1])
                    val = _dev_reg_value(hkey, "ReportDescriptor")
                    if val and val[0] == REG_BINARY:
                        reg["report_descriptor_present"] = True
                    else:
                        reg["report_descriptor_present"] = False
                finally:
                    advapi.RegCloseKey(hkey)
            else:
                reg["report_descriptor_present"] = False
            found.append({
                "path": path,
                "instance_id": _device_instance_id(hdev, did),
                "hardware_ids": hwids,
                "compatible_ids": compat,
                "registry": reg,
            })
    finally:
        setupapi.SetupDiDestroyDeviceInfoList(hdev)
    return found, _guid_str(guid)


def _guid_str(g: GUID) -> str:
    d4 = bytes(bytearray(g.Data4))
    return (
        f"{g.Data1:08X}-{g.Data2:04X}-{g.Data3:04X}-"
        f"{d4[0]:02X}{d4[1]:02X}-{d4[2:].hex().upper()}"
    )


def _open_readonly(path: str):
    """GENERIC_READ only; never falls back to write or QUERY_ONLY for feature reads."""
    h = k32.CreateFileW(
        path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
        None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None,
    )
    if h in (None, 0, INVALID_HANDLE_VALUE):
        return None, ctypes.get_last_error()
    return h, 0


def _hid_strings(h) -> dict:
    out: dict = {}
    for name, fn in (
        ("manufacturer", hid.HidD_GetManufacturerString),
        ("product", hid.HidD_GetProductString),
        ("serial_number", hid.HidD_GetSerialNumberString),
    ):
        buf = ctypes.create_unicode_buffer(512)
        ok = fn(h, ctypes.cast(buf, ctypes.c_void_p), ctypes.sizeof(buf))
        out[name] = buf.value if ok else None
    return out


def _caps_report_ids(h) -> tuple[dict | None, dict | None, int]:
    """Return (caps_dict, report_ids, status) from HidP_* read-only queries."""
    pdata = ctypes.c_void_p()
    if not hid.HidD_GetPreparsedData(h, ctypes.byref(pdata)):
        return None, None, ctypes.get_last_error()
    try:
        caps = HIDP_CAPS()
        status = hid.HidP_GetCaps(pdata, ctypes.byref(caps)) & 0xFFFFFFFF
        if status != HIDP_STATUS_SUCCESS:
            return None, None, status
        cd = {
            "usage_page": f"0x{caps.UsagePage:04X}",
            "usage": f"0x{caps.Usage:04X}",
            "lengths": {
                "input": caps.InputReportByteLength,
                "output": caps.OutputReportByteLength,
                "feature": caps.FeatureReportByteLength,
            },
        }
        ids: dict[str, list[int]] = {"input": [], "output": [], "feature": []}
        if ctypes.sizeof(HIDP_BUTTON_CAPS) != 72 or ctypes.sizeof(HIDP_VALUE_CAPS) != 72:
            return cd, ids, 0
        for name, rtype, bcount, vcount in (
            ("input", HIDP_INPUT, caps.NumberInputButtonCaps, caps.NumberInputValueCaps),
            ("output", HIDP_OUTPUT, caps.NumberOutputButtonCaps, caps.NumberOutputValueCaps),
            ("feature", HIDP_FEATURE, caps.NumberFeatureButtonCaps, caps.NumberFeatureValueCaps),
        ):
            got: set[int] = set()
            if bcount:
                arr = (HIDP_BUTTON_CAPS * bcount)()
                length = wt.USHORT(bcount)
                st = hid.HidP_GetButtonCaps(rtype, arr, ctypes.byref(length), pdata) & 0xFFFFFFFF
                if st == HIDP_STATUS_SUCCESS:
                    got.update(arr[k].ReportID for k in range(length.value))
            if vcount:
                arr = (HIDP_VALUE_CAPS * vcount)()
                length = wt.USHORT(vcount)
                st = hid.HidP_GetValueCaps(rtype, arr, ctypes.byref(length), pdata) & 0xFFFFFFFF
                if st == HIDP_STATUS_SUCCESS:
                    got.update(arr[k].ReportID for k in range(length.value))
            ids[name] = sorted(got)
        return cd, ids, 0
    finally:
        hid.HidD_FreePreparsedData(pdata)


def _event_signature(errors: list) -> dict:
    if _ep is None:
        return {
            "version": 0, "changed": False, "enabled": False,
            "source": "endpoint_notify.poll_events(since=0, wait=0)",
        }
    try:
        ev = _ep.poll_events(since=0, wait=0)
        return {
            "version": ev.get("version", 0),
            "changed": bool(ev.get("changed", False)),
            "enabled": bool(ev.get("enabled", False)),
            "source": "endpoint_notify.poll_events(since=0, wait=0)",
        }
    except Exception as exc:
        errors.append({"stage": "endpoint_signature", "gle": 0, "error": str(exc)})
        return {
            "version": 0, "changed": False, "enabled": False,
            "source": "endpoint_notify.poll_events(since=0, wait=0)",
        }


def _empty_result(errors: list, generated_local: str, mono_ms: float) -> dict:
    return {
        "ok": False, "mode": "read-only", "method": "GET",
        "generated_local": generated_local,
        "generated_monotonic_ms": round(mono_ms, 3),
        "policy": dict(POLICY),
        "target": None,
        "device": {"present": False, "hid_interfaces_total": 0,
                   "matched_collections": 0, "instance_prefix": TARGET_PREFIX,
                   "hardware_id_match": list(TARGET_HWIDS)},
        "collections": [],
        "feature": None,
        "derived": __import__("copy").deepcopy(DERIVED),
        "endpoint_signature": _event_signature(errors),
        "capture": _capture_state(),
        "errors": errors,
    }


def _capture_state() -> dict:
    """Read-only status of interactive capture files under work\\agents (never starts/stops)."""
    base = os.path.abspath(os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "..", "..", "agents"
    ))
    active = os.path.isfile(os.path.join(base, "hid_capture.active"))
    artifact = None
    for name in ("hid_capture_30s.json", "hid_capture.json"):
        path = os.path.join(base, name)
        if os.path.isfile(path):
            artifact = path
            break
    counts = {"COL01_input": 0, "COL02_input": 0, "COL03_input": 0, "COL03_feature_237": 0}
    started = ended = None
    if artifact:
        try:
            with open(artifact, "r", encoding="utf-8") as fh:
                data = json.load(fh)
            summ = data.get("summary", {})
            fb = summ.get("frames_by_collection", {})
            for key in counts:
                if key.endswith("_input"):
                    counts[key] = int(fb.get(key[:5], 0) or 0)
                else:
                    counts[key] = int(summ.get("feature_ok_count", 0) or 0)
            started = data.get("started_local")
            ended = data.get("ended_local")
        except Exception:
            pass
    return {
        "active": active,
        "window_s": 30,
        "feature_poll_hz": 5,
        "started_local": started,
        "ended_local": ended,
        "sample_counts": counts,
        "artifact": artifact,
        "note": "HTTP GET only starts/stops nothing; interactive capture is a separate read-only script",
    }


def status() -> dict:
    """Single serialized, throttled, read-only snapshot for GET /api/hid/status."""
    global _baseline_hex, _last_feature_at, _last_feature, _fresh_pid
    generated_local = now_local()
    mono_ms = time.perf_counter() * 1000.0
    errors: list = []
    audit = source_audit()
    policy = dict(POLICY)
    policy["source_audit_ok"] = audit["ok"]
    result = _empty_result(errors, generated_local, mono_ms)
    result["policy"] = policy
    if not audit["ok"]:
        errors.append({"stage": "source_audit", "gle": 0,
                       "error": f"forbidden tokens {audit['forbidden_token_hits']}"})
        return result

    with _lock:
        try:
            interfaces, _guid = enumerate_hid()
        except Exception as exc:
            errors.append({"stage": "enumerate", "gle": ctypes.get_last_error(),
                           "error": f"{type(exc).__name__}: {exc}"})
            return result

        result["device"]["hid_interfaces_total"] = len(interfaces)
        matched = [
            e for e in interfaces
            if any(hw.upper() in " ".join(
                [e["path"], e.get("instance_id") or ""] + e["hardware_ids"] + e["compatible_ids"]
            ).upper() for hw in TARGET_HWIDS)
            and TARGET_PREFIX.upper() in e["path"].upper()
        ]
        # SetupAPI reports distinct interface instances; deduplicate by path.
        seen_paths: set[str] = set()
        uniq_matched = []
        for e in matched:
            if e["path"] not in seen_paths:
                seen_paths.add(e["path"])
                uniq_matched.append(e)
        matched = uniq_matched
        if not matched:
            errors.append({"stage": "enumerate/GENERIC_READ", "gle": 1168,
                           "error": "未找到 VID_3654/PID_4255 接口"})
            return result

        matched.sort(key=lambda e: e["path"].upper())
        collections: list[dict] = []
        target: dict | None = None
        h_feature = None
        feature_len = 0

        for idx, entry in enumerate(matched[:3]):
            label = f"COL{idx + 1:02d}"
            col: dict = {
                "collection": label,
                "interface_path": entry["path"],
                "usage_page": None, "usage": None,
                "lengths": {"input": None, "output": None, "feature": None},
                "report_ids": {"input": [], "output": [], "feature": []},
                "input_frames_total": 0,
                "last_input": None,
            }
            h, gle = _open_readonly(entry["path"])
            if h is None:
                errors.append({"stage": f"CreateFileW/{label}", "gle": gle,
                               "error": fmt_err(gle)})
                collections.append(col)
                continue
            try:
                attrs = HIDD_ATTRIBUTES()
                attrs.Size = ctypes.sizeof(HIDD_ATTRIBUTES)
                if hid.HidD_GetAttributes(h, ctypes.byref(attrs)):
                    if target is None:
                        strings = _hid_strings(h)
                        target = {
                            "vid": attrs.VendorID,
                            "vid_hex": f"0x{attrs.VendorID:04X}",
                            "pid": attrs.ProductID,
                            "pid_hex": f"0x{attrs.ProductID:04X}",
                            "version": attrs.VersionNumber,
                            "version_hex": f"0x{attrs.VersionNumber:04X}",
                            "manufacturer": strings.get("manufacturer"),
                            "product": strings.get("product"),
                            "serial_number": strings.get("serial_number"),
                        }
                cd, ids, cap_status = _caps_report_ids(h)
                if cd is None:
                    errors.append({"stage": f"HidP_GetCaps/{label}", "gle": cap_status,
                                   "error": f"status=0x{cap_status:08X}"})
                else:
                    col["usage_page"] = cd["usage_page"]
                    col["usage"] = cd["usage"]
                    col["lengths"] = cd["lengths"]
                    col["report_ids"] = ids
                    if label == "COL03" and FEATURE_RID in ids["feature"]:
                        h_feature = h
                        feature_len = cd["lengths"]["feature"]
                        h = None  # lifetime transferred to feature read below
            finally:
                if h is not None:
                    k32.CloseHandle(h)
            collections.append(col)

        result["collections"] = collections
        result["device"]["matched_collections"] = len(matched)
        result["target"] = target

        feature = _last_feature
        if h_feature is not None:
            try:
                # Cache snapshot for at least 200 ms (<=5 Hz), shared across
                # threads/requests; a fresh process starts with its own read.
                now = time.perf_counter()
                if (feature is None or _fresh_pid != os.getpid()
                        or (now - _last_feature_at) >= FEATURE_MIN_INTERVAL_S):
                    feature = _read_feature(h_feature, feature_len, errors)
                    if feature is not None:
                        _last_feature_at = time.perf_counter()
                        _last_feature = feature
                        _fresh_pid = os.getpid()
                else:
                    feature = dict(feature)
                    feature["cached"] = True
            finally:
                k32.CloseHandle(h_feature)
        result["feature"] = feature
        result["ok"] = bool(feature and feature.get("ok"))
        result["device"]["present"] = result["ok"]
        return result


def _read_feature(h, length: int, errors: list) -> dict | None:
    global _baseline_hex
    if length <= 0:
        errors.append({"stage": "GET_FEATURE rid=237", "gle": 0,
                       "error": "FeatureReportByteLength=0"})
        return None
    buf = ctypes.create_string_buffer(length)
    buf[0] = bytes([FEATURE_RID])
    ok = hid.HidD_GetFeature(h, ctypes.cast(buf, ctypes.c_void_p), length)
    gle = 0 if ok else ctypes.get_last_error()
    t_local = now_local()
    t_mono = time.perf_counter() * 1000.0
    if not ok:
        errors.append({"stage": "GET_FEATURE rid=237", "gle": gle,
                       "error": fmt_err(gle)})
        return None
    data = buf.raw[:length]
    hexval = hx(data)
    if _baseline_hex is None:
        _baseline_hex = hexval
    base = bytes(int(x, 16) for x in _baseline_hex.split())
    changed = [i for i in range(min(len(data), len(base))) if data[i] != base[i]]
    xor = bytes(a ^ b for a, b in zip(data, base))
    if len(xor) < length:
        xor += data[len(xor):]
    return {
        "collection": "COL03",
        "report_id": FEATURE_RID,
        "length": length,
        "t_local": t_local,
        "t_monotonic_ms": round(t_mono, 3),
        "ok": True,
        "gle": 0,
        "cached": False,
        "hex": hexval,
        "bytes": list(data),
        "baseline_hex": _baseline_hex,
        "changed_offsets": changed,
        "xor_baseline_hex": hx(xor),
    }


if __name__ == "__main__":
    print(json.dumps(status(), ensure_ascii=False, indent=2))

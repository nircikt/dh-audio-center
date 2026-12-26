"""电量查询：COL02 供应商通道（`55 65 PP CC` 协议族）唯一写点。

协议依据（静态逆向）：`DriverInstance::IsDeviceSupportedBatteryProtocol @0x1F6BC`
发送 64 B 帧 `55 65 01 00 ...`；`HIDEventCallback @0x74FC` 用 `55 65 PP CC` 解码
（PP=0..100，CC=充电状态，0x1A=无电池）。`CDBS` 枚举：0=unknown 1=discharged
2=charging 3=full。

写边界（本模块是项目里唯一会写 HID 的地方）：
  * 只写 COL02（usage_page 0xFF02, report id 2, 64 B），只发一种帧；
  * 每次调用最多写 2 次，写后只读 4 s；
  * 不写 COL01/COL03，不写特征报告，不改设备持久状态。

只读探测 `probe()` 不写任何东西，只报告通道能力与本机实测结论。
"""
import ctypes
import os
import time

VID_TOKEN = "VID_3654"
PID_TOKEN = "PID_4255"
PATH_TOKEN = "VID_3654&PID_4255&MI_03"

HID_GUID = "{4D1E55B2-F16F-11CF-88CB-001111000030}"
GENERIC_READ = 0x80000000
GENERIC_WRITE = 0x40000000
FILE_SHARE_READ = 0x00000001
FILE_SHARE_WRITE = 0x00000002
OPEN_EXISTING = 3
FILE_FLAG_OVERLAPPED = 0x40000000
ERROR_IO_PENDING = 997
WAIT_OBJECT_0 = 0
INVALID_HANDLE = ctypes.c_void_p(-1).value

CHARGE_STATES = {0x00: "unknown", 0x01: "discharged", 0x02: "charging",
                 0x03: "full", 0x1A: "no_battery"}

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
hid = ctypes.WinDLL("hid", use_last_error=True)


class GUID(ctypes.Structure):
    _fields_ = [("Data1", ctypes.c_ulong), ("Data2", ctypes.c_ushort),
                ("Data3", ctypes.c_ushort), ("Data4", ctypes.c_ubyte * 8)]


class SP_DEVICE_INTERFACE_DATA(ctypes.Structure):
    _fields_ = [("cbSize", ctypes.c_ulong), ("InterfaceClassGuid", GUID),
                ("Flags", ctypes.c_ulong), ("Reserved", ctypes.c_void_p)]


class OVERLAPPED(ctypes.Structure):
    _fields_ = [("Internal", ctypes.c_void_p), ("InternalHigh", ctypes.c_void_p),
                ("Offset", ctypes.c_ulong), ("OffsetHigh", ctypes.c_ulong),
                ("hEvent", ctypes.c_void_p)]


k32.CreateFileW.argtypes = [ctypes.c_wchar_p, ctypes.c_ulong, ctypes.c_ulong,
                            ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_void_p]
k32.CreateFileW.restype = ctypes.c_void_p
k32.CloseHandle.argtypes = [ctypes.c_void_p]
k32.CreateEventW.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_wchar_p]
k32.CreateEventW.restype = ctypes.c_void_p
k32.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
k32.CancelIoEx.argtypes = [ctypes.c_void_p, ctypes.POINTER(OVERLAPPED)]
k32.ReadFile.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong,
                         ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(OVERLAPPED)]
k32.WriteFile.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong,
                          ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(OVERLAPPED)]
k32.GetOverlappedResult.argtypes = [ctypes.c_void_p, ctypes.POINTER(OVERLAPPED),
                                    ctypes.POINTER(ctypes.c_ulong), ctypes.c_int]
hid.HidD_GetPreparsedData.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
hid.HidD_FreePreparsedData.argtypes = [ctypes.c_void_p]
hid.HidD_GetFeature.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]
hid.HidD_GetInputReport.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]


class HIDP_CAPS(ctypes.Structure):
    _fields_ = [("Usage", ctypes.c_ushort), ("UsagePage", ctypes.c_ushort),
                ("InputReportByteLength", ctypes.c_ushort),
                ("OutputReportByteLength", ctypes.c_ushort),
                ("FeatureReportByteLength", ctypes.c_ushort),
                ("Reserved", ctypes.c_ushort * 17),
                ("NumberLinkCollectionNodes", ctypes.c_ushort),
                ("NumberInputButtonCaps", ctypes.c_ushort),
                ("NumberInputValueCaps", ctypes.c_ushort),
                ("NumberInputDataIndices", ctypes.c_ushort),
                ("NumberOutputButtonCaps", ctypes.c_ushort),
                ("NumberOutputValueCaps", ctypes.c_ushort),
                ("NumberOutputDataIndices", ctypes.c_ushort),
                ("NumberFeatureButtonCaps", ctypes.c_ushort),
                ("NumberFeatureValueCaps", ctypes.c_ushort),
                ("NumberFeatureDataIndices", ctypes.c_ushort)]


hid.HidP_GetCaps.argtypes = [ctypes.c_void_p, ctypes.POINTER(HIDP_CAPS)]


def _guid(text: str) -> GUID:
    g = GUID()
    ctypes.windll.ole32.CLSIDFromString(ctypes.c_wchar_p(text), ctypes.byref(g))
    return g


def _paths() -> list[str]:
    """枚举本机 VID_3654&PID_4255&MI_03 的 HID 接口路径（只读）。"""
    setupapi = ctypes.WinDLL("setupapi", use_last_error=True)
    guid = _guid(HID_GUID)
    DIGCF_PRESENT = 0x02
    DIGCF_DEVICEINTERFACE = 0x10
    setupapi.SetupDiGetClassDevsW.argtypes = [ctypes.POINTER(GUID), ctypes.c_wchar_p,
                                              ctypes.c_void_p, ctypes.c_ulong]
    setupapi.SetupDiGetClassDevsW.restype = ctypes.c_void_p
    setupapi.SetupDiEnumDeviceInterfaces.argtypes = [ctypes.c_void_p, ctypes.c_void_p,
                                                     ctypes.POINTER(GUID), ctypes.c_ulong,
                                                     ctypes.POINTER(SP_DEVICE_INTERFACE_DATA)]
    setupapi.SetupDiGetDeviceInterfaceDetailW.argtypes = [
        ctypes.c_void_p, ctypes.POINTER(SP_DEVICE_INTERFACE_DATA), ctypes.c_void_p,
        ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong), ctypes.c_void_p]
    setupapi.SetupDiDestroyDeviceInfoList.argtypes = [ctypes.c_void_p]
    setupapi.SetupDiDestroyDeviceInfoList.restype = ctypes.c_int
    hdev = setupapi.SetupDiGetClassDevsW(ctypes.byref(guid), None, None,
                                         DIGCF_PRESENT | DIGCF_DEVICEINTERFACE)
    out = []
    if hdev in (None, INVALID_HANDLE):
        return out
    try:
        idx = 0
        while True:
            did = SP_DEVICE_INTERFACE_DATA()
            did.cbSize = ctypes.sizeof(did)
            if not setupapi.SetupDiEnumDeviceInterfaces(hdev, None, ctypes.byref(guid), idx,
                                                        ctypes.byref(did)):
                break
            need = ctypes.c_ulong(0)
            setupapi.SetupDiGetDeviceInterfaceDetailW(hdev, ctypes.byref(did), None, 0,
                                                      ctypes.byref(need), None)
            if need.value:
                buf = ctypes.create_string_buffer(need.value)
                ctypes.cast(buf, ctypes.POINTER(ctypes.c_ulong))[0] = 8 if ctypes.sizeof(
                    ctypes.c_void_p) == 8 else 6
                if setupapi.SetupDiGetDeviceInterfaceDetailW(
                        hdev, ctypes.byref(did), buf, need.value, ctypes.byref(need), None):
                    # x64 下 SP_DEVICE_INTERFACE_DETAIL_DATA_W 的路径紧跟在 4 字节
                    # cbSize 之后（与 hid_status 的读法一致）。
                    path = ctypes.wstring_at(ctypes.addressof(buf) + 4)
                    up = path.upper()
                    if PATH_TOKEN.upper() in up and (
                            VID_TOKEN.upper() in up or PID_TOKEN.upper() in up):
                        out.append(path)
            idx += 1
    finally:
        setupapi.SetupDiDestroyDeviceInfoList(hdev)
    return sorted(set(out), key=str.upper)


def _open(path: str, write: bool):
    access = GENERIC_READ | (GENERIC_WRITE if write else 0)
    h = k32.CreateFileW(path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, None,
                        OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None)
    if h in (None, 0, INVALID_HANDLE):
        return None, ctypes.get_last_error()
    return h, 0


def _caps(h) -> dict:
    pdata = ctypes.c_void_p()
    if not hid.HidD_GetPreparsedData(h, ctypes.byref(pdata)):
        return {}
    try:
        caps = HIDP_CAPS()
        if hid.HidP_GetCaps(pdata, ctypes.byref(caps)) & 0xFFFFFFFF != 0x00110000:
            return {}
        return {"usage": caps.Usage, "usage_page": caps.UsagePage,
                "in_len": caps.InputReportByteLength,
                "out_len": caps.OutputReportByteLength,
                "feature_len": caps.FeatureReportByteLength}
    finally:
        hid.HidD_FreePreparsedData(pdata)


def _write(h, data: bytes, timeout_ms: int = 2000) -> dict:
    ov = OVERLAPPED()
    ev = k32.CreateEventW(None, 1, 0, None)
    ov.hEvent = ev
    buf = ctypes.create_string_buffer(data, len(data))
    written = ctypes.c_ulong(0)
    try:
        ok = k32.WriteFile(h, buf, len(data), None, ctypes.byref(ov))
        if ok:
            k32.GetOverlappedResult(h, ctypes.byref(ov), ctypes.byref(written), 1)
            return {"ok": True, "written": written.value}
        err = ctypes.get_last_error()
        if err != ERROR_IO_PENDING:
            return {"ok": False, "written": 0, "gle": err}
        if k32.WaitForSingleObject(ev, timeout_ms) != WAIT_OBJECT_0:
            k32.CancelIoEx(h, ctypes.byref(ov))
            return {"ok": False, "written": 0, "error": "write timeout"}
        if not k32.GetOverlappedResult(h, ctypes.byref(ov), ctypes.byref(written), 0):
            return {"ok": False, "written": 0, "gle": ctypes.get_last_error()}
        return {"ok": True, "written": written.value}
    finally:
        k32.CloseHandle(ev)


def _read_for(h, length: int, seconds: float, t0: float) -> list[dict]:
    frames = []
    start = time.perf_counter()
    while time.perf_counter() - start < seconds:
        ov = OVERLAPPED()
        ev = k32.CreateEventW(None, 1, 0, None)
        ov.hEvent = ev
        buf = ctypes.create_string_buffer(length)
        nread = ctypes.c_ulong(0)
        try:
            ok = k32.ReadFile(h, buf, length, None, ctypes.byref(ov))
            if not ok:
                if ctypes.get_last_error() != ERROR_IO_PENDING:
                    break
                if k32.WaitForSingleObject(ev, 200) != WAIT_OBJECT_0:
                    k32.CancelIoEx(h, ctypes.byref(ov))
                    k32.GetOverlappedResult(h, ctypes.byref(ov), ctypes.byref(nread), 1)
                    continue
                if not k32.GetOverlappedResult(h, ctypes.byref(ov), ctypes.byref(nread), 0):
                    continue
            else:
                k32.GetOverlappedResult(h, ctypes.byref(ov), ctypes.byref(nread), 1)
            if nread.value:
                frames.append({"t_ms": round((time.perf_counter() - t0) * 1000.0, 1),
                               "hex": buf.raw[:nread.value].hex(" ").upper()})
        finally:
            k32.CloseHandle(ev)
    return frames


def probe() -> dict:
    """不写任何东西：报告三条集合的长度能力与本机已知结论。"""
    paths = _paths()
    cols = []
    for i, p in enumerate(paths[:3], start=1):
        h, gle = _open(p, write=False)
        if h is None:
            cols.append({"collection": "COL%02d" % i, "open_error": gle})
            continue
        caps = _caps(h)
        k32.CloseHandle(h)
        cols.append({"collection": "COL%02d" % i, "usage_page": hex(caps.get("usage_page", 0)),
                     "in_len": caps.get("in_len"), "out_len": caps.get("out_len"),
                     "feature_len": caps.get("feature_len")})
    return {
        "ok": bool(cols), "mode": "probe (no write)", "collections": cols,
        "protocol": "55 65 PP CC (PP=0..100 %, CC=0 unknown / 1 discharged / 2 charging / 3 full / 0x1A no battery)",
        "last_known": {
            "percent": None, "charge_state": None,
            "status": "no_response_on_this_unit",
            "evidence": (
                "raw HID, vendor HID SDK (cmhidra) and vendor firmware SDK were all tried "
                "on 2026-12-26 and all returned nothing: (1) COL02 rid=2 write of "
                "55 65 01 00 accepted (64 B) but zero input reports on COL01/COL02/COL03 "
                "within 4 s, also with an uncancelled 3 s overlapped read; COL02 GET_REPORT "
                "gle=31; rid=253 GET_REPORT returns the IMU stream; rid=237 feature never "
                "changes across charge edges; (2) the vendor's own "
                "XearONE.UI.Driver.CmHID.CmHIDSDK GetInputReport/SetOutputReport "
                "(cmhidra.dll) on the real COL02 endpoint also returns False; "
                "(3) Cmedia.FirmwareUpdateSDK GetDevices(0x3654,0x4255) returns CE_OK with "
                "0 devices, so its BatteryLevel/BatteryStatus properties cannot be queried; "
                "(4) no vendor battery cache file or registry value exists; "
                "(5) the vendor's own DAILING Audio Center, opened against this unit, shows "
                "no battery widget at all on the headset card (only volume, effects and "
                "balance), so the device itself reports no battery telemetry"
            ),
            "vendor_paths": ["raw HID (Win32)", "cmhidra via CmHIDSDK",
                             "CmFirmwareUpdateSDK GetDevices/GetProperty"],
        },
    }


def query() -> dict:
    """发一次厂商探测帧并监听 4 s；拿不到就如实返回原因（不重试轰炸）。"""
    paths = _paths()
    if len(paths) < 2:
        return {"ok": False, "error": "COL02 not found", "paths": paths}
    h, gle = _open(paths[1], write=True)
    if h is None:
        return {"ok": False, "error": "COL02 open failed", "gle": gle}
    try:
        caps = _caps(h)
        out_len = caps.get("out_len") or 64
        in_len = caps.get("in_len") or 64
        frame = bytearray(out_len)
        frame[0] = 0x02
        frame[1:5] = b"\x55\x65\x01\x00"
        t0 = time.perf_counter()
        wr = _write(h, bytes(frame))
        frames = _read_for(h, in_len, 4.0, t0)
        hdr = [f for f in frames if "55 65" in f["hex"].upper()]
        decoded = None
        if hdr:
            raw = bytes.fromhex(hdr[0]["hex"].replace(" ", ""))
            k = raw.find(b"\x55\x65")
            if 0 <= k and k + 3 < len(raw):
                pp, cc = raw[k + 2], raw[k + 3]
                decoded = {"percent": pp, "charge_code": cc,
                           "charge_state": CHARGE_STATES.get(cc, "unknown_code")}
        return {
            "ok": decoded is not None,
            "mode": "query (single documented write)",
            "frame": bytes(frame).hex(" ").upper(), "write": wr,
            "frames_seen": len(frames), "vendor_frames": hdr[:8],
            "decoded": decoded,
            "reason": None if decoded else (
                "device accepted the frame but returned no 55 65 response on any "
                "readable channel; battery needs the vendor driver event channel"),
        }
    finally:
        k32.CloseHandle(h)

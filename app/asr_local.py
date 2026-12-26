#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Offline ASR adapter skeleton using the public Sherpa-onnx C ABI.

Read-only status only: locates cached ONNX model files under the DAILING HUB
data directory (read-only), reports ABI version evidence from the public
Sherpa-onnx C API, and keeps ``ready: false`` until the user explicitly opts
in and supplies a licensed public Sherpa shared library.  No vendor DLLs are
copied or loaded, no official HUB is launched, no cloud endpoints are called.
"""

from __future__ import annotations

import ctypes
import glob
import os

# Explicit opt-in: nothing is loaded or executed unless the user sets this
# environment variable to 1 and supplies a public Sherpa-onnx shared library.
OPT_IN_ENV = "DH_ASR_LOCAL_OPT_IN"
LIB_ENV = "DH_SHERPA_ONNX_LIB"

ABI_VERSION_SYMBOL = "SherpaOnnxGetVersion"
ABI_CREATOR_SYMBOL = "SherpaOnnxCreateOnlineRecognizer"
ABI_EXPECTED_VERSION = "1.13.8"  # HUB-new static PE evidence (round15_hub_deep.md §1)

MODEL_FILES = {
    "encoder": "encoder.int8.onnx",
    "decoder": "decoder.onnx",
    "joiner": "joiner.int8.onnx",
    "tokens": "tokens.txt",
}

# Model cache roots on this machine (read-only inspection).
CACHE_ROOTS = [
    os.path.join(os.environ.get("APPDATA", r"C:\Users\c\AppData\Roaming"),
                 "com.cheerstar", "dailing_hub", "asr_models"),
    os.path.join(r"D:\DAILING HUB", "data", "asr_models"),
]


def _find_models():
    """Locate cached ONNX/tokens files without opening or copying their contents."""
    found = {}
    for root in CACHE_ROOTS:
        if not os.path.isdir(root):
            continue
        for name, rel in MODEL_FILES.items():
            if name in found:
                continue
            for p in sorted(glob.glob(os.path.join(root, "**", rel), recursive=True)):
                if os.path.isfile(p):
                    try:
                        found[name] = {"path": p, "size": os.path.getsize(p), "readable": os.access(p, os.R_OK)}
                    except OSError:
                        pass
                    break
    zip_info = None
    for root in CACHE_ROOTS:
        zp = os.path.join(root, "asr_model.zip")
        if os.path.isfile(zp):
            try:
                zip_info = {"path": zp, "size": os.path.getsize(zp)}
            except OSError:
                pass
            break
    return found, zip_info


def _abi_evidence():
    """Read-only check for a user-supplied public Sherpa-onnx shared library."""
    opt_in = os.environ.get(OPT_IN_ENV, "") == "1"
    lib_path = os.environ.get(LIB_ENV, "") or ""
    evidence = {
        "opt_in": opt_in,
        "library_env": LIB_ENV,
        "library_supplied": bool(lib_path and os.path.isfile(lib_path)),
        "library_path": lib_path if lib_path else None,
        "symbols": [ABI_VERSION_SYMBOL, ABI_CREATOR_SYMBOL],
        "version": None,
        "loaded": False,
    }
    if not opt_in or not evidence["library_supplied"]:
        return evidence
    try:
        lib = ctypes.CDLL(lib_path)
        if hasattr(lib, ABI_VERSION_SYMBOL):
            fn = getattr(lib, ABI_VERSION_SYMBOL)
            fn.restype = ctypes.c_char_p
            raw = fn()
            evidence["version"] = raw.decode("utf-8", "replace") if raw else None
        evidence["version_symbol_present"] = hasattr(lib, ABI_VERSION_SYMBOL)
        evidence["creator_symbol_present"] = hasattr(lib, ABI_CREATOR_SYMBOL)
        evidence["loaded"] = True
    except Exception as e:
        evidence["error"] = str(e)
    return evidence


def status():
    """Honest offline ASR status: ready is always false in this skeleton."""
    models, zip_info = _find_models()
    abi = _abi_evidence()
    missing = [rel for name, rel in MODEL_FILES.items() if name not in models]
    complete = not missing
    reasons = []
    if not complete:
        reasons.append("缓存模型文件缺失: " + ", ".join(missing))
    if not abi["opt_in"]:
        reasons.append("未开启显式 opt-in（设置 %s=1）" % OPT_IN_ENV)
    if not abi["library_supplied"]:
        reasons.append("尚未由用户提供公开 Sherpa-onnx 共享库（%s）" % LIB_ENV)
    if abi.get("error"):
        reasons.append("Sherpa ABI 读取失败: " + abi["error"])
    reasons.append("推理配置与公开模型许可仍需独立确认；未实现识别调用")
    return {
        "ok": True,
        "mode": "offline-skeleton",
        "ready": False,
        "label": "离线 ASR 适配骨架（需显式 opt-in）",
        "no_cloud_upload": True,
        "no_vendor_dll_copy": True,
        "no_remote_fallback": True,
        "cache_roots": CACHE_ROOTS,
        "models": {name: models.get(name) for name in MODEL_FILES},
        "model_files_present": complete,
        "missing_model_files": missing,
        "archive": zip_info,
        "abi": {
            "library": "sherpa-onnx-c-api (public C ABI)",
            "expected_version": ABI_EXPECTED_VERSION,
            "observed_version": abi["version"],
            "symbols": abi["symbols"],
            "opt_in": abi["opt_in"],
            "library_supplied": abi["library_supplied"],
            "library_path": abi["library_path"],
            "loaded": abi["loaded"],
        },
        "tts": {"ready": False, "note": "未发现本地 TTS 模型；TTS 保持 hub_only"},
        "reasons": reasons,
    }


if __name__ == "__main__":
    import json
    print(json.dumps(status(), ensure_ascii=False, indent=2))

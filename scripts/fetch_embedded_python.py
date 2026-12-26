# -*- coding: utf-8 -*-
"""下载并解包 Python embeddable package 到 src-tauri/resources/bundle/python/。

仅重新分发 CPython 官方 embeddable 运行时（纯标准库 + ctypes），
不打包任何厂商 DLL/驱动。离线构建时若目标目录已存在则直接跳过。

用法：python scripts/fetch_embedded_python.py [目标目录]
"""
import os
import shutil
import sys
import tempfile
import urllib.request
import zipfile

PY_VERSION = "3.13.7"
URL = f"https://www.python.org/ftp/python/{PY_VERSION}/python-{PY_VERSION}-embed-amd64.zip"
HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_OUT = os.path.normpath(os.path.join(HERE, "..", "src-tauri", "resources", "bundle", "python"))


def main():
    out = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else DEFAULT_OUT)
    if os.path.isfile(os.path.join(out, "python.exe")) and os.path.isfile(os.path.join(out, "python313.zip")):
        print("EMBEDDED_PYTHON_PRESENT", out)
        return
    os.makedirs(out, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        zpath = os.path.join(tmp, "python-embed.zip")
        urllib.request.urlretrieve(URL, zpath)
        with zipfile.ZipFile(zpath) as z:
            z.extractall(out)
    print("EMBEDDED_PYTHON_READY", out, URL)


if __name__ == "__main__":
    main()

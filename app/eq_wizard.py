#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Local 5-step A/B hearing calibration wizard (substitute algorithm).

EXPLICIT LABEL: local replacement algorithm, NOT vendor AI_EQ.  No cloud
requests, no vendor DLLs, no vendor storage writes.  Produces a 10-band EQ
array in [-6, +6] dB suitable for the existing local /api/eq endpoint.
"""

from __future__ import annotations

FREQUENCIES = [63, 125, 250, 500, 1000, 2000, 4000, 6300, 8000, 16000]
MIN_DB, MAX_DB = -6.0, 6.0

# Each step is a local A/B comparison; options carry a deterministic 10-band
# bias vector (dB) derived from familiar frequency-response tendencies, not
# from the vendor's cloud model.
STEPS = [
    {
        "id": "bass",
        "title": "低频量感 A/B",
        "question": "在 63–250 Hz 试听中，哪一段更接近你的听感偏好？",
        "options": [
            {"id": "lean", "label": "收紧低频（A）", "bands": [-2.0, -1.5, -0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]},
            {"id": "flat", "label": "原音平衡（B）", "bands": [0.0] * 10},
            {"id": "warm", "label": "温暖厚实（C）", "bands": [2.0, 1.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]},
            {"id": "deep", "label": "强调下潜（D）", "bands": [3.5, 2.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]},
        ],
    },
    {
        "id": "midrange",
        "title": "中频人声 A/B",
        "question": "在 250–1000 Hz 试听中，人声与乐器主体应如何调整？",
        "options": [
            {"id": "recess", "label": "后退、减少遮蔽", "bands": [0.0, 0.0, -1.0, -1.5, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0]},
            {"id": "neutral", "label": "保持自然", "bands": [0.0] * 10},
            {"id": "present", "label": "人声更靠前", "bands": [0.0, 0.0, 0.5, 1.0, 1.5, 0.5, 0.0, 0.0, 0.0, 0.0]},
            {"id": "full", "label": "中频饱满", "bands": [0.0, 0.0, 1.0, 2.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0]},
        ],
    },
    {
        "id": "presence",
        "title": "临场感 A/B",
        "question": "在 1–4 kHz 试听中，清晰度与齿音之间你更偏向哪侧？",
        "options": [
            {"id": "smooth", "label": "柔和不刺耳", "bands": [0.0, 0.0, 0.0, 0.0, -0.5, -1.5, -1.5, 0.0, 0.0, 0.0]},
            {"id": "neutral", "label": "保持自然", "bands": [0.0] * 10},
            {"id": "clear", "label": "提升细节", "bands": [0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 1.0, 0.0, 0.0, 0.0]},
            {"id": "crisp", "label": "鲜明通透", "bands": [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 0.5, 0.0, 0.0]},
        ],
    },
    {
        "id": "treble",
        "title": "高频空气感 A/B",
        "question": "在 4–16 kHz 试听中，高频延伸如何取舍？",
        "options": [
            {"id": "soft", "label": "压低亮度和齿音", "bands": [0.0] * 6 + [-1.5, -2.0, -2.0, -1.5]},
            {"id": "neutral", "label": "保持自然", "bands": [0.0] * 10},
            {"id": "air", "label": "增加空气感", "bands": [0.0] * 6 + [0.5, 1.0, 1.5, 2.0]},
            {"id": "bright", "label": "明亮开阔", "bands": [0.0] * 6 + [1.5, 2.0, 2.5, 3.0]},
        ],
    },
    {
        "id": "listening",
        "title": "整体听感补偿 A/B",
        "question": "长时间聆听时，希望曲线整体偏向哪种补偿？",
        "options": [
            {"id": "relaxed", "label": "柔和耐听（轻 V 型反向）", "bands": [-0.5, -0.5, 0.0, 0.5, 0.5, 0.0, -0.5, -0.5, -1.0, -1.0]},
            {"id": "balanced", "label": "平直无额外补偿", "bands": [0.0] * 10},
            {"id": "vshape", "label": "轻微 V 型（低频+高频）", "bands": [1.0, 0.5, 0.0, -0.5, -0.5, 0.0, 0.5, 1.0, 1.0, 1.0]},
            {"id": "loudness", "label": "小音量补偿", "bands": [1.5, 1.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 0.5, 0.0]},
        ],
    },
]

LABEL = "本地替代算法，非厂商 AI_EQ"
DISCLAIMER = ("本向导是本地 A/B 听感曲线的确定性替代算法，不是厂商 AI_EQ 或云端模型；"
              "全程离线计算，不上传音频或个人数据，不调用 /ai/*、厂商 DLL 或云服务。")


def steps_metadata():
    return {
        "ok": True,
        "label": LABEL,
        "disclaimer": DISCLAIMER,
        "local_only": True,
        "no_cloud_upload": True,
        "vendor_ai_eq": False,
        "algorithm": "deterministic-local-ab-weighting",
        "band_count": 10,
        "frequencies_hz": FREQUENCIES,
        "range_db": [MIN_DB, MAX_DB],
        "steps": STEPS,
    }


def recommend(answers, gain=0.85):
    """Map wizard answers to a clamped 10-band dB array plus explanation."""
    if not isinstance(answers, dict):
        return {"ok": False, "error": "answers 必须是对象"}
    unknown = sorted(set(answers.keys()) - {s["id"] for s in STEPS})
    if unknown:
        return {"ok": False, "error": "未知校准步骤: " + ", ".join(unknown)}
    try:
        scale = max(0.2, min(1.5, float(gain)))
    except (TypeError, ValueError):
        return {"ok": False, "error": "gain 必须是数值"}
    total = [0.0] * 10
    chosen, notes = [], []
    for step in STEPS:
        aid = answers.get(step["id"])
        if aid is None:
            continue
        opt = next((o for o in step["options"] if o["id"] == aid), None)
        if opt is None:
            return {"ok": False, "error": "%s: 未知选项 %s" % (step["id"], aid)}
        chosen.append({"step": step["id"], "title": step["title"],
                       "option": opt["id"], "label": opt["label"]})
        for i, v in enumerate(opt["bands"]):
            total[i] += v * scale
        notes.append("%s=%s" % (step["title"], opt["label"]))
    if not chosen:
        return {"ok": False, "error": "请至少完成一步 A/B 选择"}
    # Gentle smoothing between adjacent bands keeps the curve audible without
    # creating narrow resonant peaks; endpoints stay lightly anchored.
    smoothed = [total[0] * 0.85 + total[1] * 0.15]
    for i in range(1, 9):
        smoothed.append(total[i - 1] * 0.15 + total[i] * 0.70 + total[i + 1] * 0.15)
    smoothed.append(total[8] * 0.15 + total[9] * 0.85)
    bands = [round(max(MIN_DB, min(MAX_DB, x)), 2) for x in smoothed]
    # Round near-zero values to exact 0 to avoid inaudible DC offsets.
    bands = [0.0 if abs(x) < 0.05 else x for x in bands]
    explanation = ("本地替代算法根据 %d 步 A/B 选择线性叠加并平滑频段偏置，输出 10 段 [-6,+6] dB 建议值：%s。"
                   "它不是厂商 AI_EQ，也未调用任何云端接口或厂商 DLL。" % (len(chosen), "；".join(notes)))
    return {
        "ok": True,
        "label": LABEL,
        "disclaimer": DISCLAIMER,
        "local_only": True,
        "no_cloud_upload": True,
        "vendor_ai_eq": False,
        "algorithm": "deterministic-local-ab-weighting",
        "frequencies_hz": FREQUENCIES,
        "range_db": [MIN_DB, MAX_DB],
        "answers": chosen,
        "bands": bands,
        "explanation": explanation,
    }

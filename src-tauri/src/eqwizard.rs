//! 本地 5 步 A/B 听感校准向导（逐字移植自 app/eq_wizard.py）。
//!
//! 显式标注：本地替代算法，不是厂商 AI_EQ。全程离线，无云端请求、无厂商 DLL、
//! 不写厂商存储，只产出一个 [-6, +6] dB 的 10 段 EQ 数组，供本地 /api/eq 使用。
use serde_json::{json, Value};

const FREQUENCIES_HZ: [i64; 10] = [63, 125, 250, 500, 1000, 2000, 4000, 6300, 8000, 16000];
const MIN_DB: f64 = -6.0;
const MAX_DB: f64 = 6.0;

const LABEL: &str = "本地替代算法，非厂商 AI_EQ";
const DISCLAIMER: &str = "本向导是本地 A/B 听感曲线的确定性替代算法，不是厂商 AI_EQ 或云端模型；\
全程离线计算，不上传音频或个人数据，不调用 /ai/*、厂商 DLL 或云服务。";
const ALGORITHM: &str = "deterministic-local-ab-weighting";

/// 单个 A/B 选项：确定性 10 段偏置向量（dB），来自常见频响倾向，与厂商云端模型无关。
struct Opt {
    id: &'static str,
    label: &'static str,
    bands: [f64; 10],
}

struct Step {
    id: &'static str,
    title: &'static str,
    question: &'static str,
    options: [Opt; 4],
}

static STEPS: [Step; 5] = [
    Step {
        id: "bass",
        title: "低频量感 A/B",
        question: "在 63–250 Hz 试听中，哪一段更接近你的听感偏好？",
        options: [
            Opt {
                id: "lean",
                label: "收紧低频（A）",
                bands: [-2.0, -1.5, -0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            },
            Opt {
                id: "flat",
                label: "原音平衡（B）",
                bands: [0.0; 10],
            },
            Opt {
                id: "warm",
                label: "温暖厚实（C）",
                bands: [2.0, 1.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            },
            Opt {
                id: "deep",
                label: "强调下潜（D）",
                bands: [3.5, 2.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            },
        ],
    },
    Step {
        id: "midrange",
        title: "中频人声 A/B",
        question: "在 250–1000 Hz 试听中，人声与乐器主体应如何调整？",
        options: [
            Opt {
                id: "recess",
                label: "后退、减少遮蔽",
                bands: [0.0, 0.0, -1.0, -1.5, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            },
            Opt {
                id: "neutral",
                label: "保持自然",
                bands: [0.0; 10],
            },
            Opt {
                id: "present",
                label: "人声更靠前",
                bands: [0.0, 0.0, 0.5, 1.0, 1.5, 0.5, 0.0, 0.0, 0.0, 0.0],
            },
            Opt {
                id: "full",
                label: "中频饱满",
                bands: [0.0, 0.0, 1.0, 2.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            },
        ],
    },
    Step {
        id: "presence",
        title: "临场感 A/B",
        question: "在 1–4 kHz 试听中，清晰度与齿音之间你更偏向哪侧？",
        options: [
            Opt {
                id: "smooth",
                label: "柔和不刺耳",
                bands: [0.0, 0.0, 0.0, 0.0, -0.5, -1.5, -1.5, 0.0, 0.0, 0.0],
            },
            Opt {
                id: "neutral",
                label: "保持自然",
                bands: [0.0; 10],
            },
            Opt {
                id: "clear",
                label: "提升细节",
                bands: [0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 1.0, 0.0, 0.0, 0.0],
            },
            Opt {
                id: "crisp",
                label: "鲜明通透",
                bands: [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 0.5, 0.0, 0.0],
            },
        ],
    },
    Step {
        id: "treble",
        title: "高频空气感 A/B",
        question: "在 4–16 kHz 试听中，高频延伸如何取舍？",
        options: [
            Opt {
                id: "soft",
                label: "压低亮度和齿音",
                bands: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.5, -2.0, -2.0, -1.5],
            },
            Opt {
                id: "neutral",
                label: "保持自然",
                bands: [0.0; 10],
            },
            Opt {
                id: "air",
                label: "增加空气感",
                bands: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.5, 2.0],
            },
            Opt {
                id: "bright",
                label: "明亮开阔",
                bands: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.5, 2.0, 2.5, 3.0],
            },
        ],
    },
    Step {
        id: "listening",
        title: "整体听感补偿 A/B",
        question: "长时间聆听时，希望曲线整体偏向哪种补偿？",
        options: [
            Opt {
                id: "relaxed",
                label: "柔和耐听（轻 V 型反向）",
                bands: [-0.5, -0.5, 0.0, 0.5, 0.5, 0.0, -0.5, -0.5, -1.0, -1.0],
            },
            Opt {
                id: "balanced",
                label: "平直无额外补偿",
                bands: [0.0; 10],
            },
            Opt {
                id: "vshape",
                label: "轻微 V 型（低频+高频）",
                bands: [1.0, 0.5, 0.0, -0.5, -0.5, 0.0, 0.5, 1.0, 1.0, 1.0],
            },
            Opt {
                id: "loudness",
                label: "小音量补偿",
                bands: [1.5, 1.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 0.5, 0.0],
            },
        ],
    },
];

/// Python `max(0.2, min(1.5, gain))` 的等价实现（NaN 与 Python 一样收敛到 1.5）。
fn clamp_gain(gain: f64) -> f64 {
    let hi = if gain < 1.5 { gain } else { 1.5 };
    if hi < 0.2 {
        0.2
    } else {
        hi
    }
}

/// Python `round(x, 2)` 的等价实现。
///
/// 不能写成 `(x * 100.0).round() / 100.0`：`x * 100.0` 会引入新的二进制误差
/// （例如 -0.355 → -35.50000000000001 → -0.36），而 Python 的 `round()` 是对
/// 原始 double 的真实十进制值做正确舍入（-0.355 → -0.35）。`{:.2}` 的格式化
/// 同样是「按真实值 + 半分到偶」舍入，因此这里用格式化再解析回来，逐位对齐。
fn round2(x: f64) -> f64 {
    format!("{:.2}", x).parse::<f64>().unwrap_or(x)
}

fn option_json(o: &Opt) -> Value {
    json!({"id": o.id, "label": o.label, "bands": o.bands})
}

fn step_json(s: &Step) -> Value {
    json!({
        "id": s.id,
        "title": s.title,
        "question": s.question,
        "options": s.options.iter().map(option_json).collect::<Vec<_>>(),
    })
}

/// GET /api/eqwizard：向导元数据（与 Python `steps_metadata()` 逐字段一致）。
pub fn steps_metadata() -> Value {
    json!({
        "ok": true,
        "label": LABEL,
        "disclaimer": DISCLAIMER,
        "local_only": true,
        "no_cloud_upload": true,
        "vendor_ai_eq": false,
        "algorithm": ALGORITHM,
        "band_count": 10,
        "frequencies_hz": FREQUENCIES_HZ,
        "range_db": [MIN_DB, MAX_DB],
        "steps": STEPS.iter().map(step_json).collect::<Vec<_>>(),
    })
}

/// POST /api/eqwizard：把 A/B 选择映射为钳制后的 10 段 dB 数组与说明文字。
pub fn recommend(answers: &Value, gain: f64) -> Result<Value, String> {
    let map = match answers {
        Value::Object(m) => m,
        // Python 侧 `b.get("answers") or {}`：缺省/None 视作空对象，随后按「未完成任何一步」报错。
        Value::Null => return Err("请至少完成一步 A/B 选择".to_string()),
        _ => return Err("answers 必须是对象".to_string()),
    };

    let mut unknown: Vec<&str> = map
        .keys()
        .filter(|k| !STEPS.iter().any(|s| s.id == k.as_str()))
        .map(String::as_str)
        .collect();
    unknown.sort_unstable();
    if !unknown.is_empty() {
        return Err(format!("未知校准步骤: {}", unknown.join(", ")));
    }

    let scale = clamp_gain(gain);
    let mut total = [0.0f64; 10];
    let mut chosen: Vec<Value> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    for step in STEPS.iter() {
        let raw = match map.get(step.id) {
            Some(v) => v,
            None => continue,
        };
        // JSON null 在 Python 里就是 None，等价于「这一步没选」。
        if raw.is_null() {
            continue;
        }
        let aid = match raw {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let opt = match step.options.iter().find(|o| o.id == aid) {
            Some(o) => o,
            None => return Err(format!("{}: 未知选项 {}", step.id, aid)),
        };
        chosen.push(json!({
            "step": step.id,
            "title": step.title,
            "option": opt.id,
            "label": opt.label,
        }));
        for (i, v) in opt.bands.iter().enumerate() {
            total[i] += v * scale;
        }
        notes.push(format!("{}={}", step.title, opt.label));
    }

    if chosen.is_empty() {
        return Err("请至少完成一步 A/B 选择".to_string());
    }

    // 相邻频段做轻度平滑：可听但不产生窄共振峰；两端轻微收敛。
    let mut smoothed = [0.0f64; 10];
    smoothed[0] = total[0] * 0.85 + total[1] * 0.15;
    for i in 1..9 {
        smoothed[i] = total[i - 1] * 0.15 + total[i] * 0.70 + total[i + 1] * 0.15;
    }
    smoothed[9] = total[8] * 0.15 + total[9] * 0.85;

    let bands: Vec<f64> = smoothed
        .iter()
        .map(|x| round2(x.clamp(MIN_DB, MAX_DB)))
        // 近零值归零，避免听不见的直流偏置。
        .map(|x| if x.abs() < 0.05 { 0.0 } else { x })
        .collect();

    let explanation = format!(
        "本地替代算法根据 {} 步 A/B 选择线性叠加并平滑频段偏置，输出 10 段 [-6,+6] dB 建议值：{}。\
它不是厂商 AI_EQ，也未调用任何云端接口或厂商 DLL。",
        chosen.len(),
        notes.join("；")
    );

    Ok(json!({
        "ok": true,
        "label": LABEL,
        "disclaimer": DISCLAIMER,
        "local_only": true,
        "no_cloud_upload": true,
        "vendor_ai_eq": false,
        "algorithm": ALGORITHM,
        "frequencies_hz": FREQUENCIES_HZ,
        "range_db": [MIN_DB, MAX_DB],
        "answers": chosen,
        "bands": bands,
        "explanation": explanation,
    }))
}

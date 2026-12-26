# -*- coding: utf-8 -*-
"""从旧版 DAILING Audio Center 的 18 语言 XAML 生成运行时 i18n.json。

用法：python scripts/gen_i18n.py [语言资源根目录] [输出路径]
默认读取 D:\\DAILING\\UI\\Resources\\Language，写入 app/data/i18n.json。
生成文件含 18 种语言的厂商原始键（357 键/语言）及本应用 ui.* 页面文案。
"""
import json
import os
import pathlib
import re
import sys

DEFAULT_SRC = r"D:\DAILING\UI\Resources\Language"
HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_OUT = os.path.normpath(os.path.join(HERE, "..", "app", "data", "i18n.json"))

KEY_RE = re.compile(r'<sys:String\s+x:Key="([^"]+)">(.*?)</sys:String>', re.S)

# 28 个 ui.* 键 × 18 语言；非 zh-CN 从旧版 357 键中可映射的优先取官方译文，
# 其余为本应用新增文案的本地化。
UI_TABLE = {
    "ui.nav.overview": {
        "zh-CN": "概览", "zh-TW": "概覽", "en-US": "Overview", "ja-JP": "概要",
        "ko-KR": "개요", "de-DE": "Übersicht", "fr-FR": "Aperçu", "es-ES": "Resumen",
        "it-IT": "Panoramica", "pt-PT": "Visão geral", "nl-NL": "Overzicht",
        "sv-SE": "Översikt", "da-DK": "Oversigt", "ru-RU": "Обзор", "ua-UA": "Огляд",
        "tr-TR": "Genel bakış", "th-TH": "ภาพรวม", "id-ID": "Ringkasan",
    },
    "ui.nav.enhance": {
        "zh-CN": "增强", "zh-TW": "增強", "en-US": "Enhancement", "ja-JP": "強化",
        "ko-KR": "향상", "de-DE": "Verbesserung", "fr-FR": "Amélioration", "es-ES": "Mejora",
        "it-IT": "Miglioramento", "pt-PT": "Melhoria", "nl-NL": "Verbetering",
        "sv-SE": "Förbättring", "da-DK": "Forbedring", "ru-RU": "Улучшение", "ua-UA": "Покращення",
        "tr-TR": "Geliştirme", "th-TH": "การปรับปรุง", "id-ID": "Peningkatan",
    },
    "ui.nav.equalizer": {
        "zh-CN": "均衡器", "zh-TW": "等化器", "en-US": "Equalizer", "ja-JP": "イコライザー",
        "ko-KR": "이퀄라이저", "de-DE": "Equalizer", "fr-FR": "Égaliseur", "es-ES": "Ecualizador",
        "it-IT": "Equalizzatore", "pt-PT": "Equalizador", "nl-NL": "Equalizer",
        "sv-SE": "Equalizer", "da-DK": "Equalizer", "ru-RU": "Эквалайзер", "ua-UA": "Еквалайзер",
        "tr-TR": "Ekolayzer", "th-TH": "อีควอไลเซอร์", "id-ID": "Ekualiser",
    },
    "ui.nav.devices": {
        "zh-CN": "设备", "zh-TW": "裝置", "en-US": "Devices", "ja-JP": "デバイス",
        "ko-KR": "장치", "de-DE": "Geräte", "fr-FR": "Appareils", "es-ES": "Dispositivos",
        "it-IT": "Dispositivi", "pt-PT": "Dispositivos", "nl-NL": "Apparaten",
        "sv-SE": "Enheter", "da-DK": "Enheder", "ru-RU": "Устройства", "ua-UA": "Пристрої",
        "tr-TR": "Cihazlar", "th-TH": "อุปกรณ์", "id-ID": "Perangkat",
    },
    "ui.nav.profiles": {
        "zh-CN": "配置档", "zh-TW": "設定檔", "en-US": "Profiles", "ja-JP": "プロファイル",
        "ko-KR": "프로필", "de-DE": "Profile", "fr-FR": "Profils", "es-ES": "Perfiles",
        "it-IT": "Profili", "pt-PT": "Perfis", "nl-NL": "Profielen",
        "sv-SE": "Profiler", "da-DK": "Profiler", "ru-RU": "Профили", "ua-UA": "Профілі",
        "tr-TR": "Profiller", "th-TH": "โปรไฟล์", "id-ID": "Profil",
    },
    "ui.nav.catalog": {
        "zh-CN": "参数库", "zh-TW": "參數庫", "en-US": "Parameter Catalog", "ja-JP": "パラメータ一覧",
        "ko-KR": "매개변수 목록", "de-DE": "Parameterkatalog", "fr-FR": "Catalogue de paramètres",
        "es-ES": "Catálogo de parámetros", "it-IT": "Catalogo parametri", "pt-PT": "Catálogo de parâmetros",
        "nl-NL": "Parametercatalogus", "sv-SE": "Parameterkatalog", "da-DK": "Parameterkatalog",
        "ru-RU": "Каталог параметров", "ua-UA": "Каталог параметрів", "tr-TR": "Parametre kataloğu",
        "th-TH": "รายการพารามิเตอร์", "id-ID": "Katalog parameter",
    },
    "ui.nav.about": {
        "zh-CN": "关于", "zh-TW": "關於", "en-US": "About", "ja-JP": "情報",
        "ko-KR": "정보", "de-DE": "Info", "fr-FR": "À propos", "es-ES": "Acerca de",
        "it-IT": "Informazioni", "pt-PT": "Sobre", "nl-NL": "Over",
        "sv-SE": "Om", "da-DK": "Om", "ru-RU": "О программе", "ua-UA": "Про програму",
        "tr-TR": "Hakkında", "th-TH": "เกี่ยวกับ", "id-ID": "Tentang",
    },
    "ui.btn.refresh": {
        "zh-CN": "刷新", "zh-TW": "重新整理", "en-US": "Refresh", "ja-JP": "更新",
        "ko-KR": "새로 고침", "de-DE": "Aktualisieren", "fr-FR": "Actualiser", "es-ES": "Actualizar",
        "it-IT": "Aggiorna", "pt-PT": "Atualizar", "nl-NL": "Vernieuwen",
        "sv-SE": "Uppdatera", "da-DK": "Opdater", "ru-RU": "Обновить", "ua-UA": "Оновити",
        "tr-TR": "Yenile", "th-TH": "รีเฟรช", "id-ID": "Segarkan",
    },
    "ui.btn.save": {
        "zh-CN": "保存", "zh-TW": "儲存", "en-US": "Save", "ja-JP": "保存",
        "ko-KR": "저장", "de-DE": "Speichern", "fr-FR": "Enregistrer", "es-ES": "Guardar",
        "it-IT": "Salva", "pt-PT": "Guardar", "nl-NL": "Opslaan",
        "sv-SE": "Spara", "da-DK": "Gem", "ru-RU": "Сохранить", "ua-UA": "Зберегти",
        "tr-TR": "Kaydet", "th-TH": "บันทึก", "id-ID": "Simpan",
    },
    "ui.btn.apply": {
        "zh-CN": "应用", "zh-TW": "套用", "en-US": "Apply", "ja-JP": "適用",
        "ko-KR": "적용", "de-DE": "Anwenden", "fr-FR": "Appliquer", "es-ES": "Aplicar",
        "it-IT": "Applica", "pt-PT": "Aplicar", "nl-NL": "Toepassen",
        "sv-SE": "Använd", "da-DK": "Anvend", "ru-RU": "Применить", "ua-UA": "Застосувати",
        "tr-TR": "Uygula", "th-TH": "ใช้", "id-ID": "Terapkan",
    },
    "ui.btn.delete": {
        "zh-CN": "删除", "zh-TW": "刪除", "en-US": "Delete", "ja-JP": "削除",
        "ko-KR": "삭제", "de-DE": "Löschen", "fr-FR": "Supprimer", "es-ES": "Eliminar",
        "it-IT": "Elimina", "pt-PT": "Eliminar", "nl-NL": "Verwijderen",
        "sv-SE": "Ta bort", "da-DK": "Slet", "ru-RU": "Удалить", "ua-UA": "Видалити",
        "tr-TR": "Sil", "th-TH": "ลบ", "id-ID": "Hapus",
    },
    "ui.btn.reset": {
        "zh-CN": "全部归零", "zh-TW": "全部歸零", "en-US": "Reset All", "ja-JP": "すべてゼロに",
        "ko-KR": "모두 초기화", "de-DE": "Alle zurücksetzen", "fr-FR": "Tout réinitialiser",
        "es-ES": "Restablecer todo", "it-IT": "Reimposta tutto", "pt-PT": "Redefinir tudo",
        "nl-NL": "Alles herstellen", "sv-SE": "Återställ alla", "da-DK": "Nulstil alle",
        "ru-RU": "Сбросить всё", "ua-UA": "Скинути все", "tr-TR": "Tümünü sıfırla",
        "th-TH": "รีเซ็ตทั้งหมด", "id-ID": "Atur ulang semua",
    },
    "ui.btn.enable": {
        "zh-CN": "启用", "zh-TW": "啟用", "en-US": "Enable", "ja-JP": "有効にする",
        "ko-KR": "사용", "de-DE": "Aktivieren", "fr-FR": "Activer", "es-ES": "Activar",
        "it-IT": "Attiva", "pt-PT": "Ativar", "nl-NL": "Inschakelen",
        "sv-SE": "Aktivera", "da-DK": "Aktivér", "ru-RU": "Включить", "ua-UA": "Увімкнути",
        "tr-TR": "Etkinleştir", "th-TH": "เปิดใช้งาน", "id-ID": "Aktifkan",
    },
    "ui.btn.disable": {
        "zh-CN": "禁用", "zh-TW": "停用", "en-US": "Disable", "ja-JP": "無効にする",
        "ko-KR": "사용 안 함", "de-DE": "Deaktivieren", "fr-FR": "Désactiver", "es-ES": "Desactivar",
        "it-IT": "Disattiva", "pt-PT": "Desativar", "nl-NL": "Uitschakelen",
        "sv-SE": "Inaktivera", "da-DK": "Deaktivér", "ru-RU": "Отключить", "ua-UA": "Вимкнути",
        "tr-TR": "Devre dışı bırak", "th-TH": "ปิดใช้งาน", "id-ID": "Nonaktifkan",
    },
    "ui.btn.export": {
        "zh-CN": "导出", "zh-TW": "匯出", "en-US": "Export", "ja-JP": "エクスポート",
        "ko-KR": "내보내기", "de-DE": "Exportieren", "fr-FR": "Exporter", "es-ES": "Exportar",
        "it-IT": "Esporta", "pt-PT": "Exportar", "nl-NL": "Exporteren",
        "sv-SE": "Exportera", "da-DK": "Eksportér", "ru-RU": "Экспорт", "ua-UA": "Експорт",
        "tr-TR": "Dışa aktar", "th-TH": "ส่งออก", "id-ID": "Ekspor",
    },
    "ui.btn.import": {
        "zh-CN": "导入", "zh-TW": "匯入", "en-US": "Import", "ja-JP": "インポート",
        "ko-KR": "가져오기", "de-DE": "Importieren", "fr-FR": "Importer", "es-ES": "Importar",
        "it-IT": "Importa", "pt-PT": "Importar", "nl-NL": "Importeren",
        "sv-SE": "Importera", "da-DK": "Importér", "ru-RU": "Импорт", "ua-UA": "Імпорт",
        "tr-TR": "İçe aktar", "th-TH": "นำเข้า", "id-ID": "Impor",
    },
    "ui.status.connected": {
        "zh-CN": "已连接", "zh-TW": "已連線", "en-US": "Connected", "ja-JP": "接続済み",
        "ko-KR": "연결됨", "de-DE": "Verbunden", "fr-FR": "Connecté", "es-ES": "Conectado",
        "it-IT": "Connesso", "pt-PT": "Ligado", "nl-NL": "Verbonden",
        "sv-SE": "Ansluten", "da-DK": "Forbundet", "ru-RU": "Подключено", "ua-UA": "Підключено",
        "tr-TR": "Bağlı", "th-TH": "เชื่อมต่อแล้ว", "id-ID": "Terhubung",
    },
    "ui.state.active": {
        "zh-CN": "活动", "zh-TW": "作用中", "en-US": "Active", "ja-JP": "アクティブ",
        "ko-KR": "활성", "de-DE": "Aktiv", "fr-FR": "Actif", "es-ES": "Activo",
        "it-IT": "Attivo", "pt-PT": "Ativo", "nl-NL": "Actief",
        "sv-SE": "Aktiv", "da-DK": "Aktiv", "ru-RU": "Активно", "ua-UA": "Активно",
        "tr-TR": "Etkin", "th-TH": "ใช้งานอยู่", "id-ID": "Aktif",
    },
    "ui.state.default": {
        "zh-CN": "默认", "zh-TW": "預設", "en-US": "Default", "ja-JP": "既定",
        "ko-KR": "기본값", "de-DE": "Standard", "fr-FR": "Par défaut", "es-ES": "Predeterminado",
        "it-IT": "Predefinito", "pt-PT": "Predefinição", "nl-NL": "Standaard",
        "sv-SE": "Standard", "da-DK": "Standard", "ru-RU": "По умолчанию", "ua-UA": "За замовчуванням",
        "tr-TR": "Varsayılan", "th-TH": "ค่าเริ่มต้น", "id-ID": "Bawaan",
    },
    "ui.state.muted": {
        "zh-CN": "已静音", "zh-TW": "已靜音", "en-US": "Muted", "ja-JP": "ミュート中",
        "ko-KR": "음소거", "de-DE": "Stumm", "fr-FR": "En sourdine", "es-ES": "Silenciado",
        "it-IT": "Disattivato", "pt-PT": "Silenciado", "nl-NL": "Gedempt",
        "sv-SE": "Ljudlös", "da-DK": "Lydløs", "ru-RU": "Без звука", "ua-UA": "Без звуку",
        "tr-TR": "Sessize alındı", "th-TH": "ปิดเสียง", "id-ID": "Dibisukan",
    },
    "ui.state.unmuted": {
        "zh-CN": "未静音", "zh-TW": "未靜音", "en-US": "Unmuted", "ja-JP": "ミュート解除",
        "ko-KR": "음소거 해제", "de-DE": "Nicht stumm", "fr-FR": "Non sourdine", "es-ES": "No silenciado",
        "it-IT": "Attivo", "pt-PT": "Não silenciado", "nl-NL": "Niet gedempt",
        "sv-SE": "Ej ljudlös", "da-DK": "Ikke lydløs", "ru-RU": "Звук включён", "ua-UA": "Звук увімкнено",
        "tr-TR": "Ses açık", "th-TH": "เปิดเสียง", "id-ID": "Tidak dibisukan",
    },
}

# 本应用页面 h1/h2 文案：key -> (zh-CN, en-US)
PAGE_STRINGS = {
    "ui.page.overview": ("概览", "Overview"),
    "ui.page.enhance": ("增强", "Enhancement"),
    "ui.page.equalizer": ("均衡器", "Equalizer"),
    "ui.page.devices": ("设备", "Devices"),
    "ui.page.profiles": ("配置档", "Profiles"),
    "ui.page.catalog": ("参数库", "Parameter Catalog"),
    "ui.page.about": ("关于", "About"),
    "ui.h1.gain": ("当前强度", "Current Gain"),
    "ui.h2.output_gain": ("输出强度", "Output Gain"),
    "ui.h2.pop_suppression": ("爆音抑制", "Pop Suppression"),
    "ui.h2.bypass": ("恢复原音", "Bypass"),
    "ui.h2.eq_presets": ("EQ 预设", "EQ Presets"),
    "ui.h2.driver_channels": ("驱动与声道", "Driver & Channels"),
    "ui.h2.output_devices": ("输出设备", "Output Devices"),
    "ui.h2.endpoint_control": ("端点控制", "Endpoint Control"),
    "ui.h2.endpoint_order": ("端点列表显示与排序", "Endpoint Visibility & Order"),
    "ui.h2.firmware": ("固件更新（只读校验）", "Firmware Update (Read-only Check)"),
    "ui.h2.device_info": ("装置设置及信息", "Device Settings & Info"),
    "ui.h2.user_profiles": ("自定义配置档", "Custom Profiles"),
    "ui.h2.autoswitch": ("串联游戏自动切换", "Game Auto-Switch"),
    "ui.h2.scenes": ("场景档位", "Scene Profiles"),
    "ui.h2.module_matrix": ("模块矩阵", "Module Matrix"),
    "ui.h2.vendor_store": ("厂商效果存储", "Vendor Effect Store"),
    "ui.h2.vendor_direct": ("厂商参数直写", "Direct Vendor Properties"),
    "ui.h2.effect_modules": ("效果模块", "Effect Modules"),
    "ui.h2.hub_only": ("HUB 1.0.20 新功能", "HUB 1.0.20 Features"),
    "ui.h2.led_table": ("LED 灯效色表", "LED Color Table"),
}


def load_locale(root, loc):
    d = {}
    for path in sorted((root / loc).rglob("*.xaml")):
        text = path.read_text(encoding="utf-8-sig", errors="replace")
        d.update(dict(KEY_RE.findall(text)))
    return {k: re.sub(r"\s+", " ", v).strip() for k, v in d.items()}


def main():
    root = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_SRC
    out = sys.argv[2] if len(sys.argv) > 2 else DEFAULT_OUT
    out = os.path.abspath(out)
    root = pathlib.Path(os.path.abspath(root))
    locales = sorted(p.name for p in os.scandir(root) if p.is_dir())
    display = json.load(open(os.path.join(root, "LanguageDisplayName.json"), encoding="utf-8-sig"))
    strings = {loc: load_locale(root, loc) for loc in locales}
    ui = {}
    for loc in locales:
        merged = {}
        for key, values in UI_TABLE.items():
            merged[key] = values.get(loc) or values["en-US"]
        for key, (zh, en) in PAGE_STRINGS.items():
            merged[key] = zh if loc == "zh-CN" else en
        ui[loc] = merged
    payload = {
        "locales": locales,
        "displayNames": display,
        "strings": strings,
        "ui": ui,
    }
    os.makedirs(os.path.dirname(out), exist_ok=True)
    tmp = out + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(payload, f, ensure_ascii=False, indent=1, sort_keys=True)
    os.replace(tmp, out)
    counts = [len(strings[loc]) for loc in locales]
    print("GEN_I18N_OK locales=%d vendor_keys=%d..%d ui_keys=%d bytes=%d" %
          (len(locales), min(counts), max(counts), len(ui["zh-CN"]), os.path.getsize(out)))


if __name__ == "__main__":
    main()

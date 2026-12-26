# -*- coding: utf-8 -*-
"""从旧版 DAILING Audio Center 的 18 语言 XAML 生成运行时 i18n.json。

用法：python scripts/gen_i18n.py [语言资源根目录] [输出路径]
      python scripts/gen_i18n.py 输出路径（单个 .json 参数，根目录取默认值）
      python scripts/gen_i18n.py --offline [输出路径]
在线模式默认读取 D:\\DAILING\\UI\\Resources\\Language，写入 app/data/i18n.json。
生成文件含 18 种语言的厂商原始键（357 键/语言）及本应用 ui.* 页面文案。
离线模式不访问厂商目录，只用本脚本内置常量生成同构 payload：
locales / displayNames / ui 与在线模式一致，strings 仅 en-US 为 EN_VENDOR_FIX，其余为空。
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

# UI_TABLE 覆盖本应用页面文案 × 18 语言；非 zh-CN 从旧版 357 键中可映射的优先取官方译文，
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
    'ui.nav.ariaLabel': {'zh-CN': '主导航', 'en-US': 'Main navigation', 'ja-JP': 'メインナビゲーション'},
    'ui.nav.console': {'zh-CN': '控制台', 'en-US': 'Console', 'ja-JP': 'コンソール'},
    'ui.status.waitingBackend': {'zh-CN': '等待后端', 'en-US': 'Waiting for backend', 'ja-JP': 'バックエンド待機中'},
    'ui.status.backendConnected': {'zh-CN': '后端已连接', 'en-US': 'Backend connected', 'ja-JP': 'バックエンド接続済み'},
    'ui.topbar.currentDevice': {'zh-CN': '当前设备', 'en-US': 'Current Device', 'ja-JP': '現在のデバイス'},
    'ui.topbar.detecting': {'zh-CN': '正在检测…', 'en-US': 'Detecting…', 'ja-JP': '検出中…'},
    'ui.lang.switcher': {'zh-CN': '界面语言', 'en-US': 'Interface language', 'ja-JP': '表示言語'},
    'ui.status.connecting': {'zh-CN': '连接中', 'en-US': 'Connecting', 'ja-JP': '接続中'},
    'ui.status.disconnected': {'zh-CN': '未连接', 'en-US': 'Disconnected', 'ja-JP': '未接続'},
    'ui.status.deviceOnline48k': {'zh-CN': '设备在线 · 48 kHz 链路', 'en-US': 'Device online · 48 kHz link', 'ja-JP': 'デバイス接続中 · 48 kHz リンク'},
    'ui.status.deviceOffline': {'zh-CN': '设备未连接', 'en-US': 'Device disconnected', 'ja-JP': 'デバイス未接続'},
    'ui.page.overview.desc': {'zh-CN': '耳机输出链路、实时增益与运行健康度。', 'en-US': 'Headphone output path, real-time gain, and runtime health.', 'ja-JP': 'ヘッドホン出力経路、リアルタイムゲイン、動作ステータス。'},
    'ui.status.localService': {'zh-CN': '本地服务', 'en-US': 'Local Service', 'ja-JP': 'ローカルサービス'},
    'ui.overview.gain.desc': {'zh-CN': '实时作用于耳机输出，100% 为基准电平。', 'en-US': 'Applied to headphone output in real time; 100% is the baseline level.', 'ja-JP': 'ヘッドホン出力にリアルタイム適用。100% が基準レベルです。'},
    'ui.status.enhancing': {'zh-CN': '增强中', 'en-US': 'Enhancing', 'ja-JP': '強化中'},
    'ui.status.bypass': {'zh-CN': '直通', 'en-US': 'Pass-through', 'ja-JP': 'パススルー'},
    'ui.status.loading': {'zh-CN': '读取中', 'en-US': 'Loading', 'ja-JP': '読み込み中'},
    'ui.overview.device.detecting': {'zh-CN': '正在检测设备…', 'en-US': 'Detecting device…', 'ja-JP': 'デバイスを検出中…'},
    'ui.overview.device.waiting': {'zh-CN': '等待后端状态', 'en-US': 'Waiting for backend status', 'ja-JP': 'バックエンドの状態を待機中'},
    'ui.overview.device.windows': {'zh-CN': 'Windows 输出终点', 'en-US': 'Windows output endpoint', 'ja-JP': 'Windows 出力エンドポイント'},
    'ui.status.waitingAudioDevice': {'zh-CN': '等待音频设备上线', 'en-US': 'Waiting for audio device', 'ja-JP': 'オーディオデバイスの接続を待機中'},
    'ui.spec.rate': {'zh-CN': '采样率', 'en-US': 'Sample Rate', 'ja-JP': 'サンプルレート'},
    'ui.spec.channels': {'zh-CN': '声道', 'en-US': 'Channels', 'ja-JP': 'チャネル'},
    'ui.spec.drc': {'zh-CN': '爆音抑制', 'en-US': 'Pop Suppression', 'ja-JP': 'ポップノイズ抑制'},
    'ui.stat.callbacks': {'zh-CN': '音频回调', 'en-US': 'Audio Callbacks', 'ja-JP': 'オーディオコールバック'},
    'ui.stat.faults': {'zh-CN': '故障计数', 'en-US': 'Fault Count', 'ja-JP': 'フォルト数'},
    'ui.stat.maxCallback': {'zh-CN': '最大回调耗时', 'en-US': 'Max Callback Time', 'ja-JP': '最大コールバック時間'},
    'ui.overview.presets.title': {'zh-CN': '预设方案', 'en-US': 'Preset Schemes', 'ja-JP': 'プリセット'},
    'ui.overview.presets.desc': {'zh-CN': '一键写入增益、爆音抑制与均衡器参数。', 'en-US': 'Apply gain, pop suppression, and equalizer parameters in one click.', 'ja-JP': 'ゲイン、ポップノイズ抑制、イコライザーの設定をワンクリックで適用します。'},
    'ui.status.loadingLocalPresets': {'zh-CN': '正在读取本地预设…', 'en-US': 'Loading local presets…', 'ja-JP': 'ローカルプリセットを読み込み中…'},
    'ui.preset.empty': {'zh-CN': '后端未返回预设。', 'en-US': 'No presets returned by the backend.', 'ja-JP': 'バックエンドからプリセットが返されませんでした。'},
    'ui.preset.readFailed': {'zh-CN': '预设读取失败。', 'en-US': 'Failed to load presets.', 'ja-JP': 'プリセットの読み込みに失敗しました。'},
    'ui.preset.retry': {'zh-CN': '重试', 'en-US': 'Retry', 'ja-JP': '再試行'},
    'ui.error.timeout': {'zh-CN': '请求超时，请确认本地后端正在运行。', 'en-US': 'Request timed out. Make sure the local backend is running.', 'ja-JP': 'リクエストがタイムアウトしました。ローカルバックエンドが起動しているか確認してください。'},
    'ui.error.backendUnreachable': {'zh-CN': '无法连接本地后端 127.0.0.1:8737。', 'en-US': 'Cannot reach local backend at 127.0.0.1:8737.', 'ja-JP': 'ローカルバックエンド 127.0.0.1:8737 に接続できません。'},
    'ui.error.unknown': {'zh-CN': '未知错误。', 'en-US': 'Unknown error.', 'ja-JP': '不明なエラー。'},
    'ui.error.requestFailed': {'zh-CN': '请求失败：', 'en-US': 'Request failed: ', 'ja-JP': 'リクエスト失敗：'},
    'ui.toast.close': {'zh-CN': '关闭提示', 'en-US': 'Dismiss notification', 'ja-JP': '通知を閉じる'},
    'ui.toast.actionFailed': {'zh-CN': '失败', 'en-US': 'failed', 'ja-JP': 'に失敗しました'},
    'ui.toast.syncFailed': {'zh-CN': '状态同步失败', 'en-US': 'Status sync failed', 'ja-JP': 'ステータス同期に失敗しました'},
    'ui.status.noDevice': {'zh-CN': '未检测到设备', 'en-US': 'No device detected', 'ja-JP': 'デバイス未検出'},
    'ui.status.backendUnavailable': {'zh-CN': '后端不可用', 'en-US': 'Backend unavailable', 'ja-JP': 'バックエンド利用不可'},
    'ui.error.statusRead': {'zh-CN': '无法读取 /api/status', 'en-US': 'Unable to read /api/status', 'ja-JP': '/api/status を読み取れません'},
    'ui.gain.original': {'zh-CN': '原声输出', 'en-US': 'Original Output', 'ja-JP': '原音出力'},
    'ui.gain.light': {'zh-CN': '轻度增强', 'en-US': 'Light Enhancement', 'ja-JP': '軽度強化'},
    'ui.gain.standard': {'zh-CN': '标准增强', 'en-US': 'Standard Enhancement', 'ja-JP': '標準強化'},
    'ui.gain.strong': {'zh-CN': '强力增强', 'en-US': 'Strong Enhancement', 'ja-JP': '強力強化'},
    'ui.gain.extreme': {'zh-CN': '极限增强', 'en-US': 'Extreme Enhancement', 'ja-JP': '最大強化'},
    'ui.drc.mode': {'zh-CN': '模式 {n}', 'en-US': 'Mode {n}', 'ja-JP': 'モード {n}'},
    'ui.drc.m1Title': {'zh-CN': '轻度压缩，保留动态', 'en-US': 'Light compression, preserves dynamics', 'ja-JP': '軽い圧縮、ダイナミクスを保持'},
    'ui.drc.m2Title': {'zh-CN': '中度压缩，平衡峰值与动态', 'en-US': 'Moderate compression, balances peaks and dynamics', 'ja-JP': '中程度の圧縮、ピークとダイナミクスのバランス'},
    'ui.drc.m3Title': {'zh-CN': '较强压缩，压低突发爆音', 'en-US': 'Strong compression, tames sudden peaks', 'ja-JP': 'やや強い圧縮、突発的なピークを抑える'},
    'ui.drc.m4Title': {'zh-CN': '最强压缩，优先防止削波', 'en-US': 'Strongest compression, prioritizes clipping prevention', 'ja-JP': '最強の圧縮、クリッピング防止を優先'},
    'ui.drc.desc1': {'zh-CN': '模式 1：轻度压缩，保留动态，仅压低突发峰值。', 'en-US': 'Mode 1: light compression, preserves dynamics, tames only sudden peaks.', 'ja-JP': 'モード 1：軽い圧縮でダイナミクスを保ち、突発ピークのみ抑えます。'},
    'ui.drc.desc2': {'zh-CN': '模式 2：中度压缩，平衡瞬态峰值与声音动态。', 'en-US': 'Mode 2: moderate compression, balances transient peaks with dynamics.', 'ja-JP': 'モード 2：中程度の圧縮で過渡ピークとダイナミクスを両立します。'},
    'ui.drc.desc3': {'zh-CN': '模式 3：较强压缩，明显压低突发爆音与削波。', 'en-US': 'Mode 3: strong compression, noticeably reduces sudden pops and clipping.', 'ja-JP': 'モード 3：強めの圧縮で突発ノイズやクリッピングを抑えます。'},
    'ui.drc.desc4': {'zh-CN': '模式 4：最强压缩，优先限制峰值，动态压缩最明显。', 'en-US': 'Mode 4: strongest compression, prioritizes peak limiting with the most obvious dynamics reduction.', 'ja-JP': 'モード 4：最強の圧縮でピーク制限を優先し、ダイナミクスへの影響が最も大きいです。'},
    'ui.drc.disclaimer': {'zh-CN': '压缩强度描述依据官方面板「模式 1–4」与 settings 位域推断；各模式具体阈值 / 压缩比 / 启动释放时间未在厂商配置中公开。', 'en-US': 'Compression strength is inferred from the vendor panel (Modes 1-4) and settings bitfield; exact threshold / ratio / attack / release values are not published in vendor configuration.', 'ja-JP': '圧縮強度は純正パネルの「モード 1–4」と settings ビットフィールドから推定しています。各モードのしきい値／圧縮比／アタック／リリースは純正設定に公開されていません。'},
    'ui.drc.modeHintActive': {'zh-CN': '当前模式 {n} 正在限制瞬态峰值；可点选模式 1–4 切换强度。', 'en-US': 'Mode {n} is limiting transient peaks; select Modes 1-4 to change strength.', 'ja-JP': 'モード {n} が過渡ピークを抑制中です。モード 1–4 で強さを切り替えられます。'},
    'ui.drc.modeHintIdle': {'zh-CN': '模式 1→4 压缩强度逐级提高；关闭开关时保留所选模式。', 'en-US': 'Compression strength increases from Mode 1 to 4; turning it off keeps the selected mode.', 'ja-JP': 'モード 1→4 で圧縮強度が段階的に増加します。オフにしても選択モードは保持されます。'},
    'ui.drc.modeHintClamped': {'zh-CN': '当前固件最高档曲线与模式 3 相同（code 5 与 code 4 回读均为 drc.mode=4）；模式 4 已选中但不会比模式 3 更强。', 'en-US': 'The current firmware uses the same top curve for Mode 3 and Mode 4 (both code 4 and code 5 read back as drc.mode=4); Mode 4 is selected but not stronger than Mode 3.', 'ja-JP': '現在のファームウェアではモード 3 と 4 が同じ最上位カーブです（code 4 / code 5 ともに drc.mode=4）。モード 4 を選択してもモード 3 より強くなりません。'},
    'ui.status.off': {'zh-CN': '已关闭', 'en-US': 'Off', 'ja-JP': 'オフ'},
    'ui.status.enabled': {'zh-CN': '已启用', 'en-US': 'Enabled', 'ja-JP': '有効'},
    'ui.status.notEnabled': {'zh-CN': '未启用', 'en-US': 'Disabled', 'ja-JP': '無効'},
    'ui.eq.bandGainAria': {'zh-CN': '{freq} 赫兹频段增益', 'en-US': '{freq} Hz band gain', 'ja-JP': '{freq} Hz バンドゲイン'},
    'ui.eq.bandNumberAria': {'zh-CN': '{freq} 赫兹数字增益', 'en-US': '{freq} Hz numeric gain', 'ja-JP': '{freq} Hz 数値ゲイン'},
    'ui.eq.flatCurve': {'zh-CN': '平坦曲线', 'en-US': 'Flat curve', 'ja-JP': 'フラットカーブ'},
    'ui.eq.peak': {'zh-CN': '峰值 {n} dB', 'en-US': 'Peak {n} dB', 'ja-JP': 'ピーク {n} dB'},
    'ui.action.eqUpdate': {'zh-CN': '均衡器更新', 'en-US': 'Equalizer update', 'ja-JP': 'イコライザー更新'},
    'ui.action.gain': {'zh-CN': '强度调整', 'en-US': 'Gain adjustment', 'ja-JP': 'ゲイン調整'},
    'ui.action.drcToggle': {'zh-CN': '爆音抑制切换', 'en-US': 'Pop Suppression toggle', 'ja-JP': 'ポップノイズ抑制の切り替え'},
    'ui.action.drcMode': {'zh-CN': '爆音抑制模式切换', 'en-US': 'Pop Suppression mode switch', 'ja-JP': 'ポップノイズ抑制モードの切り替え'},
    'ui.action.bypass': {'zh-CN': '原音旁路切换', 'en-US': 'Bypass toggle', 'ja-JP': 'バイパスの切り替え'},
    'ui.action.eqSwitch': {'zh-CN': '均衡器开关', 'en-US': 'Equalizer switch', 'ja-JP': 'イコライザーの切り替え'},
    'ui.enhance.desc': {'zh-CN': '调整强度、爆音抑制与原始音频旁路。', 'en-US': 'Adjust gain, pop suppression, and raw audio bypass.', 'ja-JP': 'ゲイン、ポップノイズ抑制、原音バイパスを調整します。'},
    'ui.enhance.liveHint': {'zh-CN': '实时预览 · 松手写入', 'en-US': 'Live preview · apply on release', 'ja-JP': 'リアルタイムプレビュー · 離して適用'},
    'ui.enhance.gainStep': {'zh-CN': '0–200%，以 0.5% 为步进。', 'en-US': '0–200% in 0.5% steps.', 'ja-JP': '0～200%、0.5% 刻み。'},
    'ui.enhance.gainAria': {'zh-CN': '输出强度百分比', 'en-US': 'Output gain percentage', 'ja-JP': '出力ゲインの割合'},
    'ui.enhance.gainNote': {'zh-CN': '拖动时界面实时响应，松开滑块后才提交到本地后端。高于 100% 会进一步放大信号。', 'en-US': 'The interface responds while dragging; changes are sent to the local backend on release. Above 100% the signal is amplified further.', 'ja-JP': 'ドラッグ中は表示が即時更新され、離した時点でローカルバックエンドに送信されます。100% を超えると信号がさらに増幅されます。'},
    'ui.enhance.drcDesc': {'zh-CN': '限制瞬态峰值，减少削波破音。', 'en-US': 'Limit transient peaks to reduce clipping and distortion.', 'ja-JP': '過渡的なピークを制限し、クリッピングや歪みを抑えます。'},
    'ui.enhance.drcEnable': {'zh-CN': '启用压缩保护', 'en-US': 'Enable compression protection', 'ja-JP': '圧縮保護を有効にする'},
    'ui.enhance.drcSub': {'zh-CN': '动态范围控制 DRC', 'en-US': 'Dynamic Range Control (DRC)', 'ja-JP': 'ダイナミックレンジ制御 (DRC)'},
    'ui.enhance.drcAria': {'zh-CN': '爆音抑制模式', 'en-US': 'Pop Suppression mode', 'ja-JP': 'ポップノイズ抑制モード'},
    'ui.enhance.bypassDesc': {'zh-CN': '旁路全部增强处理。', 'en-US': 'Bypass all enhancement processing.', 'ja-JP': 'すべての強化処理をバイパスします。'},
    'ui.enhance.bypassTitle': {'zh-CN': '音频旁路', 'en-US': 'Audio Bypass', 'ja-JP': 'オーディオバイパス'},
    'ui.enhance.bypassSub': {'zh-CN': '直接输出 APO 处理前的原声', 'en-US': 'Output raw audio before APO processing', 'ja-JP': 'APO 処理前の原音をそのまま出力'},
    'ui.enhance.current': {'zh-CN': '当前：', 'en-US': 'Current: ', 'ja-JP': '現在：'},
    'ui.bypass.chainOn': {'zh-CN': '增强链路已开启', 'en-US': 'Enhancement chain active', 'ja-JP': '強化チェーンが有効です'},
    'ui.bypass.active': {'zh-CN': '原音旁路生效', 'en-US': 'Raw audio bypass active', 'ja-JP': '原音バイパスが有効です'},
    'ui.bypass.original': {'zh-CN': '原音直通', 'en-US': 'Raw pass-through', 'ja-JP': '原音パススルー'},
    'ui.enhance.bypassNote': {'zh-CN': '开启后，增益、爆音抑制与均衡器暂时不参与输出。', 'en-US': 'When enabled, gain, pop suppression, and the equalizer are temporarily bypassed.', 'ja-JP': '有効にすると、ゲイン、ポップノイズ抑制、イコライザーは一時的に出力へ適用されません。'},
    'ui.eq.desc': {'zh-CN': '每段 −6 dB 至 +6 dB，松手后写入后端。', 'en-US': '−6 dB to +6 dB per band; written to the backend on release.', 'ja-JP': '各バンド −6 dB ～ +6 dB。離した時点でバックエンドへ書き込みます。'},
    'ui.eq.enable': {'zh-CN': '启用 EQ', 'en-US': 'Enable EQ', 'ja-JP': 'EQ を有効にする'},
    'ui.eq.enableSub': {'zh-CN': '关闭时保留曲线参数', 'en-US': 'Curve parameters are kept when disabled', 'ja-JP': 'オフにしてもカーブ設定は保持されます'},
    'ui.eq.freqResponse': {'zh-CN': '频率响应', 'en-US': 'Frequency Response', 'ja-JP': '周波数特性'},
    'ui.eq.presetDesc': {'zh-CN': '保存当前 10 段曲线；同名保存直接覆盖，删除即移除本机文件。', 'en-US': 'Save the current 10-band curve; saving with the same name overwrites it, deleting removes the local file.', 'ja-JP': '現在の 10 バンド曲線を保存します。同名で上書きされ、削除するとローカルファイルが消去されます。'},
    'ui.unit.count': {'zh-CN': '{n} 个', 'en-US': '{n}', 'ja-JP': '{n} 件'},
    'ui.eqPreset.factory': {'zh-CN': '原厂 {n} 组 EQ', 'en-US': '{n} Factory EQ Presets', 'ja-JP': '工場出荷時 EQ {n} 組'},
    'ui.placeholder.eqPresetName': {'zh-CN': '预设名称，例如「脚步增强」', 'en-US': 'Preset name, e.g. "Footsteps Boost"', 'ja-JP': 'プリセット名（例：足音強調）'},
    'ui.btn.saveCurrent': {'zh-CN': '保存当前', 'en-US': 'Save Current', 'ja-JP': '現在の設定を保存'},
    'ui.unit.group': {'zh-CN': '{n} 组', 'en-US': '{n} presets', 'ja-JP': '{n} 組'},
    'ui.eqPreset.empty': {'zh-CN': '还没有 EQ 预设。调好曲线后填名称，点「保存当前」。', 'en-US': 'No EQ presets yet. Adjust the curve, enter a name, and click "Save Current".', 'ja-JP': 'EQ プリセットはまだありません。曲線を調整し、名前を入力して「現在の設定を保存」を押してください。'},
    'ui.eqPreset.on': {'zh-CN': 'EQ 开', 'en-US': 'EQ On', 'ja-JP': 'EQ オン'},
    'ui.eqPreset.off': {'zh-CN': 'EQ 关', 'en-US': 'EQ Off', 'ja-JP': 'EQ オフ'},
    'ui.debug.eqPreset': {'zh-CN': 'GET /api/eqpreset · 本机 {n} 个 · app/data/eq_presets.json', 'en-US': 'GET /api/eqpreset · Local {n} · app/data/eq_presets.json', 'ja-JP': 'GET /api/eqpreset · ローカル {n} 件 · app/data/eq_presets.json'},
    'ui.action.saveEq': {'zh-CN': '保存 EQ 预设', 'en-US': 'Save EQ preset', 'ja-JP': 'EQ プリセットを保存'},
    'ui.toast.saveEqFailed': {'zh-CN': '保存 EQ 预设失败', 'en-US': 'Failed to save EQ preset', 'ja-JP': 'EQ プリセットの保存に失敗しました'},
    'ui.validation.eqPresetName': {'zh-CN': '先填预设名称。', 'en-US': 'Enter a preset name first.', 'ja-JP': '先にプリセット名を入力してください。'},
    'ui.eqPreset.saved': {'zh-CN': '已保存「{name}」：{bands}', 'en-US': 'Saved "{name}": {bands}', 'ja-JP': '「{name}」を保存しました：{bands}'},
    'ui.vendor.factory': {'zh-CN': '原厂 {n}', 'en-US': 'Factory {n}', 'ja-JP': '工場出荷時 {n}'},
    'ui.status.readFailed': {'zh-CN': '读取失败', 'en-US': 'Read failed', 'ja-JP': '読み込み失敗'},
    'ui.eqPreset.appliedVendor': {'zh-CN': '已应用原厂 {index} · APO {apo} · 厂商存储 {vendor}', 'en-US': 'Applied factory {index} · APO {apo} · Vendor store {vendor}', 'ja-JP': '工場出荷時 {index} を適用 · APO {apo} · ベンダー記憶域 {vendor}'},
    'ui.toast.applyVendorEqFailed': {'zh-CN': '应用原厂 EQ 失败', 'en-US': 'Failed to apply factory EQ', 'ja-JP': '工場出荷時 EQ の適用に失敗しました'},
    'ui.eqPreset.applied': {'zh-CN': '已应用「{name}」· APO {apo} · 厂商存储 {vendor}', 'en-US': 'Applied "{name}" · APO {apo} · Vendor store {vendor}', 'ja-JP': '「{name}」を適用しました · APO {apo} · ベンダー記憶域 {vendor}'},
    'ui.toast.applyEqFailed': {'zh-CN': '应用 EQ 预设失败', 'en-US': 'Failed to apply EQ preset', 'ja-JP': 'EQ プリセットの適用に失敗しました'},
    'ui.confirm.deleteEqPreset': {'zh-CN': '删除预设「{name}」？', 'en-US': 'Delete preset "{name}"?', 'ja-JP': 'プリセット「{name}」を削除しますか？'},
    'ui.action.deleteEqPreset': {'zh-CN': '删除 EQ 预设', 'en-US': 'Delete EQ preset', 'ja-JP': 'EQ プリセットを削除'},
    'ui.action.applyPreset': {'zh-CN': '应用预设', 'en-US': 'Apply preset', 'ja-JP': 'プリセットを適用'},
    'ui.driver.desc': {'zh-CN': '本机驱动版本 / 官网最新版本 / 端点声道能力。', 'en-US': 'Installed driver / latest official driver / endpoint channel capability.', 'ja-JP': 'インストール済みドライバー / 公式最新版 / エンドポイントのチャネル能力。'},
    'ui.driver.local': {'zh-CN': '本机驱动', 'en-US': 'Installed Driver', 'ja-JP': 'インストール済みドライバー'},
    'ui.driver.latest': {'zh-CN': '官网最新', 'en-US': 'Latest Official', 'ja-JP': '公式最新版'},
    'ui.driver.channels': {'zh-CN': '当前声道', 'en-US': 'Current Channels', 'ja-JP': '現在のチャネル'},
    'ui.driver.surround': {'zh-CN': '7.1 定位', 'en-US': '7.1 Positioning', 'ja-JP': '7.1 ポジショニング'},
    'ui.btn.apply71': {'zh-CN': '应用「7.1 定位」预设', 'en-US': 'Apply "7.1 Positioning" Preset', 'ja-JP': '「7.1 ポジショニング」プリセットを適用'},
    'ui.btn.recheck': {'zh-CN': '重新检查', 'en-US': 'Recheck', 'ja-JP': '再確認'},
    'ui.status.notDetected': {'zh-CN': '未检测到', 'en-US': 'Not detected', 'ja-JP': '未検出'},
    'ui.status.updateAvailable': {'zh-CN': '有新版本', 'en-US': 'Update available', 'ja-JP': '新しいバージョンがあります'},
    'ui.status.upToDate': {'zh-CN': '已是最新', 'en-US': 'Up to date', 'ja-JP': '最新です'},
    'ui.driver.availableChannels': {'zh-CN': '可用（{n} 声道）', 'en-US': 'Available ({n} channels)', 'ja-JP': '利用可能（{n} チャネル）'},
    'ui.driver.stereoOnly': {'zh-CN': '不可用（仅立体声）', 'en-US': 'Unavailable (stereo only)', 'ja-JP': '利用不可（ステレオのみ）'},
    'ui.driver.applied71': {'zh-CN': '已应用 7.1 定位预设', 'en-US': 'Applied 7.1 positioning preset', 'ja-JP': '7.1 ポジショニング プリセットを適用しました'},
    'ui.label.failed': {'zh-CN': '失败：', 'en-US': 'Failed: ', 'ja-JP': '失敗：'},
    'ui.label.unknown': {'zh-CN': '未知', 'en-US': 'Unknown', 'ja-JP': '不明'},
    'ui.devices.desc': {'zh-CN': '检查 Windows 输出终点与目标格式。', 'en-US': 'Inspect Windows output endpoints and the target format.', 'ja-JP': 'Windows 出力エンドポイントと目標フォーマットを確認します。'},
    'ui.btn.refreshList': {'zh-CN': '刷新列表', 'en-US': 'Refresh List', 'ja-JP': 'リストを更新'},
    'ui.devices.req': {'zh-CN': '要求：48 kHz 采样率，2 / 6 / 8 声道均可（8 声道 = 7.1，可做全向定位）。', 'en-US': 'Requires 48 kHz, 2 / 6 / 8 channels (8 channels = 7.1 for full spatial positioning).', 'ja-JP': '48 kHz 必要、2 / 6 / 8 チャネル対応（8 チャネル = 7.1、全方向定位が可能）。'},
    'ui.th.device': {'zh-CN': '设备', 'en-US': 'Device', 'ja-JP': 'デバイス'},
    'ui.th.default': {'zh-CN': '默认', 'en-US': 'Default', 'ja-JP': '既定'},
    'ui.th.actions': {'zh-CN': '操作', 'en-US': 'Actions', 'ja-JP': '操作'},
    'ui.th.rate': {'zh-CN': '采样率', 'en-US': 'Sample Rate', 'ja-JP': 'サンプルレート'},
    'ui.th.channels': {'zh-CN': '声道', 'en-US': 'Channels', 'ja-JP': 'チャネル'},
    'ui.th.sysfx': {'zh-CN': '系统音效', 'en-US': 'System Effects', 'ja-JP': 'システムサウンド効果'},
    'ui.th.formatVerdict': {'zh-CN': '格式结论', 'en-US': 'Format Verdict', 'ja-JP': 'フォーマット判定'},
    'ui.status.loadingDevices': {'zh-CN': '正在读取设备列表…', 'en-US': 'Loading device list…', 'ja-JP': 'デバイス一覧を読み込み中…'},
    'ui.devices.targetFormat': {'zh-CN': '目标格式：48,000 Hz / 2 ch', 'en-US': 'Target format: 48,000 Hz / 2 ch', 'ja-JP': '目標フォーマット：48,000 Hz / 2 ch'},
    'ui.unit.devices': {'zh-CN': '{n} 个输出设备', 'en-US': '{n} output devices', 'ja-JP': '{n} 台の出力デバイス'},
    'ui.devices.empty': {'zh-CN': '没有可用的输出设备。', 'en-US': 'No output devices available.', 'ja-JP': '利用可能な出力デバイスがありません。'},
    'ui.devices.unnamed': {'zh-CN': '未命名设备', 'en-US': 'Unnamed device', 'ja-JP': '名前なしデバイス'},
    'ui.device.bypassed': {'zh-CN': '已旁路', 'en-US': 'Bypassed', 'ja-JP': 'バイパス済み'},
    'ui.device.notBypassed': {'zh-CN': '未旁路', 'en-US': 'Not bypassed', 'ja-JP': 'バイパスなし'},
    'ui.device.meets': {'zh-CN': '符合要求', 'en-US': 'Meets requirements', 'ja-JP': '要件を満たす'},
    'ui.device.notMeets': {'zh-CN': '不满足', 'en-US': 'Does not meet', 'ja-JP': '要件を満たさない'},
    'ui.toast.deviceListFailed': {'zh-CN': '设备列表读取失败', 'en-US': 'Failed to load device list', 'ja-JP': 'デバイス一覧の読み込みに失敗しました'},
    'ui.endpoints.desc': {'zh-CN': 'Windows Core Audio 直控：默认设备、音量、静音、启用/禁用。禁用需管理员。', 'en-US': 'Direct Windows Core Audio control: default device, volume, mute, enable/disable. Administrator rights required to disable.', 'ja-JP': 'Windows Core Audio を直接制御：既定デバイス、音量、ミュート、有効/無効。無効化には管理者権限が必要です。'},
    'ui.btn.refreshEndpoints': {'zh-CN': '刷新端点', 'en-US': 'Refresh Endpoints', 'ja-JP': 'エンドポイントを更新'},
    'ui.th.endpoint': {'zh-CN': '端点', 'en-US': 'Endpoint', 'ja-JP': 'エンドポイント'},
    'ui.th.state': {'zh-CN': '状态', 'en-US': 'State', 'ja-JP': '状態'},
    'ui.th.volume': {'zh-CN': '音量', 'en-US': 'Volume', 'ja-JP': '音量'},
    'ui.th.mute': {'zh-CN': '静音', 'en-US': 'Mute', 'ja-JP': 'ミュート'},
    'ui.unit.endpoints': {'zh-CN': '{n} 个端点', 'en-US': '{n} endpoints', 'ja-JP': '{n} 件のエンドポイント'},
    'ui.status.loadingEndpoints': {'zh-CN': '正在读取端点…', 'en-US': 'Loading endpoints…', 'ja-JP': 'エンドポイントを読み込み中…'},
    'ui.endpoints.empty': {'zh-CN': '没有端点。', 'en-US': 'No endpoints.', 'ja-JP': 'エンドポイントがありません。'},
    'ui.endpoint.unnamed': {'zh-CN': '未命名端点', 'en-US': 'Unnamed endpoint', 'ja-JP': '名前なしエンドポイント'},
    'ui.state.disabled': {'zh-CN': '已禁用', 'en-US': 'Disabled', 'ja-JP': '無効'},
    'ui.state.notpresent': {'zh-CN': '未插入', 'en-US': 'Not Present', 'ja-JP': '未接続'},
    'ui.state.unplugged': {'zh-CN': '已拔出', 'en-US': 'Unplugged', 'ja-JP': '取り外し済み'},
    'ui.btn.setDefault': {'zh-CN': '设为默认', 'en-US': 'Set as Default', 'ja-JP': '既定に設定'},
    'ui.btn.mute': {'zh-CN': '静音', 'en-US': 'Mute', 'ja-JP': 'ミュート'},
    'ui.btn.unmute': {'zh-CN': '取消静音', 'en-US': 'Unmute', 'ja-JP': 'ミュート解除'},
    'ui.btn.executed': {'zh-CN': '已执行', 'en-US': 'Done', 'ja-JP': '実行しました'},
    'ui.error.execFailed': {'zh-CN': '失败：', 'en-US': 'Failed: ', 'ja-JP': '失敗：'},
    'ui.deviceinfo.defaultEndpoint': {'zh-CN': '默认端点', 'en-US': 'Default endpoint', 'ja-JP': '既定エンドポイント'},
    'ui.debug.deviceinfo': {'zh-CN': 'GET /api/deviceinfo · USB bcdDevice 即 USB 固件版本；刷写仍需官方 HUB', 'en-US': 'GET /api/deviceinfo · USB bcdDevice is the USB firmware version; flashing still requires the official HUB', 'ja-JP': 'GET /api/deviceinfo · USB bcdDevice は USB ファームウェアバージョンです。書き込みには公式 HUB が必要です'},
    'ui.error.deviceinfoFailed': {'zh-CN': '装置信息读取失败：', 'en-US': 'Failed to read device info: ', 'ja-JP': '装置情報の読み込みに失敗しました：'},
    'ui.debug.balance': {'zh-CN': '平衡 {balance} · 左 {left}% / 右 {right}%', 'en-US': 'Balance {balance} · Left {left}% / Right {right}%', 'ja-JP': 'バランス {balance} · 左 {left}% / 右 {right}%'},
    'ui.error.balanceFailed': {'zh-CN': '平衡写入失败：', 'en-US': 'Failed to write balance: ', 'ja-JP': 'バランスの書き込みに失敗しました：'},
    'ui.order.desc': {'zh-CN': '读写厂商 EndpointListOrder / EndpointListShow，保存前自动备份。', 'en-US': 'Read/write vendor EndpointListOrder / EndpointListShow, with automatic backup before saving.', 'ja-JP': 'ベンダーの EndpointListOrder / EndpointListShow を読み書きします。保存前に自動バックアップします。'},
    'ui.btn.reload': {'zh-CN': '重新读取', 'en-US': 'Reload', 'ja-JP': '再読み込み'},
    'ui.th.show': {'zh-CN': '显示', 'en-US': 'Show', 'ja-JP': '表示'},
    'ui.th.order': {'zh-CN': '顺序', 'en-US': 'Order', 'ja-JP': '順序'},
    'ui.order.unsorted': {'zh-CN': '未排序', 'en-US': 'Unsorted', 'ja-JP': '未並び替え'},
    'ui.state.shown': {'zh-CN': '显示', 'en-US': 'Shown', 'ja-JP': '表示'},
    'ui.state.hidden': {'zh-CN': '隐藏', 'en-US': 'Hidden', 'ja-JP': '非表示'},
    'ui.order.empty': {'zh-CN': '无非本机端点记录。', 'en-US': 'No non-local endpoint records.', 'ja-JP': 'ローカル以外のエンドポイント記録はありません。'},
    'ui.order.count': {'zh-CN': 'GET /api/endpointlist · {n} 条', 'en-US': 'GET /api/endpointlist · {n} entries', 'ja-JP': 'GET /api/endpointlist · {n} 件'},
    'ui.order.saved': {'zh-CN': '已保存 · 备份 {backup}', 'en-US': 'Saved · Backup {backup}', 'ja-JP': '保存しました · バックアップ {backup}'},
    'ui.order.saveFailed': {'zh-CN': '保存失败：', 'en-US': 'Failed to save: ', 'ja-JP': '保存に失敗しました：'},
    'ui.firmware.desc': {'zh-CN': '检测官方版本、校验 .bin/.fot 四要素与哈希；刷写仍由官方 HUB 完成。', 'en-US': 'Check official version, validate .bin/.fot metadata and hash; flashing is done by the official HUB.', 'ja-JP': '公式バージョンを確認し、.bin/.fot の四要素とハッシュを検証します。書き込みは公式 HUB で行います。'},
    'ui.firmware.hub': {'zh-CN': '官方 HUB', 'en-US': 'Official HUB', 'ja-JP': '公式 HUB'},
    'ui.firmware.battery': {'zh-CN': '电量门槛', 'en-US': 'Battery Threshold', 'ja-JP': 'バッテリー閾値'},
    'ui.firmware.write': {'zh-CN': '本应用刷写', 'en-US': 'App Flashing', 'ja-JP': '本アプリでの書き込み'},
    'ui.placeholder.firmwarePath': {'zh-CN': '固件文件绝对路径，例如 D:\\firmware.bin', 'en-US': 'Absolute path to firmware file, e.g. D:\\firmware.bin', 'ja-JP': 'ファームウェアファイルの絶対パス（例：D:\\firmware.bin）'},
    'ui.btn.inspectFile': {'zh-CN': '校验文件', 'en-US': 'Inspect File', 'ja-JP': 'ファイルを検証'},
    'ui.btn.downloadHub': {'zh-CN': '下载官方 HUB', 'en-US': 'Download Official HUB', 'ja-JP': '公式 HUB をダウンロード'},
    'ui.firmware.hubInstalled': {'zh-CN': 'HUB 已安装', 'en-US': 'HUB Installed', 'ja-JP': 'HUB インストール済み'},
    'ui.firmware.downloadOnly': {'zh-CN': '仅下载', 'en-US': 'Download Only', 'ja-JP': 'ダウンロードのみ'},
    'ui.firmware.inspecting': {'zh-CN': '正在校验 {path} …', 'en-US': 'Inspecting {path} …', 'ja-JP': '{path} を検証中…'},
    'ui.firmware.file': {'zh-CN': '文件', 'en-US': 'File', 'ja-JP': 'ファイル'},
    'ui.firmware.size': {'zh-CN': '大小', 'en-US': 'Size', 'ja-JP': 'サイズ'},
    'ui.firmware.ext': {'zh-CN': '扩展名', 'en-US': 'Extension', 'ja-JP': '拡張子'},
    'ui.firmware.metadata': {'zh-CN': '四要素', 'en-US': 'Metadata', 'ja-JP': '四要素'},
    'ui.firmware.complete': {'zh-CN': '完整', 'en-US': 'Complete', 'ja-JP': '完整'},
    'ui.firmware.inspectFailed': {'zh-CN': '校验失败：', 'en-US': 'Inspection failed: ', 'ja-JP': '検証に失敗しました：'},
    'ui.endpoint.event': {'zh-CN': '端点事件 · {kind} · v{version}', 'en-US': 'Endpoint event · {kind} · v{version}', 'ja-JP': 'エンドポイントイベント · {kind} · v{version}'},
    'ui.endpoint.notifyOff': {'zh-CN': '端点通知未启用 · 20 秒轮询兜底', 'en-US': 'Endpoint notifications disabled · 20 s polling fallback', 'ja-JP': 'エンドポイント通知が無効 · 20 秒ポーリングでフォールバック'},
    'ui.deviceinfo.desc': {'zh-CN': '装置格式、左右平衡、峰值表与 USB 固件版本（只读查询）。', 'en-US': 'Device format, L/R balance, peak meter, and USB firmware version (read-only).', 'ja-JP': 'デバイスフォーマット、左右バランス、ピークメーター、USB ファームウェアバージョン（読み取り専用）。'},
    'ui.deviceinfo.usb': {'zh-CN': 'USB 设备', 'en-US': 'USB Device', 'ja-JP': 'USB デバイス'},
    'ui.deviceinfo.usbFw': {'zh-CN': 'USB 固件版本', 'en-US': 'USB Firmware Version', 'ja-JP': 'USB ファームウェアバージョン'},
    'ui.deviceinfo.mix': {'zh-CN': '当前混合格式', 'en-US': 'Current Mix Format', 'ja-JP': '現在の混合フォーマット'},
    'ui.deviceinfo.balance': {'zh-CN': '左右平衡', 'en-US': 'L/R Balance', 'ja-JP': '左右バランス'},
    'ui.deviceinfo.peak': {'zh-CN': '实时峰值', 'en-US': 'Live Peak', 'ja-JP': 'リアルタイムピーク'},
    'ui.profiles.desc': {'zh-CN': '保存当前全部参数、导入导出，并按前台游戏自动切换。', 'en-US': 'Save all current parameters, import/export, and switch automatically by foreground game.', 'ja-JP': '現在の全パラメータを保存・インポート/エクスポートし、起動中のゲームに応じて自動切替します。'},
    'ui.profiles.snapshot': {'zh-CN': '快照当前档位的播放 + 录音全部键值，以及增益 / DRC / EQ。', 'en-US': 'Snapshot all playback + capture keys of the current profile, plus gain / DRC / EQ.', 'ja-JP': '現在のプロファイルの再生＋録音キー全体とゲイン / DRC / EQ をスナップショットします。'},
    'ui.placeholder.profileName': {'zh-CN': '配置档名称，例如「夜间 FPS」', 'en-US': 'Profile name, e.g. "Night FPS"', 'ja-JP': 'プロファイル名（例：夜間 FPS）'},
    'ui.btn.importJson': {'zh-CN': '导入 JSON', 'en-US': 'Import JSON', 'ja-JP': 'JSON をインポート'},
    'ui.th.name': {'zh-CN': '名称', 'en-US': 'Name', 'ja-JP': '名前'},
    'ui.th.sourceProfile': {'zh-CN': '来源档位', 'en-US': 'Source Profile', 'ja-JP': '元プロファイル'},
    'ui.th.params': {'zh-CN': '参数', 'en-US': 'Parameters', 'ja-JP': 'パラメータ'},
    'ui.th.savedAt': {'zh-CN': '保存时间', 'en-US': 'Saved At', 'ja-JP': '保存日時'},
    'ui.profiles.empty': {'zh-CN': '还没有自定义配置档。', 'en-US': 'No custom profiles yet.', 'ja-JP': 'カスタムプロファイルはまだありません。'},
    'ui.unit.profiles': {'zh-CN': '{n} 个配置档', 'en-US': '{n} profiles', 'ja-JP': '{n} 件のプロファイル'},
    'ui.profiles.applying': {'zh-CN': '正在应用 {name} …', 'en-US': 'Applying {name} …', 'ja-JP': '{name} を適用中…'},
    'ui.profiles.applied': {'zh-CN': '已应用 {name} · {steps}', 'en-US': 'Applied {name} · {steps}', 'ja-JP': '{name} を適用しました · {steps}'},
    'ui.profiles.exported': {'zh-CN': '已导出 {name}.json', 'en-US': 'Exported {name}.json', 'ja-JP': '{name}.json をエクスポートしました'},
    'ui.profiles.deleted': {'zh-CN': '已删除 {name}', 'en-US': 'Deleted {name}', 'ja-JP': '{name} を削除しました'},
    'ui.profiles.saveNameFirst': {'zh-CN': '先填配置档名称。', 'en-US': 'Enter a profile name first.', 'ja-JP': '先にプロファイル名を入力してください。'},
    'ui.profiles.saved': {'zh-CN': '已保存 {name} · 播放 {play} 键 / 录音 {capture} 键', 'en-US': 'Saved {name} · Playback {play} keys / Capture {capture} keys', 'ja-JP': '{name} を保存しました · 再生 {play} キー / 録音 {capture} キー'},
    'ui.profiles.saveFailed': {'zh-CN': '保存失败：', 'en-US': 'Failed to save: ', 'ja-JP': '保存に失敗しました：'},
    'ui.profiles.imported': {'zh-CN': '已导入 {name}', 'en-US': 'Imported {name}', 'ja-JP': '{name} をインポートしました'},
    'ui.profiles.importFailed': {'zh-CN': '导入失败：', 'en-US': 'Failed to import: ', 'ja-JP': 'インポートに失敗しました：'},
    'ui.autoswitch.desc': {'zh-CN': '前台进程命中规则时，自动应用对应预设。配置保存在本机，不改厂商 AutoSwitches.json。', 'en-US': 'Automatically apply the matching preset when a foreground process matches a rule. Stored locally; vendor AutoSwitches.json is untouched.', 'ja-JP': 'フォアグラウンドプロセスがルールに一致すると対応プリセットを自動適用します。ローカルに保存され、ベンダーの AutoSwitches.json は変更しません。'},
    'ui.btn.addRule': {'zh-CN': '添加规则', 'en-US': 'Add Rule', 'ja-JP': 'ルールを追加'},
    'ui.btn.saveRules': {'zh-CN': '保存规则', 'en-US': 'Save Rules', 'ja-JP': 'ルールを保存'},
    'ui.autoswitch.foreground': {'zh-CN': '前台 —', 'en-US': 'Foreground —', 'ja-JP': 'フォアグラウンド —'},
    'ui.autoswitch.last': {'zh-CN': '上次 {exe} → {preset} {at}', 'en-US': 'Last {exe} → {preset} {at}', 'ja-JP': '前回 {exe} → {preset} {at}'},
    'ui.autoswitch.never': {'zh-CN': '尚未触发', 'en-US': 'Not triggered yet', 'ja-JP': 'まだトリガーされていません'},
    'ui.placeholder.processName': {'zh-CN': '进程名，例如 deltaforce.exe', 'en-US': 'Process name, e.g. deltaforce.exe', 'ja-JP': 'プロセス名（例：deltaforce.exe）'},
    'ui.autoswitch.savedRules': {'zh-CN': '已保存 {n} 条规则', 'en-US': 'Saved {n} rules', 'ja-JP': '{n} 件のルールを保存しました'},
    'ui.catalog.desc': {'zh-CN': '从厂商配置静态提取：3 套场景档位、12 组均衡预设、30 个模块实现矩阵。', 'en-US': 'Static extraction from vendor configuration: 3 scene profiles, 12 EQ presets, and a 30-module implementation matrix.', 'ja-JP': 'ベンダー設定から静的抽出：3 種のシーンプロファイル、12 組の EQ プリセット、30 モジュールの実装マトリクス。'},
    'ui.catalog.applyNote': {'zh-CN': '「应用」= 写入厂商存储（免管理员，厂商 APO 直接生效）+ 尝试写 APO（需管理员）。', 'en-US': '"Apply" writes to vendor storage (no admin needed; vendor APO applies directly) + attempts to write APO (admin required).', 'ja-JP': '「適用」はベンダー記憶域へ書き込み（管理者不要・ベンダー APO に直接反映）＋ APO 書き込みを試行（管理者権限が必要）。'},
    'ui.th.profile': {'zh-CN': '档位', 'en-US': 'Profile', 'ja-JP': 'プロファイル'},
    'ui.th.eq30': {'zh-CN': 'EQ（30Hz→16kHz）', 'en-US': 'EQ (30Hz→16kHz)', 'ja-JP': 'EQ（30Hz→16kHz）'},
    'ui.th.virtualSpeaker': {'zh-CN': '虚拟扬声器', 'en-US': 'Virtual Speaker', 'ja-JP': 'バーチャルスピーカー'},
    'ui.th.surroundBoost': {'zh-CN': '环绕扩增', 'en-US': 'Surround Boost', 'ja-JP': 'サラウンド拡張'},
    'ui.status.loadingCatalog': {'zh-CN': '正在读取参数库…', 'en-US': 'Loading catalog…', 'ja-JP': 'パラメータ一覧を読み込み中…'},
    'ui.catalog.empty': {'zh-CN': '厂商档位为空', 'en-US': 'No vendor profiles.', 'ja-JP': 'ベンダープロファイルがありません。'},
    'ui.catalog.summary': {'zh-CN': '{n} 档位 / {e} EQ 预设', 'en-US': '{n} profiles / {e} EQ presets', 'ja-JP': '{n} プロファイル / {e} EQ プリセット'},
    'ui.catalog.counts': {'zh-CN': '重写 {rewrite} · 复用 {reuse} · SDK 独占 {sdk}', 'en-US': 'Rewritten {rewrite} · Reused {reuse} · SDK-only {sdk}', 'ja-JP': '重写 {rewrite} · 再利用 {reuse} · SDK 独占 {sdk}'},
    'ui.matrix.rewrite': {'zh-CN': '本应用重写', 'en-US': 'Rewritten by this app', 'ja-JP': '本アプリで実装'},
    'ui.matrix.reuse': {'zh-CN': '复用公开接口', 'en-US': 'Reuses public API', 'ja-JP': '公開 API を再利用'},
    'ui.matrix.sdkOnly': {'zh-CN': '厂商 SDK 独占', 'en-US': 'Vendor SDK only', 'ja-JP': 'ベンダー SDK 専用'},
    'ui.state.on': {'zh-CN': '开', 'en-US': 'On', 'ja-JP': 'オン'},
    'ui.state.off': {'zh-CN': '关', 'en-US': 'Off', 'ja-JP': 'オフ'},
    'ui.catalog.applying': {'zh-CN': '正在应用 {name} …', 'en-US': 'Applying {name} …', 'ja-JP': '{name} を適用中…'},
    'ui.catalog.applied': {'zh-CN': '已应用：{name}', 'en-US': 'Applied: {name}', 'ja-JP': '適用しました：{name}'},
    'ui.catalog.applyFailedAdmin': {'zh-CN': '失败：{err}（写入参数需要管理员权限）', 'en-US': 'Failed: {err} (writing parameters requires administrator rights)', 'ja-JP': '失敗：{err}（パラメータの書き込みには管理者権限が必要です）'},
    'ui.moduleMatrix.desc': {'zh-CN': 'rewrite = 本应用重写 / reuse_public_api = 复用公开接口 / not_possible = 只能驱动厂商 SDK。', 'en-US': 'rewrite = rewritten by this app / reuse_public_api = reuses public API / not_possible = vendor SDK only.', 'ja-JP': 'rewrite = 本アプリで実装 / reuse_public_api = 公開 API を再利用 / not_possible = ベンダー SDK 専用。'},
    'ui.vendorStore.descPrefix': {'zh-CN': '读写厂商程序与 APO 之间的活合约面 ', 'en-US': 'Live contract surface between the vendor program and APO ', 'ja-JP': 'ベンダープログラムと APO 間のライブ契約面 '},
    'ui.vendorStore.descSuffix': {'zh-CN': '，写入前自动备份。', 'en-US': ', backed up automatically before writing.', 'ja-JP': '。書き込み前に自動バックアップします。'},
    'ui.vendorStore.currentProfile': {'zh-CN': '当前档位', 'en-US': 'Current Profile', 'ja-JP': '現在のプロファイル'},
    'ui.vendorStore.endpointFiles': {'zh-CN': '端点文件', 'en-US': 'Endpoint Files', 'ja-JP': 'エンドポイントファイル'},
    'ui.vendorStore.hash': {'zh-CN': 'Profiles 哈希', 'en-US': 'Profiles Hash', 'ja-JP': 'Profiles ハッシュ'},
    'ui.vendorStore.targetAria': {'zh-CN': '目标档位', 'en-US': 'Target profile', 'ja-JP': '対象プロファイル'},
    'ui.vendorStore.eqToVendor': {'zh-CN': '当前 EQ → 厂商存储', 'en-US': 'Current EQ → Vendor Store', 'ja-JP': '現在の EQ → ベンダー記憶域'},
    'ui.vendorStore.vendorToEq': {'zh-CN': '厂商档位 → 当前 EQ', 'en-US': 'Vendor Profile → Current EQ', 'ja-JP': 'ベンダープロファイル → 現在の EQ'},
    'ui.vendorDirect.desc': {'zh-CN': '常规参数请走「效果模块」白名单；此处仅用于审阅或写入已知厂商键，写前自动备份且不做 scope 隔离。', 'en-US': 'Use the "Effect Modules" whitelist for routine parameters; this view is only for inspecting or writing known vendor keys, with automatic backup and no scope isolation.', 'ja-JP': '通常のパラメータは「効果モジュール」のホワイトリストを使用してください。この画面は既知のベンダーキーの確認・直接書き込み専用で、自動バックアップしますが scope 分離は行いません。'},
    'ui.btn.readVendor': {'zh-CN': '读取厂商参数', 'en-US': 'Read Vendor Parameters', 'ja-JP': 'ベンダーパラメータを読み込む'},
    'ui.btn.switchProfile': {'zh-CN': '切换当前档位', 'en-US': 'Switch Current Profile', 'ja-JP': '現在のプロファイルを切替'},
    'ui.th.vendorKey': {'zh-CN': '厂商键', 'en-US': 'Vendor Key', 'ja-JP': 'ベンダーキー'},
    'ui.th.playbackValue': {'zh-CN': '播放端值', 'en-US': 'Playback Value', 'ja-JP': '再生側の値'},
    'ui.th.captureValue': {'zh-CN': '录音端值', 'en-US': 'Capture Value', 'ja-JP': '録音側の値'},
    'ui.th.newValue': {'zh-CN': '新值（高级直写）', 'en-US': 'New Value (Direct Write)', 'ja-JP': '新値（直接書き込み）'},
    'ui.placeholder.vendorKey': {'zh-CN': '已知键名，例如 EqBnad1（不校验 scope）', 'en-US': 'Known key name, e.g. EqBnad1 (no scope check)', 'ja-JP': '既知のキー名（例：EqBnad1、scope 未検証）'},
    'ui.placeholder.intValue': {'zh-CN': '整数值', 'en-US': 'Integer value', 'ja-JP': '整数値'},
    'ui.btn.writeKey': {'zh-CN': '写入单键', 'en-US': 'Write Key', 'ja-JP': '単一キーを書き込む'},
    'ui.debug.vendorProps': {'zh-CN': 'GET /api/vendor · 当前档位 {profile} · Settings.CurrentProfileName={setting}', 'en-US': 'GET /api/vendor · Current profile {profile} · Settings.CurrentProfileName={setting}', 'ja-JP': 'GET /api/vendor · 現在のプロファイル {profile} · Settings.CurrentProfileName={setting}'},
    'ui.vendor.fillKey': {'zh-CN': '填入键名', 'en-US': 'Fill Key', 'ja-JP': 'キー名を入力'},
    'ui.vendor.noParams': {'zh-CN': '无参数。', 'en-US': 'No parameters.', 'ja-JP': 'パラメータがありません。'},
    'ui.vendor.advancedKeys': {'zh-CN': '{n} 键 · 高级', 'en-US': '{n} keys · Advanced', 'ja-JP': '{n} キー · 詳細'},
    'ui.vendor.switched': {'zh-CN': '切换档位 {name} · {result}', 'en-US': 'Switched profile {name} · {result}', 'ja-JP': 'プロファイル {name} を切替 · {result}'},
    'ui.vendor.switchFailed': {'zh-CN': '切换失败：', 'en-US': 'Switch failed: ', 'ja-JP': '切替に失敗しました：'},
    'ui.validation.keyAndInt': {'zh-CN': '请填键名和整数值', 'en-US': 'Enter a key name and an integer value.', 'ja-JP': 'キー名と整数値を入力してください。'},
    'ui.validation.mustBeInt': {'zh-CN': '值必须是整数', 'en-US': 'Value must be an integer.', 'ja-JP': '値は整数でなければなりません。'},
    'ui.confirm.directWrite': {'zh-CN': '高级直写 {key}={val} 会绕过 scope 隔离，确认？', 'en-US': 'Direct write {key}={val} bypasses scope isolation. Continue?', 'ja-JP': '直接書き込み {key}={val} は scope 分離をバイパスします。続行しますか？'},
    'ui.vendor.writeResult': {'zh-CN': '写入 {key}={val} · {result}', 'en-US': 'Write {key}={val} · {result}', 'ja-JP': '書き込み {key}={val} · {result}'},
    'ui.vendor.writeOk': {'zh-CN': '成功（已自动备份）', 'en-US': 'OK (backup created)', 'ja-JP': '成功（自動バックアップ済み）'},
    'ui.vendor.writeFailed': {'zh-CN': '写入失败：', 'en-US': 'Write failed: ', 'ja-JP': '書き込みに失敗しました：'},
    'ui.modules.desc': {'zh-CN': '19 个可写模块直接写厂商存储（自动备份）：含麦克风降噪、HD 降噪、AI 降噪（录音）；LED 与固件走 HID，只读。', 'en-US': '19 writable modules write directly to vendor storage (auto-backup), including mic / HD / AI noise reduction (capture); LED and firmware use HID and are read-only.', 'ja-JP': '19 個の書込可能モジュールはベンダー記憶域へ直接書き込み（自動バックアップ）、マイク / HD / AI ノイズ除去（録音）を含みます。LED とファームウェアは HID 経由の読み取り専用です。'},
    'ui.module.capture': {'zh-CN': '录音', 'en-US': 'Capture', 'ja-JP': '録音'},
    'ui.module.playback': {'zh-CN': '播放', 'en-US': 'Playback', 'ja-JP': '再生'},
    'ui.btn.write': {'zh-CN': '写入', 'en-US': 'Write', 'ja-JP': '書き込む'},
    'ui.unit.modules': {'zh-CN': '{n} 个模块', 'en-US': '{n} modules', 'ja-JP': '{n} 個のモジュール'},
    'ui.debug.modules': {'zh-CN': 'GET /api/modules · 当前档位 {profile}', 'en-US': 'GET /api/modules · Current profile {profile}', 'ja-JP': 'GET /api/modules · 現在のプロファイル {profile}'},
    'ui.module.writing': {'zh-CN': '正在写入 {mid} …', 'en-US': 'Writing {mid} …', 'ja-JP': '{mid} を書き込み中…'},
    'ui.module.written': {'zh-CN': '已写入 {mid}：{props}', 'en-US': 'Written {mid}: {props}', 'ja-JP': '{mid} を書き込みました：{props}'},
    'ui.hub.desc': {'zh-CN': '只在戴灵 HUB 新版里出现的能力；本应用能等价覆盖的已接，其余标注 HUB 独占并给出证据。', 'en-US': 'Features that appear only in newer DAILING HUB versions; capabilities covered by this app are connected, others are marked HUB-only with evidence.', 'ja-JP': '新しい戴灵 HUB でのみ利用可能な機能です。本アプリで同等に代替できるものは接続済みで、残りは根拠とともに HUB 専用として表示します。'},
    'ui.hub.installed': {'zh-CN': 'HUB 已安装', 'en-US': 'HUB Installed', 'ja-JP': 'HUB インストール済み'},
    'ui.hub.missing': {'zh-CN': '未检测到 HUB', 'en-US': 'HUB Not Detected', 'ja-JP': 'HUB 未検出'},
    'ui.hub.covered': {'zh-CN': '本应用已覆盖', 'en-US': 'Covered by App', 'ja-JP': '本アプリで対応済み'},
    'ui.hub.exclusive': {'zh-CN': 'HUB 独占', 'en-US': 'HUB Only', 'ja-JP': 'HUB 専用'},
    'ui.hub.exeNotFound': {'zh-CN': '未找到 dailing_hub.exe', 'en-US': 'dailing_hub.exe not found', 'ja-JP': 'dailing_hub.exe が見つかりません'},
    'ui.led.descPrefix': {'zh-CN': '厂商插值色表 ', 'en-US': 'Vendor interpolated color table ', 'ja-JP': 'ベンダー補間カラーテーブル '},
    'ui.led.descSuffix': {'zh-CN': '，共 {n} 项；实际下发走厂商 HID 报文（ledKeys / LedMode）。', 'en-US': ', {n} entries; actual output uses vendor HID packets (ledKeys / LedMode).', 'ja-JP': '、{n} 項目。実際の出力はベンダー HID パケット（ledKeys / LedMode）を使用します。'},
    'ui.unit.colorsReadOnly': {'zh-CN': '{n} 色 · 只读', 'en-US': '{n} colors · Read-only', 'ja-JP': '{n} 色 · 読み取り専用'},
    'ui.debug.led': {'zh-CN': 'GET /api/led · 只读预览 · 实际下发需厂商 HID 报文', 'en-US': 'GET /api/led · Read-only preview · Actual output requires vendor HID packets', 'ja-JP': 'GET /api/led · 読み取り専用プレビュー · 実際の出力にはベンダー HID パケットが必要'},
    'ui.led.swatchTitle': {'zh-CN': '索引 {i} · {c}', 'en-US': 'Index {i} · {c}', 'ja-JP': 'インデックス {i} · {c}'},
    'ui.led.fileNotFound': {'zh-CN': '未找到 LEDColorArrayConfig.json', 'en-US': 'LEDColorArrayConfig.json not found', 'ja-JP': 'LEDColorArrayConfig.json が見つかりません'},
    'ui.status.unavailable': {'zh-CN': '不可用', 'en-US': 'Unavailable', 'ja-JP': '利用不可'},
    'ui.vendor.dirMissing': {'zh-CN': '未检测到厂商存储目录', 'en-US': 'Vendor storage directory not found', 'ja-JP': 'ベンダー記憶域ディレクトリがありません'},
    'ui.vendor.syncing': {'zh-CN': '正在同步（{direction}）…', 'en-US': 'Syncing ({direction}) …', 'ja-JP': '同期中（{direction}）…'},
    'ui.vendor.written': {'zh-CN': '已写入 EqBnad：{eq} · 备份 {n} 份', 'en-US': 'Written EqBnad: {eq} · {n} backups', 'ja-JP': 'EqBnad を書き込みました：{eq} · バックアップ {n} 件'},
    'ui.vendor.appliedRaw': {'zh-CN': '已应用档位 EQ（原始值 {raw}）', 'en-US': 'Applied profile EQ (raw values {raw})', 'ja-JP': 'プロファイル EQ を適用しました（元値 {raw}）'},
    'ui.about.desc': {'zh-CN': '本地耳机声音增强控制台。', 'en-US': 'Local headphone sound enhancement console.', 'ja-JP': 'ローカルヘッドホン音声強化コンソール。'},
    'ui.about.hero': {'zh-CN': '面向 Windows 的轻量耳机增强前端，所有处理均由本地服务驱动。', 'en-US': 'Lightweight Windows headphone enhancement front end; all processing is driven by the local service.', 'ja-JP': 'Windows 向け軽量ヘッドホン強化フロントエンド。すべての処理はローカルサービスで実行されます。'},
    'ui.about.runtime': {'zh-CN': '运行信息', 'en-US': 'Runtime Info', 'ja-JP': '実行情報'},
    'ui.about.version': {'zh-CN': '版本', 'en-US': 'Version', 'ja-JP': 'バージョン'},
    'ui.about.audioStack': {'zh-CN': '声音依赖', 'en-US': 'Audio Stack', 'ja-JP': 'オーディオ構成'},
    'ui.about.audioStackVal': {'zh-CN': 'SpectralAudio APO + 厂商存储', 'en-US': 'SpectralAudio APO + Vendor Store', 'ja-JP': 'SpectralAudio APO + ベンダー記憶域'},
    'ui.about.modules': {'zh-CN': '已接模块', 'en-US': 'Connected Modules', 'ja-JP': '接続モジュール'},
    'ui.about.modulesVal': {'zh-CN': '19 个 / 67 参数', 'en-US': '19 modules / 67 parameters', 'ja-JP': '19 モジュール / 67 パラメータ'},
    'ui.about.endpointControl': {'zh-CN': '端点控制', 'en-US': 'Endpoint Control', 'ja-JP': 'エンドポイント制御'},
    'ui.about.endpointVal': {'zh-CN': 'Core Audio（默认 / 音量 / 静音 / 启用）', 'en-US': 'Core Audio (Default / Volume / Mute / Enable)', 'ja-JP': 'Core Audio（既定 / 音量 / ミュート / 有効）'},
    'ui.about.license': {'zh-CN': '开源许可', 'en-US': 'Open Source License', 'ja-JP': 'オープンソースライセンス'},
    'ui.about.backend': {'zh-CN': '本地后端', 'en-US': 'Local Backend', 'ja-JP': 'ローカルバックエンド'},
    'ui.about.boundary': {'zh-CN': '设计边界', 'en-US': 'Design Boundaries', 'ja-JP': '設計上の境界'},
    'ui.about.noInject': {'zh-CN': '不注入游戏进程。', 'en-US': 'Does not inject into game processes.', 'ja-JP': 'ゲームプロセスには注入しません。'},
    'ui.about.apoOnly': {'zh-CN': '只通过 Windows APO 音频链路处理耳机输出。', 'en-US': 'Processes headphone output only through the Windows APO audio chain.', 'ja-JP': 'Windows APO 音声チェーン経由でのみヘッドホン出力を処理します。'},
    'ui.about.noKernel': {'zh-CN': '无需内核驱动', 'en-US': 'No kernel driver required', 'ja-JP': 'カーネルドライバー不要'},
    'ui.about.noGameMem': {'zh-CN': '不读取游戏内存或画面', 'en-US': 'Does not read game memory or screen', 'ja-JP': 'ゲームのメモリや画面は読み取りません'},
    'ui.about.localOnly': {'zh-CN': '配置与状态保存在本机', 'en-US': 'Config and state stay on this machine', 'ja-JP': '設定と状態はローカルに保存されます'},
    'ui.order.saveVisibility': {'zh-CN': '保存显隐与排序', 'en-US': 'Save Visibility & Order', 'ja-JP': '表示と順序を保存'},
    'ui.label.custom': {'zh-CN': '自定义', 'en-US': 'Custom', 'ja-JP': 'カスタム'},
    'ui.firmware.sha256': {'zh-CN': 'SHA-256', 'en-US': 'SHA-256', 'ja-JP': 'SHA-256'},
    'ui.vendor.noProfile': {'zh-CN': '不写入档位', 'en-US': 'Do Not Write to Profile', 'ja-JP': 'プロファイルに書き込まない'},
    'ui.vendor.hash': {'zh-CN': '哈希', 'en-US': 'Hash', 'ja-JP': 'ハッシュ'},

}

# 本应用页面 h1/h2 文案：key -> (zh-CN, en-US)
PAGE_STRINGS = {
    "ui.page.overview": ("概览", "Overview", "概要"),
    "ui.page.enhance": ("增强", "Enhancement", "強化"),
    "ui.page.equalizer": ("均衡器", "Equalizer", "イコライザー"),
    "ui.page.devices": ("设备", "Devices", "デバイス"),
    "ui.page.profiles": ("配置档", "Profiles", "プロファイル"),
    "ui.page.catalog": ("参数库", "Parameter Catalog", "パラメータ一覧"),
    "ui.page.about": ("关于", "About", "情報"),
    "ui.h1.gain": ("当前强度", "Current Gain", "現在のゲイン"),
    "ui.h2.output_gain": ("输出强度", "Output Gain", "出力ゲイン"),
    "ui.h2.pop_suppression": ("爆音抑制", "Pop Suppression", "ポップノイズ抑制"),
    "ui.h2.bypass": ("恢复原音", "Bypass", "バイパス"),
    "ui.h2.eq_presets": ("EQ 预设", "EQ Presets", "EQ プリセット"),
    "ui.h2.driver_channels": ("驱动与声道", "Driver & Channels", "ドライバーとチャネル"),
    "ui.h2.output_devices": ("输出设备", "Output Devices", "出力デバイス"),
    "ui.h2.endpoint_control": ("端点控制", "Endpoint Control", "エンドポイント制御"),
    "ui.h2.endpoint_order": ("端点列表显示与排序", "Endpoint Visibility & Order", "エンドポイント表示と順序"),
    "ui.h2.firmware": ("固件更新（只读校验）", "Firmware Update (Read-only Check)", "ファームウェア更新（読み取り専用）"),
    "ui.h2.device_info": ("装置设置及信息", "Device Settings & Info", "デバイス設定と情報"),
    "ui.h2.user_profiles": ("自定义配置档", "Custom Profiles", "カスタムプロファイル"),
    "ui.h2.autoswitch": ("串联游戏自动切换", "Game Auto-Switch", "ゲーム自動切替"),
    "ui.h2.scenes": ("场景档位", "Scene Profiles", "シーンプロファイル"),
    "ui.h2.module_matrix": ("模块矩阵", "Module Matrix", "モジュールマトリクス"),
    "ui.h2.vendor_store": ("厂商效果存储", "Vendor Effect Store", "ベンダー効果記憶域"),
    "ui.h2.vendor_direct": ("厂商参数直写", "Direct Vendor Properties", "ベンダーパラメータ直接書き込み"),
    "ui.h2.effect_modules": ("效果模块", "Effect Modules", "効果モジュール"),
    "ui.h2.hub_only": ("HUB 1.0.20 新功能", "HUB 1.0.20 Features", "HUB 1.0.20 新機能"),
    "ui.h2.led_table": ("LED 灯效色表", "LED Color Table", "LED カラーテーブル"),
}


# 7 条真正漏译的厂商 en-US 简体中文残留：按官方英文语义补全（不改 XAML/strings.zh-CN）。
EN_VENDOR_FIX = {
    "Label_UpdateWarningTitle": "Warning",
    "Label_UpdateWarningContent1": "1. Close other programs.",
    "Label_UpdateWarningContent2": "2. Do not close this program during the upgrade.",
    "Label_UpdateWarningContent3": "3. Do not unplug the device during the upgrade.",
    "Label_UpdateWarningContent4": "4. Do not turn off the headset power during the upgrade.",
    "Label_UpdateWarningWaiting": "Upgrading, please wait.",
    "Text_Step_1": 'Make sure your headset is worn correctly and turn on "Head Tracking."',
    "Text_Step_2": 'Face the screen directly, keep your head as still as possible, and click "Reset" on the settings page to realign the headset sound field.',
    "Text_Step_3": "Now turn your head and check whether the headset diagram on the left rotates with your movement.",
    "Text_Step_4": "Close all currently playing audio sources. We will play a test tone next; click Next when you are ready.",
    "Text_Step_5": "You should now hear the test audio. Close your eyes and gently turn your head left and right to sense how the sound direction changes.",
    "Text_Step_6": "If everything looks right, setup of the 3D panoramic spatial audio effect is complete. Enjoy!",
}

def load_locale(root, loc):
    d = {}
    for path in sorted((root / loc).rglob("*.xaml")):
        text = path.read_text(encoding="utf-8-sig", errors="replace")
        d.update(dict(KEY_RE.findall(text)))
    return {k: re.sub(r"\s+", " ", v).strip() for k, v in d.items()}


# 离线模式内置常量：18 个语言代码（顺序与 app/data/i18n.json 的 locales 一致）及显示名。
OFFLINE_LOCALES = (
    "da-DK", "de-DE", "en-US", "es-ES", "fr-FR", "id-ID", "it-IT", "ja-JP", "ko-KR",
    "nl-NL", "pt-PT", "ru-RU", "sv-SE", "th-TH", "tr-TR", "ua-UA", "zh-CN", "zh-TW",
)

OFFLINE_DISPLAY_NAMES = {
    "da-DK": "Dansk",
    "de-DE": "Deutsch",
    "en-US": "English",
    "es-ES": "Español",
    "fr-FR": "Français",
    "id-ID": "Bahasa Indonesia",
    "it-IT": "Italiano",
    "ja-JP": "日本語",
    "ko-KR": "한국어",
    "nl-NL": "Nederlands",
    "pt-PT": "Português",
    "ru-RU": "Русский",
    "sv-SE": "Svenska",
    "th-TH": "ไทย",
    "tr-TR": "Türkçe",
    "ua-UA": "Українська",
    "zh-CN": "简体中文",
    "zh-TW": "繁體中文",
}

USAGE = """用法：
  python scripts/gen_i18n.py [语言资源根目录] [输出路径]
  python scripts/gen_i18n.py 输出路径
  python scripts/gen_i18n.py --offline [输出路径]
"""


def parse_args(argv):
    """返回 (offline, root, out)。离线模式只接受可选的输出路径。"""
    offline = False
    positional = []
    for arg in argv:
        if arg == "--offline":
            if offline:
                raise SystemExit("gen_i18n.py: --offline 只能指定一次\n" + USAGE)
            offline = True
        elif arg in ("-h", "--help"):
            print(USAGE, end="")
            raise SystemExit(0)
        elif arg.startswith("--"):
            raise SystemExit("gen_i18n.py: 未知选项 %s\n%s" % (arg, USAGE))
        else:
            positional.append(arg)
    if offline:
        if len(positional) > 1:
            raise SystemExit("gen_i18n.py: --offline 只接受一个可选的输出路径\n" + USAGE)
        return True, None, positional[0] if positional else DEFAULT_OUT
    if len(positional) > 2:
        raise SystemExit("gen_i18n.py: 在线模式最多接受两个位置参数\n" + USAGE)
    if not positional:
        return False, DEFAULT_SRC, DEFAULT_OUT
    if len(positional) == 1:
        only = positional[0]
        # 原有单参数是语言资源根目录；单个 .json 路径按输出路径处理，根目录取默认值。
        if not os.path.isdir(only) and only.lower().endswith(".json"):
            return False, DEFAULT_SRC, only
        return False, only, DEFAULT_OUT
    return False, positional[0], positional[1]


def build_ui(locales):
    """在线与离线模式共用的 ui.* 文案合并逻辑。"""
    ui = {}
    for loc in locales:
        merged = {}
        for key, values in UI_TABLE.items():
            merged[key] = values.get(loc) or values["en-US"]
        for key, (zh, en, ja) in PAGE_STRINGS.items():
            merged[key] = zh if loc == "zh-CN" else ja if loc == "ja-JP" else en
        ui[loc] = merged
    return ui


def write_payload(out, payload):
    """UTF-8、与在线模式相同的序列化参数、同目录临时文件 + 原子替换。"""
    os.makedirs(os.path.dirname(out), exist_ok=True)
    tmp = out + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(payload, f, ensure_ascii=False, indent=1, sort_keys=True)
    os.replace(tmp, out)


def build_offline_payload():
    """只用内置常量生成同构 payload，不访问厂商目录或任何外部资源。"""
    locales = list(OFFLINE_LOCALES)
    strings = {loc: (dict(EN_VENDOR_FIX) if loc == "en-US" else {}) for loc in locales}
    return {
        "locales": locales,
        "displayNames": dict(OFFLINE_DISPLAY_NAMES),
        "strings": strings,
        "ui": build_ui(locales),
    }


def main():
    offline, root, out = parse_args(sys.argv[1:])
    out = os.path.abspath(out)
    if offline:
        payload = build_offline_payload()
        write_payload(out, payload)
        locales = payload["locales"]
        strings = payload["strings"]
        counts = [len(strings[loc]) for loc in locales]
        print("GEN_I18N_OK mode=offline locales=%d vendor_keys=%d..%d ui_keys=%d bytes=%d" %
              (len(locales), min(counts), max(counts), len(payload["ui"]["zh-CN"]), os.path.getsize(out)))
        return
    root = pathlib.Path(os.path.abspath(root))
    locales = sorted(p.name for p in os.scandir(root) if p.is_dir())
    display = json.load(open(os.path.join(root, "LanguageDisplayName.json"), encoding="utf-8-sig"))
    strings = {loc: load_locale(root, loc) for loc in locales}
    strings["en-US"].update(EN_VENDOR_FIX)
    ui = build_ui(locales)
    payload = {
        "locales": locales,
        "displayNames": display,
        "strings": strings,
        "ui": ui,
    }
    write_payload(out, payload)
    counts = [len(strings[loc]) for loc in locales]
    print("GEN_I18N_OK locales=%d vendor_keys=%d..%d ui_keys=%d bytes=%d" %
          (len(locales), min(counts), max(counts), len(ui["zh-CN"]), os.path.getsize(out)))


if __name__ == "__main__":
    main()

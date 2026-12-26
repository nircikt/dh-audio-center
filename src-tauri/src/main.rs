// 安装版不能带控制台窗口：0.4.x 全量 Rust 重写时丢了这条属性，导致 exe 的 PE
// 子系统是 console(3)，启动时和 Tauri 主窗口一起出现一个全黑的 ConsoleWindowClass。
// `--features console` 仍可显式构建带控制台的调试版（见 Cargo.toml 的 console feature）。
#![cfg_attr(
    not(any(debug_assertions, feature = "console")),
    windows_subsystem = "windows"
)]

fn main() {
    dh_audio_center_lib::run()
}

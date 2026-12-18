fn main() {
    // Windows 的 exe 图标资源由构建脚本嵌入。tauri_build 不跟踪 icons/icon.ico，
    // 只改图标不重跑构建脚本的话，exe 里仍是旧图标（任务栏 / 资源管理器都不变）。
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}

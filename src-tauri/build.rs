fn main() {
    println!("cargo:rerun-if-env-changed=DESKTOP_ORT_SHA256");
    tauri_build::build()
}

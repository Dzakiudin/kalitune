fn main() {
    // rust-embed butuh folder dist ada; buat kosong jika web belum dibangun.
    let _ = std::fs::create_dir_all("../web/dist");
    println!("cargo:rerun-if-changed=../web/dist");
}

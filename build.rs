//! Gives the program its icon, and the name that Windows shows for it.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=src/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("src/icon.ico")
        .set("FileDescription", "Surfast")
        .set("ProductName", "Surfast")
        .compile()
}

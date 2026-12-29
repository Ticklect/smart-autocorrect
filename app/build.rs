/// Gives the program file its icon and its name in Windows.
fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    winresource::WindowsResource::new()
        .set_icon("icon.ico")
        .set("ProductName", "Smart Autocorrect")
        .set("FileDescription", "Smart Autocorrect")
        .compile()
        .expect("the icon could not be added");
}

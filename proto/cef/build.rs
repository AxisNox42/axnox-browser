fn main() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../app/icons/icon-paper.ico");
    res.set("ProductName", "Lepton");
    res.set("FileDescription", "Lepton");
    res.compile().expect("windows resource");
}

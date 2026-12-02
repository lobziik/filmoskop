//! Forwards ESP-IDF build environment (linker args, cfgs) from esp-idf-sys.
fn main() {
    embuild::espidf::sysenv::output();
}

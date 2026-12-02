//! Sends the ESP-IDF build settings (linker arguments, cfg flags) from esp-idf-sys to cargo.
fn main() {
    embuild::espidf::sysenv::output();
}

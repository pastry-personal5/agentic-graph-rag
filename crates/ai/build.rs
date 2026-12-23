fn main() {
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    let lock = std::fs::read_to_string("../../Cargo.lock").expect("workspace lockfile");
    let package = lock
        .split("[[package]]")
        .find(|entry| entry.lines().any(|line| line == "name = \"alt-ai\""))
        .expect("alt-ai is pinned");
    let version = package
        .lines()
        .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
        .expect("alt-ai version");
    println!("cargo:rustc-env=AGR_ALT_AI_VERSION={version}");
}

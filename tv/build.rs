// Embed the themes, as the desktop app's build.rs does, and bring its translations here:
// they're looked for beside this package's Cargo.toml.
fn main() {
    // The 32-bit processors need the compiler's helpers for 64-bit atomics. And a symbol
    // nothing provides should stop the build, not the app as it starts.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        if let Some(library) = libatomic() {
            println!("cargo:rustc-link-arg={}", library.display());
        }
        println!("cargo:rustc-link-arg=-Wl,--no-undefined");
    }
    let root = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let locales = root.join("locales");
    println!("cargo:rerun-if-changed={}", locales.display());
    for language in std::fs::read_dir(&locales).expect("../locales").flatten() {
        let to = std::path::Path::new("locales").join(language.file_name());
        std::fs::create_dir_all(&to).unwrap();
        for file in std::fs::read_dir(language.path()).unwrap().flatten() {
            std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    }
    let dir = root.join("assets/themes/presets");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
        .unwrap_or_default();
    entries.sort();
    let mut out = String::from("&[\n");
    for p in entries {
        let id = p.file_stem().unwrap().to_string_lossy();
        out += &format!("    ({id:?}, include_str!({:?})),\n", p.canonicalize().unwrap().display().to_string());
    }
    out += "]\n";
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("theme_presets.rs"), out).unwrap();
}
/// The NDK's libatomic for a 32-bit target, by its full path: `-latomic` finds something
/// without the generic helpers OpenSSL calls.
fn libatomic() -> Option<std::path::PathBuf> {
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").ok()?.as_str() {
        "x86" => "i386",
        "arm" => "arm",
        _ => return None,
    };
    let prebuilt = std::path::Path::new(&std::env::var("ANDROID_NDK_ROOT").ok()?).join("toolchains/llvm/prebuilt");
    let below = |dir: std::path::PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let found = below(prebuilt)
        .flat_map(|host| below(host.join("lib/clang")))
        .map(|version| version.join("lib/linux").join(arch).join("libatomic.a"))
        .find(|library| library.exists());
    Some(found.expect("the NDK's libatomic.a"))
}

use std::process::Command;
fn main() {
    for f in ["ilots.rc", "ilots.ico", "ilots.manifest"] { println!("cargo:rerun-if-changed={f}"); }
    let o = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("res.o");
    // icône, version et manifeste ; avec l'outil de MinGW s'il est là, sinon on s'en passe
    for w in ["x86_64-w64-mingw32-windres", "windres"] {
        if Command::new(w).args(["ilots.rc", "-O", "coff", "-o"]).arg(&o).status().map(|s| s.success()).unwrap_or(false) {
            println!("cargo:rustc-link-arg-bins={}", o.display());
            return;
        }
    }
    println!("cargo:warning=windres introuvable : exécutable sans icône");
}

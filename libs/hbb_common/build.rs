fn main() {
    load_atomicdesk_env();
    let out_dir = format!("{}/protos", std::env::var("OUT_DIR").unwrap());

    std::fs::create_dir_all(&out_dir).unwrap();

    protobuf_codegen::Codegen::new()
        .pure()
        .out_dir(out_dir)
        .inputs(["protos/rendezvous.proto"])
        .include("protos")
        .customize(protobuf_codegen::Customize::default().tokio_bytes(true))
        .run()
        .expect("Codegen failed.");
}

// AtomicDesk: carrega segredos de build de um .env (gitignored) na raiz do
// workspace e injeta via rustc-env, pra que option_env! em config.rs os veja.
// Prioridade: variavel ja no ambiente (CI) > .env. Nunca entra em panico.
fn load_atomicdesk_env() {
    use std::{env, fs, path::PathBuf};
    let keys = ["ATOMICDESK_SERVER", "ATOMICDESK_SUPPORT_PASSWORD", "ATOMICDESK_KEY"];
    for k in keys {
        println!("cargo:rerun-if-env-changed={}", k);
    }
    let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") else { return };
    let mut dir = PathBuf::from(manifest);
    let mut env_file: Option<PathBuf> = None;
    for _ in 0..4 {
        let cand = dir.join(".env");
        if cand.is_file() { env_file = Some(cand); break; }
        match dir.parent() { Some(p) => dir = p.to_path_buf(), None => break }
    }
    let Some(env_file) = env_file else { return };
    println!("cargo:rerun-if-changed={}", env_file.display());
    let Ok(content) = fs::read_to_string(&env_file) else { return };
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if keys.contains(&k) && env::var(k).is_err() {
                let v = v.trim().trim_matches('"').trim_matches('\'');
                println!("cargo:rustc-env={}={}", k, v);
            }
        }
    }
}

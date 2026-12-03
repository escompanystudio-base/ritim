use std::fs;
use std::path::Path;

/// Sayfaya enjekte edilen JS dosyalarını tek bir pakette birleştirir.
/// Sıra: inject/core/*.js (alfabetik) ardından inject/plugins/*.js (alfabetik).
fn bundle_inject() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("inject");
    let mut out = String::from("(() => {\n");
    for sub in ["core", "plugins"] {
        let dir = root.join(sub);
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut files: Vec<_> = fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{} okunamadı: {e}", dir.display()))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().map(|x| x == "js").unwrap_or(false))
            .collect();
        files.sort();
        for f in files {
            println!("cargo:rerun-if-changed={}", f.display());
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            let body = fs::read_to_string(&f).unwrap();
            out.push_str(&format!(
                "\n// ---- {sub}/{name} ----\ntry {{\n{body}\n}} catch (e) {{ console.error('[Ritim] {name}', e); }}\n"
            ));
        }
    }
    out.push_str("\n})();\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("inject.js");
    fs::write(dest, out).unwrap();
}

/// Uygulama komutları. Uzak sayfa (music.youtube.com) bunları ancak capabilities/default.json'da
/// `allow-<komut>` izni verildiyse çağırabilir.
const COMMANDS: &[&str] = &[
    "player_update",
    "page_response",
    "nav_update",
    "get_catalog",
    "get_config",
    "get_player_state",
    "set_plugin",
    "set_general",
    "plugin_action",
    "player_command",
    "window_action",
    "fetch_text",
    "download",
    "open_external",
    "together_status",
    "together_suggest",
    "get_i18n",
    "audio_url",
];

fn main() {
    bundle_inject();
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri-build başarısız");
}

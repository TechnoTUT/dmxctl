//! 操作パネルの画面 (リポジトリ直下の web/ にある React) を単一のHTMLにビルドし、OUT_DIR/web/index.html に置く。
//! 3D プレビューに使う dmxsim (サブモジュール dmxsim/) の画面と three.js を集め、埋め込む一覧を OUT_DIR/preview_assets.rs に生成する。
//!
//! Node.js と npm が無い環境でも、ビルドとテストは止めない。そのときは、未ビルドであることを知らせるページを埋め込む。
//! 配布物では未ビルドのページが入らないよう、`DMXCTL_REQUIRE_WEB=1` なら npm が無いことをエラーにする。
//! `DMXCTL_CHECK_ONLY=1` の型チェックでは npm を呼ばない。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

const PLACEHOLDER: &str = r#"<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>DMX Controller</title></head>
<body style="font-family:sans-serif;padding:24px">
<h1>操作パネルは未ビルドです</h1>
<p>このビルドには、操作パネルの画面が含まれていません。Node.js 20 系は 20.19 以降、または 22.12 以降を導入してから、もう一度ビルドしてください。</p>
<p>API の <code>/api/state</code> と <code>/api/cmd</code> は利用できます。</p>
</body></html>
"#;

fn env_set(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| !v.is_empty() && v != "0")
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// npm を実行する。起動できない (npm が無い) ときは Ok(false)、実行して失敗したときは panic
fn npm(web: &Path, args: &[&str], out: Option<&Path>) -> bool {
    // Windows では npm の実体が npm.cmd
    let program = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(web);
    if let Some(out) = out {
        cmd.env("DMXCTL_WEB_OUT", out);
    }
    match cmd.status() {
        Ok(s) if s.success() => true,
        Ok(s) => panic!("`npm {}` failed in {} ({s}).", args.join(" "), web.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => panic!("cannot run npm: {e}"),
    }
}

/// node_modules が package-lock.json より古い (git pull で依存が変わった) ときも入れ直す
fn deps_stale(web: &Path) -> bool {
    let installed = web.join("node_modules/.package-lock.json");
    match (modified(&installed), modified(&web.join("package-lock.json"))) {
        (Some(i), Some(l)) => i < l,
        (None, _) => true,
        _ => false,
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    for name in ["DMXCTL_CHECK_ONLY", "DMXCTL_REQUIRE_WEB", "PATH"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    web_panel(&manifest);
    preview(&manifest);
}

fn web_panel(manifest: &Path) {
    let web = manifest.join("../../web").canonicalize().expect("web/ directory not found");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("web");

    for path in ["src", "index.html", "package.json", "package-lock.json", "tsconfig.json", "vite.config.ts"] {
        println!("cargo:rerun-if-changed={}", web.join(path).display());
    }

    let built = if env_set("DMXCTL_CHECK_ONLY") {
        false
    } else {
        (!deps_stale(&web) || npm(&web, &["ci"], None)) && npm(&web, &["run", "build"], Some(&out))
    };
    if built {
        return;
    }
    if env_set("DMXCTL_REQUIRE_WEB") {
        panic!("npm was not found, but DMXCTL_REQUIRE_WEB is set. Install Node.js 20.19+ (20.x) or 22.12+ to build the web panel in web/. See docs/development.md.");
    }
    if !env_set("DMXCTL_CHECK_ONLY") {
        println!("cargo:warning=npm was not found. The web panel in web/ is not built, and a placeholder page is embedded. Install Node.js 20.19+ (20.x) or 22.12+ to build it.");
    }
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("index.html"), PLACEHOLDER).unwrap();
}

const PREVIEW_PLACEHOLDER: &str = r#"<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><title>3D プレビュー</title></head>
<body style="font-family:sans-serif;padding:24px">
<h1>3D プレビューは未ビルドです</h1>
<p>このビルドには、3D プレビューの画面が含まれていません。<code>git submodule update --init dmxsim</code> でサブモジュールを取得し、Node.js と npm を導入してから、もう一度ビルドしてください。</p>
</body></html>
"#;

/// dmxsim が読み込む three.js のファイル。ここから相対パスの import をたどって、必要なファイルのみを埋め込む
const THREE_ENTRIES: &[&str] = &[
    "build/three.module.js",
    "examples/jsm/postprocessing/EffectComposer.js",
    "examples/jsm/postprocessing/RenderPass.js",
    "examples/jsm/postprocessing/UnrealBloomPass.js",
    "examples/jsm/postprocessing/OutputPass.js",
];

fn preview(manifest: &Path) {
    let sim = manifest.join("../../dmxsim");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    for path in ["public", "config", "commons.svg", "package-lock.json"] {
        println!("cargo:rerun-if-changed={}", sim.join(path).display());
    }
    let fetched = sim.join("public/index.html").is_file();
    let ready = fetched && !env_set("DMXCTL_CHECK_ONLY") && (!deps_stale(&sim) || npm(&sim, &["ci", "--omit=dev"], None));
    let assets = if ready {
        preview_assets(&sim.canonicalize().unwrap())
    } else {
        if env_set("DMXCTL_REQUIRE_WEB") {
            if fetched {
                panic!("npm was not found, but DMXCTL_REQUIRE_WEB is set. Install Node.js to fetch three.js for the 3D preview in dmxsim/.");
            }
            panic!("dmxsim/ is empty, but DMXCTL_REQUIRE_WEB is set. Run `git submodule update --init dmxsim`.");
        }
        if !env_set("DMXCTL_CHECK_ONLY") {
            let why = if fetched { "npm was not found" } else { "the dmxsim/ submodule is not fetched" };
            println!("cargo:warning={why}. The 3D preview is not built, and a placeholder page is embedded.");
        }
        let page = out.join("preview_placeholder.html");
        std::fs::write(&page, PREVIEW_PLACEHOLDER).unwrap();
        vec![("/index.html".to_string(), page)]
    };
    let mut code = format!("/// 3D プレビューの画面が埋め込まれているか\npub const PREVIEW_BUILT: bool = {ready};\n");
    code.push_str("/// URL と内容。URL は dmxsim の server.mjs と同じ構成\npub static PREVIEW_ASSETS: &[(&str, &[u8])] = &[\n");
    for (url, file) in &assets {
        code.push_str(&format!("    ({url:?}, include_bytes!({:?})),\n", file.display().to_string()));
    }
    code.push_str("];\n");
    std::fs::write(out.join("preview_assets.rs"), code).unwrap();
}

/// 埋め込むファイルの URL と実際のパス。URL の構成は dmxsim の server.mjs の MOUNTS と同じにする
fn preview_assets(sim: &Path) -> Vec<(String, PathBuf)> {
    let mut assets = Vec::new();
    for (prefix, dir) in [("/", "public"), ("/config/", "config")] {
        let mut files: Vec<_> = std::fs::read_dir(sim.join(dir)).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for file in files {
            assets.push((format!("{prefix}{}", file.file_name().unwrap().to_str().unwrap()), file));
        }
    }
    // 図面は直下の svg・png のみ。server.mjs の /assets/ と同じ
    let mut plans: Vec<_> = std::fs::read_dir(sim).unwrap().flatten().map(|e| e.path())
        .filter(|p| p.is_file() && matches!(p.extension().and_then(|e| e.to_str()), Some("svg" | "png"))).collect();
    plans.sort();
    for file in plans {
        assets.push((format!("/assets/{}", file.file_name().unwrap().to_str().unwrap()), file));
    }
    let three = sim.join("node_modules/three");
    for rel in three_files(&three) {
        assets.push((format!("/vendor/three/{rel}"), three.join(&rel)));
    }
    assets
}

/// three.js のうち、THREE_ENTRIES から相対パスの import でたどれるファイル
fn three_files(three: &Path) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut todo: Vec<String> = THREE_ENTRIES.iter().map(|s| s.to_string()).collect();
    while let Some(rel) = todo.pop() {
        if !seen.insert(rel.clone()) {
            continue;
        }
        let text = std::fs::read_to_string(three.join(&rel)).unwrap_or_else(|e| panic!("cannot read three.js file {rel}: {e}"));
        let dir = Path::new(&rel).parent().unwrap().to_path_buf();
        for target in imports(&text) {
            if target.starts_with('.') {
                todo.push(normalize(&dir.join(target)));
            }
        }
    }
    seen.into_iter().collect()
}

/// `from '…'` と `import '…'` の指定先
fn imports(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for key in ["from", "import"] {
        let mut rest = text;
        while let Some(i) = rest.find(key) {
            rest = &rest[i + key.len()..];
            let trimmed = rest.trim_start();
            let Some(quote) = trimmed.chars().next().filter(|c| *c == '\'' || *c == '"') else { continue };
            if let Some(end) = trimmed[1..].find(quote) {
                found.push(&trimmed[1..1 + end]);
            }
        }
    }
    found
}

/// `a/b/../c` を `a/c` にする。区切りは常に `/`
fn normalize(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => { parts.pop(); }
            std::path::Component::Normal(s) => parts.push(s.to_str().unwrap().to_string()),
            _ => {}
        }
    }
    parts.join("/")
}

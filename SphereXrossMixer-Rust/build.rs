use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(out) = Command::new("where").arg("rc.exe").output() {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if !line.is_empty() {
                let p = PathBuf::from(line);
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }

    let roots = [
        PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin"),
        PathBuf::from(r"C:\Program Files\Windows Kits\10\bin"),
    ];

    for root in roots {
        if let Ok(entries) = fs::read_dir(&root) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            dirs.reverse();
            for d in dirs {
                let candidate = d.join("x64").join("rc.exe");
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());

    for asset in ["assets/logo.png", "assets/xross_btn.png", "assets/logo.ico"] {
        println!("cargo:rerun-if-changed={}", manifest_dir.join(asset).display());
    }

    let icon_path = manifest_dir.join("assets/logo.ico");
    if icon_path.exists() {
        if let Some(rc_path) = find_rc_exe() {
            let rc_file = out_dir.join("app_icon.rc");
            let res_file = out_dir.join("app_icon.res");
            let escaped_ico = icon_path.display().to_string().replace('\\', "\\\\");
            let rc_content = format!("1 ICON \"{}\"\n", escaped_ico);
            if fs::write(&rc_file, rc_content).is_ok() {
                if let Ok(st) = Command::new(&rc_path)
                    .args([
                        "/nologo",
                        "/fo",
                        res_file.to_str().unwrap(),
                        rc_file.to_str().unwrap(),
                    ])
                    .status()
                {
                    if st.success() && res_file.exists() {
                        println!("cargo:rustc-link-arg={}", res_file.display());
                    }
                }
            }
        }
    }
}

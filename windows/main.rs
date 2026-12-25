#![windows_subsystem = "windows"]
use std::{env, fs, io::BufReader, path::PathBuf, process::Command};
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: usize, text: *const u16, title: *const u16, flags: u32) -> i32;
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let exe = env::current_exe()?;
    let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA")?).join("Volna");
    fs::create_dir_all(&root)?;
    let dir = root.join(env!("VOLNA_BUILD"));
    if !dir.join("Volna.exe").is_file() {
        let tmp = root.join(format!("unpack-{}", std::process::id()));
        fs::create_dir(&tmp)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let mut zip = zip::ZipArchive::new(BufReader::new(fs::File::open(exe)?))?;
            zip.extract(&tmp)?;
            fs::rename(&tmp, &dir)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&tmp);
            if !dir.join("Volna.exe").exists() {
                result?;
            }
        }
    }
    let mut paths = vec![dir.clone()];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    Command::new(dir.join("Volna.exe"))
        .current_dir(&dir)
        .env("PATH", env::join_paths(paths)?)
        .env("GDK_PIXBUF_MODULE_FILE", dir.join("loaders.cache"))
        .env("XDG_DATA_DIRS", dir.join("share"))
        .env("GSETTINGS_SCHEMA_DIR", dir.join("share/glib-2.0/schemas"))
        .env("FONTCONFIG_FILE",dir.join("etc/fonts/fonts.conf"))
        .env("PANGOCAIRO_BACKEND", "fc")
        .env("GSK_RENDERER", "cairo")
        .spawn()?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        let msg: Vec<u16> = format!("Не удалось запустить Volna. {e}\0")
            .encode_utf16()
            .collect();
        let title: Vec<u16> = "Volna\0".encode_utf16().collect();
        unsafe {
            MessageBoxW(0, msg.as_ptr(), title.as_ptr(), 16);
        }
    }
}

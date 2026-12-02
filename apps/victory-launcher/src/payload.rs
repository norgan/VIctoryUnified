use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const FILES: &[(&str, &[u8])] = &[
    ("bindings.ini", include_bytes!("../../../bindings.ini")),
    ("LICENSE.txt", include_bytes!("../../../LICENSE")),
    ("THIRD_PARTY.md", include_bytes!("../../../THIRD_PARTY.md")),
    (
        "LICENSE-Streamline.txt",
        include_bytes!("../../../LICENSE-Streamline.txt"),
    ),
    ("LICENSE-zip.txt", include_bytes!("../LICENSE-zip.txt")),
    (
        "tools/setup-agility.ps1",
        include_bytes!("../../../tools/setup-agility.ps1"),
    ),
    (
        "tools/setup-dlss.ps1",
        include_bytes!("../../../tools/setup-dlss.ps1"),
    ),
    (
        "tools/setup-streamline.ps1",
        include_bytes!("../../../tools/setup-streamline.ps1"),
    ),
];

/// Where the launcher installs the runtime and keeps settings, caches and saves:
/// `VICTORY_UNIFIED_HOME` if set (a separate test install), else
/// `%LOCALAPPDATA%\VIctoryUnified\renderer-preview`.
pub fn data_home() -> io::Result<PathBuf> {
    if let Some(home) = std::env::var_os("VICTORY_UNIFIED_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    std::env::var_os("LOCALAPPDATA")
        .map(|path| PathBuf::from(path).join("VIctoryUnified").join("renderer-preview"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is unavailable"))
}

pub fn install(root: &Path) -> io::Result<()> {
    let launcher = std::env::current_exe()?;
    let runtime = launcher.with_file_name("victory.exe");
    let bytes = fs::read(&runtime)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", runtime.display())))?;
    for (relative, bytes) in [("bin/victory.exe", bytes.as_slice())]
        .into_iter()
        .chain(FILES.iter().copied())
    {
        let path = root.join(relative);
        if relative == "bindings.ini" && path.is_file() { continue; }
        if fs::read(&path).is_ok_and(|installed| installed == bytes) {
            continue;
        }
        fs::create_dir_all(path.parent().expect("payload path has a parent"))?;
        let tmp = path.with_extension(format!("install-{}", std::process::id()));
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, &path)
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&tmp);
            return Err(io::Error::new(
                error.kind(),
                format!("{}: {error}", path.display()),
            ));
        }
    }
    Ok(())
}

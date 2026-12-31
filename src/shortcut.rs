//! The desktop shortcut to the window. It is made here rather than in a script, because
//! WScript.Shell passes paths through the ANSI code page: with a Cyrillic user or folder name it
//! can save neither the shortcut nor the path to the program.

use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile,
};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
use windows::core::{HSTRING, Interface};

const FILE_NAME: &str = "Синхронний перекладач.lnk";

fn desktop() -> Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(PathBuf::from(text?))
    }
}

fn save(link: &Path, program: &Path, folder: &Path, icon: Option<&Path>) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell_link.SetPath(&HSTRING::from(program))?;
        shell_link.SetWorkingDirectory(&HSTRING::from(folder))?;
        if let Some(icon) = icon {
            shell_link.SetIconLocation(&HSTRING::from(icon), 0)?;
        }
        shell_link.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)?;
    }
    Ok(())
}

/// Creates the shortcut in `folder`, or on the desktop, and returns its path. The window's
/// program lies next to this one; the icon is in `assets`, in the same folder or above it.
pub fn create(folder: Option<&Path>) -> Result<PathBuf> {
    let program = std::env::current_exe()?.with_file_name("live-interpreter-gui.exe");
    ensure!(program.is_file(), "немає файлу {}", program.display());
    let home = program.ancestors().skip(1).find(|dir| dir.join("assets/icon.ico").is_file());
    let icon = home.map(|dir| dir.join("assets").join("icon.ico"));
    let working_folder = home.or(program.parent()).unwrap_or(Path::new("."));
    let link = match folder {
        Some(folder) => folder.join(FILE_NAME),
        None => desktop()?.join(FILE_NAME),
    };
    save(&link, &program, working_folder, icon.as_deref())
        .with_context(|| format!("не вдалося створити ярлик {}", link.display()))?;
    Ok(link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::STGM_READ;
    use windows::Win32::UI::Shell::SLGP_RAWPATH;

    #[test]
    fn cyrillic_paths_survive() {
        let dir = std::env::temp_dir().join("li ярлик тест");
        std::fs::create_dir_all(&dir).unwrap();
        let (link, program) = (dir.join(FILE_NAME), dir.join("програма.exe"));
        save(&link, &program, &dir, None).unwrap();
        let mut buffer = [0u16; 512];
        unsafe {
            let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shell_link.cast::<IPersistFile>().unwrap().Load(&HSTRING::from(link.as_path()), STGM_READ).unwrap();
            shell_link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).unwrap();
        }
        let length = buffer.iter().position(|&c| c == 0).unwrap();
        assert!(String::from_utf16_lossy(&buffer[..length]).ends_with(r"li ярлик тест\програма.exe"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

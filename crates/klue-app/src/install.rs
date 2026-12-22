//! Klue comes as a folder or an app, without an installer, so on launch it does what one
//! would: it shows in the Start menu or the app launcher, and `klue` and `klue-cli` work in
//! a terminal. Everything is this user's only, and redone only if Klue moved.
//!
//! - Windows: a Start menu shortcut and an App Paths entry (search, `start klue`), and a
//!   folder with both commands, added to the user's `Path`.
//! - macOS: links in /usr/local/bin, or in ~/.local/bin when that needs an administrator.
//! - Linux, from the .tar.gz: a launcher entry and links in ~/.local/bin. The .deb installs
//!   all of it by itself.

/// Released builds only: one from source is run from Cargo's folder.
pub fn register() {
    if option_env!("KLUE_VERSION").is_none() && !cfg!(windows) {
        return;
    }
    #[cfg(windows)]
    windows::register();
    #[cfg(unix)]
    unix::register();
}

#[cfg(unix)]
mod unix {
    use std::{
        io,
        path::{Path, PathBuf},
    };

    pub fn register() {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()) else { return };
        let Ok(exe) = std::env::current_exe().and_then(std::fs::canonicalize) else { return };
        let result = if cfg!(target_os = "macos") { macos(&home, &exe, Path::new("/usr/local/bin")) } else { linux(&home, &exe) };
        if let Err(e) = result {
            tracing::warn!("couldn't add klue to the system: {e}");
        }
    }

    /// `name` in `bin`, as a link to `target`; whether it's there now. Something else by that
    /// name is left alone.
    fn link(bin: &Path, name: &str, target: &Path) -> io::Result<bool> {
        let at = bin.join(name);
        if at == target {
            return Ok(true);
        }
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.is_symlink() => {
                let to = std::fs::read_link(&at)?;
                if to == target {
                    return Ok(true);
                }
                if !to.file_name().is_some_and(|n| n == "klue" || n == "klue-cli") {
                    return Ok(false);
                }
                std::fs::remove_file(&at)?;
            }
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => std::fs::create_dir_all(bin)?,
            Err(e) => return Err(e),
        }
        std::os::unix::fs::symlink(target, &at)?;
        tracing::info!("{} runs {}", at.display(), target.display());
        Ok(true)
    }

    fn on_path(dir: &Path) -> bool {
        std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == dir))
    }

    /// Writes `path` unless it says that already.
    fn write(path: &Path, content: &[u8]) -> io::Result<()> {
        if std::fs::read(path).is_ok_and(|now| now == content) {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, content)?;
        tracing::info!("wrote {}", path.display());
        Ok(())
    }

    /// First line of the files that are Klue's to rewrite.
    const OURS: &str = "# Written by Klue, which keeps it up to date.";

    fn linux(home: &Path, exe: &Path) -> io::Result<()> {
        // Outside the home folder it was installed by a package, or for everyone: that has its
        // own entries. Something only being tried from /tmp isn't there to stay.
        let (Some(dir), true) = (exe.parent(), exe.starts_with(home)) else { return Ok(()) };
        let bin = home.join(".local/bin");
        link(&bin, "klue", exe)?;
        let cli = dir.join("klue-cli");
        if cli.is_file() {
            link(&bin, "klue-cli", &cli)?;
        }
        if !on_path(&bin) {
            let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
            // Read when signing in, so terminals have it from the next time.
            write(&config.join("environment.d/60-klue.conf"), format!("{OURS}\nPATH=\"{}:$PATH\"\n", bin.display()).as_bytes())?;
        }

        let data = std::env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
        let entry = data.join("applications/klue.desktop");
        // One the user wrote or changed stays as it is.
        if std::fs::read_to_string(&entry).is_ok_and(|now| !now.starts_with(OURS)) {
            return Ok(());
        }
        let icon = data.join("icons/hicolor/256x256/apps/klue.png");
        write(&icon, crate::assets::APP_ICON_PNG)?;
        write(&entry, desktop_entry(exe, &icon).as_bytes())
    }

    /// packaging/linux/klue.desktop for this copy of Klue. `TryExec` hides it once the program
    /// is gone.
    fn desktop_entry(exe: &Path, icon: &Path) -> String {
        let value = |p: &Path| p.to_string_lossy().replace('\\', r"\\");
        // Quoted for Exec's own rules, then escaped as any value is.
        let quoted: String = exe.to_string_lossy().chars().flat_map(|c| if matches!(c, '"' | '`' | '$' | '\\') { vec!['\\', c] } else if c == '%' { vec!['%', '%'] } else { vec![c] }).collect();
        let exec = format!("\"{}\"", quoted.replace('\\', r"\\"));
        let mut out = format!("{OURS}\n");
        for line in include_str!("../../../packaging/linux/klue.desktop").lines() {
            match line {
                "Exec=klue" => out.push_str(&format!("Exec={exec}\nTryExec={}\n", value(exe))),
                "Icon=klue" => out.push_str(&format!("Icon={}\n", value(icon))),
                _ => out.push_str(&format!("{line}\n")),
            }
        }
        out
    }

    /// `system`: /usr/local/bin, on every Mac's `PATH` but often only an administrator's to change.
    fn macos(home: &Path, exe: &Path, system: &Path) -> io::Result<()> {
        // Still on the disk image, or where macOS runs a download it hasn't trusted yet.
        if exe.starts_with("/Volumes") || exe.components().any(|c| c.as_os_str() == "AppTranslocation") {
            return Ok(());
        }
        let Some(cli) = exe.parent().map(|d| d.join("klue-cli")).filter(|c| c.is_file()) else { return Ok(()) };
        // Both are klue-cli: `klue` on its own opens the app from there, as Finder would.
        if system.is_dir() && link(system, "klue", &cli).is_ok() && link(system, "klue-cli", &cli).is_ok() {
            return Ok(());
        }
        let bin = home.join(".local/bin");
        link(&bin, "klue", &cli)?;
        link(&bin, "klue-cli", &cli)?;
        add_to_profile(&home.join(".zprofile"))
    }

    /// Adds ~/.local/bin to the `PATH` in a shell's profile, unless it's there.
    fn add_to_profile(profile: &Path) -> io::Result<()> {
        let now = match std::fs::read_to_string(profile) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        if now.contains(".local/bin") {
            return Ok(());
        }
        let gap = if now.is_empty() || now.ends_with('\n') { "" } else { "\n" };
        use io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(profile)?.write_all(format!("{gap}\n# Added by Klue, for klue and klue-cli.\nexport PATH=\"$HOME/.local/bin:$PATH\"\n").as_bytes())?;
        tracing::info!("added ~/.local/bin to the PATH in {}", profile.display());
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn home() -> PathBuf {
            let dir = std::env::temp_dir().join(format!("klue-install-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::canonicalize(dir).unwrap()
        }

        fn program(path: &Path) -> PathBuf {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
            path.to_path_buf()
        }

        #[test]
        fn links_follow_klue_and_leave_others_alone() {
            let home = home();
            let bin = home.join(".local/bin");
            let first = program(&home.join("Downloads/klue-1/klue"));
            assert!(link(&bin, "klue", &first).unwrap());
            assert_eq!(std::fs::read_link(bin.join("klue")).unwrap(), first);
            // Klue moved.
            let second = program(&home.join("apps/klue/klue"));
            assert!(link(&bin, "klue", &second).unwrap());
            assert_eq!(std::fs::read_link(bin.join("klue")).unwrap(), second);
            // Klue living in that folder itself, someone else's file, and a link to something else.
            let there = program(&bin.join("klue-cli"));
            assert!(link(&bin, "klue-cli", &there).unwrap());
            assert!(!link(&bin, "klue-cli", &second).unwrap());
            std::fs::remove_file(bin.join("klue")).unwrap();
            std::os::unix::fs::symlink("/usr/bin/true", bin.join("klue")).unwrap();
            assert!(!link(&bin, "klue", &second).unwrap());
            assert_eq!(std::fs::read_link(bin.join("klue")).unwrap(), PathBuf::from("/usr/bin/true"));
            let _ = std::fs::remove_dir_all(home);
        }

        #[test]
        fn the_launcher_entry_runs_this_copy() {
            let entry = desktop_entry(Path::new("/home/me/My $apps/50%/klue"), Path::new("/home/me/icon.png"));
            assert!(entry.starts_with(OURS));
            assert!(entry.contains("[Desktop Entry]\n") && entry.contains("\nIcon=/home/me/icon.png\n") && entry.contains("\nStartupWMClass=klue\n"));
            assert!(entry.contains("\nExec=\"/home/me/My \\\\$apps/50%%/klue\"\nTryExec=/home/me/My $apps/50%/klue\n"), "{entry}");
        }

        #[test]
        fn a_mac_gets_both_commands_as_klue_cli() {
            let home = home();
            let app = program(&home.join("Applications/Klue.app/Contents/MacOS/klue"));
            let cli = program(&home.join("Applications/Klue.app/Contents/MacOS/klue-cli"));
            let to = |dir: &Path| ["klue", "klue-cli"].map(|n| std::fs::read_link(dir.join(n)).ok());
            // /usr/local/bin isn't there: a folder of the user's, and their profile.
            macos(&home, &app, &home.join("usr/local/bin")).unwrap();
            assert_eq!(to(&home.join(".local/bin")), [Some(cli.clone()), Some(cli.clone())]);
            assert!(std::fs::read_to_string(home.join(".zprofile")).unwrap().contains("export PATH=\"$HOME/.local/bin:$PATH\""));
            // It is, and it's the user's to change.
            let system = home.join("usr/local/bin");
            std::fs::create_dir_all(&system).unwrap();
            macos(&home, &app, &system).unwrap();
            assert_eq!(to(&system), [Some(cli.clone()), Some(cli)]);
            // Klue run from its disk image leaves nothing behind.
            macos(&home.join("other"), Path::new("/Volumes/Klue/Klue.app/Contents/MacOS/klue"), &system).unwrap();
            assert!(!home.join("other").exists());
            let _ = std::fs::remove_dir_all(home);
        }

        #[test]
        fn the_profile_gets_the_folder_once() {
            let home = home();
            let profile = home.join(".zprofile");
            std::fs::write(&profile, "export EDITOR=vim").unwrap();
            add_to_profile(&profile).unwrap();
            add_to_profile(&profile).unwrap();
            assert_eq!(std::fs::read_to_string(&profile).unwrap(), "export EDITOR=vim\n\n# Added by Klue, for klue and klue-cli.\nexport PATH=\"$HOME/.local/bin:$PATH\"\n");
            let _ = std::fs::remove_dir_all(home);
        }
    }
}

/// Whether a Windows `Path` has `folder` already.
#[cfg(any(windows, test))]
fn has_folder(path: &str, folder: &str) -> bool {
    let plain = |s: &str| s.trim().trim_matches('"').trim_end_matches('\\').to_lowercase();
    path.split(';').any(|f| plain(f) == plain(folder))
}

/// `folder` at the end of a Windows `Path`.
#[cfg(any(windows, test))]
fn with_folder(path: &str, folder: &str) -> String {
    if path.is_empty() || path.ends_with(';') { format!("{path}{folder}") } else { format!("{path};{folder}") }
}

#[cfg(windows)]
mod windows {
    use std::{
        error::Error,
        path::{Path, PathBuf},
    };

    use windows_registry::{CURRENT_USER, Type};

    const APP_PATHS: &str = klue_engine::launch::APP_PATHS;

    pub fn register() {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => {
                tracing::warn!("can't find Klue's program file: {e}");
                return;
            }
        };
        if let Err(e) = start_menu(&exe) {
            tracing::warn!("couldn't add Klue to the Start menu: {e}");
        }
        if option_env!("KLUE_VERSION").is_some()
            && let Err(e) = commands(&exe)
        {
            tracing::warn!("couldn't add klue and klue-cli to the Path: {e}");
        }
    }

    fn start_menu(exe: &Path) -> Result<(), Box<dyn Error>> {
        let exe_str = exe.to_str().ok_or("Klue's path isn't valid Unicode")?.to_string();
        let dir = exe.parent().and_then(|d| d.to_str()).ok_or("Klue's folder isn't valid Unicode")?.to_string();
        let programs = PathBuf::from(std::env::var_os("APPDATA").ok_or("no APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs");
        let shortcut = programs.join("Klue.lnk");

        let key = CURRENT_USER.create(APP_PATHS)?;
        if key.get_string("").ok().as_deref() == Some(exe_str.as_str()) && shortcut.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(&programs)?;
        let mut link = mslnk::ShellLink::new(exe)?;
        link.set_name(Some("Klue: your telecom quotas".into()));
        link.set_working_dir(Some(dir.clone()));
        link.set_icon_location(Some(exe_str.clone()));
        link.create_lnk(&shortcut)?;
        key.set_string("", &exe_str)?;
        key.set_string("Path", &dir)?;
        tracing::info!("added Klue to the Start menu ({})", shortcut.display());
        Ok(())
    }

    /// klue and klue-cli on the user's `Path`, in a folder of their own that stays put when
    /// Klue moves. Klue's folder wouldn't do: `klue` there is the app, which has no console.
    fn commands(exe: &Path) -> Result<(), Box<dyn Error>> {
        let cli = exe.with_file_name("klue-cli.exe");
        if !cli.is_file() {
            return Ok(());
        }
        let bin = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("no LOCALAPPDATA")?).join(r"Klue\bin");
        std::fs::create_dir_all(&bin)?;
        for name in ["klue.exe", "klue-cli.exe"] {
            let at = bin.join(name);
            if !same(&cli, &at) {
                crate::updater::replace(&at, &cli)?;
                tracing::info!("{} is up to date", at.display());
            }
            // Gone unless it's still running somewhere; the next start tries again.
            let _ = std::fs::remove_file(crate::updater::old_path(&at));
        }
        add_to_path(bin.to_str().ok_or("the folder's path isn't valid Unicode")?)
    }

    /// Copies keep the original's size and time.
    fn same(a: &Path, b: &Path) -> bool {
        let of = |p: &Path| std::fs::metadata(p).and_then(|m| Ok((m.len(), m.modified()?))).ok();
        of(a).is_some_and(|a| of(b) == Some(a))
    }

    fn add_to_path(folder: &str) -> Result<(), Box<dyn Error>> {
        /// ERROR_FILE_NOT_FOUND, as an HRESULT.
        const MISSING: i32 = 0x8007_0002_u32 as i32;
        let key = CURRENT_USER.create("Environment")?;
        // Kept as it was, `%VARIABLES%` and all. Not being able to read it isn't the same as
        // there being none.
        let (ty, path) = match key.get_value("Path") {
            Ok(value) => (value.ty(), String::try_from(value)?),
            Err(e) if e.code().0 == MISSING => (Type::ExpandString, String::new()),
            Err(e) => return Err(e.into()),
        };
        if super::has_folder(&path, folder) {
            return Ok(());
        }
        let path = super::with_folder(&path, folder);
        match ty {
            Type::String => key.set_string("Path", &path)?,
            _ => key.set_expand_string("Path", &path)?,
        }
        tracing::info!("added {folder} to the Path");
        // New terminals get it without signing in again. Each window may take a second.
        std::thread::spawn(|| {
            use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
            let area: Vec<u16> = "Environment\0".encode_utf16().collect();
            unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, area.as_ptr() as isize, SMTO_ABORTIFHUNG, 1000, std::ptr::null_mut()) };
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_path_gets_the_folder_once() {
        let bin = r"C:\Users\Me\AppData\Local\Klue\bin";
        assert_eq!(with_folder("", bin), bin);
        assert_eq!(with_folder(r"%USERPROFILE%\bin;", bin), format!(r"%USERPROFILE%\bin;{bin}"));
        let path = with_folder(r"C:\Tools;%USERPROFILE%\bin", bin);
        assert_eq!(path, format!(r"C:\Tools;%USERPROFILE%\bin;{bin}"));
        assert!(has_folder(&path, bin) && has_folder(r#"C:\a;"c:\users\me\appdata\local\klue\bin\" "#, bin));
        assert!(!has_folder(r"C:\Tools;C:\Users\Me\AppData\Local\Klue\bin2", bin) && !has_folder("", bin));
    }
}

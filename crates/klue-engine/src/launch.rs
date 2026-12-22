//! `klue`, typed in a terminal, is the app on its own and klue-cli with a command: `klue`
//! opens the window, `klue lines` lists the lines. Which program that starts depends on the
//! system, so both know the other's part.

/// What the app takes itself; anything else is klue-cli's.
pub const APP_FLAGS: [&str; 5] = ["--debug", "--demo", "--minimized", "--quick-view", "--after-update"];

/// Where Windows keeps the app's path, under the current user.
pub const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\Klue.exe";

/// Whether `klue` with `args` opens the app, rather than being klue-cli's.
pub fn opens_the_app<S: AsRef<str>>(args: &[S]) -> bool {
    // Finder used to start apps with their process number.
    args.iter().map(AsRef::as_ref).all(|a| APP_FLAGS.contains(&a) || a.starts_with("-psn_"))
}

#[cfg(test)]
mod tests {
    use super::opens_the_app;

    #[test]
    fn klue_opens_the_app_unless_asked_for_more() {
        assert!(opens_the_app::<&str>(&[]) && opens_the_app(&["--demo"]) && opens_the_app(&["--after-update", "--debug"]) && opens_the_app(&["-psn_0_1234"]));
        assert!(!opens_the_app(&["lines"]) && !opens_the_app(&["--demo", "show", "mom"]) && !opens_the_app(&["--help"]) && !opens_the_app(&["--version"]));
    }
}

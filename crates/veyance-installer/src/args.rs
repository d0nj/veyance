use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

#[derive(Clone, Default)]
pub struct Args {
    pub silent: bool,
    pub desktop_shortcut: bool,
    pub launch: bool,
    pub no_register: bool,
    pub dir: Option<PathBuf>,
    pub log: Option<PathBuf>,
}

impl Args {
    pub fn parse() -> Self {
        let mut args = Self::default();
        let flags: Vec<OsString> = std::env::args_os().skip(1).collect();
        let mut iter = flags.iter();
        let mut nsis_tail: Option<(&str, &[OsString])> = None;

        while let Some(flag) = iter.next() {
            match flag.to_str().unwrap_or_default() {
                "--silent" | "/S" => args.silent = true,
                "--desktop-shortcut" => args.desktop_shortcut = true,
                "--launch" => args.launch = true,
                "--no-register" => args.no_register = true,
                "--dir" => args.dir = iter.next().map(PathBuf::from),
                "--log" => args.log = iter.next().map(PathBuf::from),
                s if s.eq_ignore_ascii_case("/NCRC") => {}
                s if s.starts_with("/D=") || s.starts_with("/d=") => {
                    args.dir = Some(nsis_path(&s[3..]));
                    nsis_tail = Some((s, iter.as_slice()));
                    continue;
                }
                _ => continue,
            }
            nsis_tail = None;
        }

        if let Some(path) = nsis_tail.and_then(|(flag, rest)| raw_nsis_dir(flag, rest)) {
            args.dir = Some(path);
        }
        args
    }

    pub fn log(&self, line: &str) {
        let Some(path) = &self.log else {
            return;
        };
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "[setup pid {}] {line}", std::process::id());
        }
    }
}

fn raw_nsis_dir(flag: &str, rest: &[OsString]) -> Option<PathBuf> {
    if rest.is_empty() {
        return None;
    }
    let raw = veyance_win_install::raw_command_line()?;
    let tail = raw.trim_end_matches([' ', '\t']);
    let before = rest.iter().rev().try_fold(tail, |line, arg| {
        let prefix = line.strip_suffix(arg.to_str()?)?;
        prefix
            .ends_with([' ', '\t'])
            .then(|| prefix.trim_end_matches([' ', '\t']))
    })?;
    let prefix = before.strip_suffix(flag)?;
    prefix
        .ends_with([' ', '\t'])
        .then(|| nsis_path(&tail[prefix.len() + 3..]))
}

fn nsis_path(value: &str) -> PathBuf {
    let unquoted = value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(value);
    PathBuf::from(unquoted)
}

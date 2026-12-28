use std::path::Path;
use std::time::{Duration, Instant};

use veyance_win_install::{APP_NAME, EXE_NAME};

use crate::args::Args;
use crate::payload;

const CLOSE_GRACE: Duration = Duration::from_secs(10);

pub fn run() -> i32 {
    let args = Args::parse();
    let root = match &args.dir {
        Some(dir) => dir.clone(),
        None => match veyance_win_install::default_install_dir() {
            Ok(dir) => dir,
            Err(err) => {
                args.log(&err);
                return 1;
            }
        },
    };

    if !args.silent {
        return crate::pages::run(&root, &args);
    }

    match perform_install(&root, args.desktop_shortcut, &args) {
        Ok(()) => {
            let exe = root.join(EXE_NAME);
            if args.launch {
                launch(&root, &args)
            } else {
                if let Err(err) = veyance_win_install::prewarm_first_start(&exe) {
                    args.log(&format!("prewarm warning: {err}"));
                }
                0
            }
        }
        Err(err) => {
            args.log(&format!("install failed: {err}"));
            1
        }
    }
}

pub fn perform_install(root: &Path, desktop_shortcut: bool, args: &Args) -> Result<(), String> {
    if !payload::has_embedded_payload() {
        return Err(String::from(
            "This setup was built without an embedded Veyance payload.",
        ));
    }
    let started = Instant::now();
    let version = env!("CARGO_PKG_VERSION");
    args.log(&format!(
        "installing {APP_NAME} {version} into {}",
        root.display()
    ));

    let _lock = veyance_win_install::acquire_install_lock(root)?;
    let staging = veyance_win_install::beside(root, &format!("setup-{}", std::process::id()));

    let (closed, unpacked) = std::thread::scope(|scope| {
        let unpacker = scope.spawn(|| payload::extract_tar_zst(&staging));
        let closed = veyance_win_install::close_running_app(root, CLOSE_GRACE);
        let unpacked = match unpacker.join() {
            Ok(res) => res,
            Err(_) => Err(String::from("unpack worker panicked")),
        };
        (closed, unpacked)
    });

    if !closed {
        veyance_win_install::remove_dir_best_effort(&staging);
        return Err(format!(
            "{APP_NAME} is still running. Close it and try again."
        ));
    }

    let staged_app = match unpacked {
        Ok(dir) => dir,
        Err(err) => {
            veyance_win_install::remove_dir_best_effort(&staging);
            return Err(err);
        }
    };

    if let Err(err) = veyance_win_install::swap_install_dir(&staged_app, root) {
        veyance_win_install::remove_dir_best_effort(&staging);
        return Err(err);
    }
    veyance_win_install::remove_dir_best_effort(&staging);

    let (flush_res, reg_res) = std::thread::scope(|scope| {
        let flusher = scope.spawn(|| veyance_win_install::flush_binaries(root));
        let reg_res = if args.no_register {
            Ok(())
        } else {
            veyance_win_install::create_shortcuts(root, desktop_shortcut)
                .and_then(|()| veyance_win_install::register_uninstall_and_protocol(root, version))
        };
        let flush_res = match flusher.join() {
            Ok(res) => res,
            Err(_) => Err(String::from("flush worker panicked")),
        };
        (flush_res, reg_res)
    });

    match flush_res {
        Ok(n) => args.log(&format!("flushed {n} binaries")),
        Err(err) => args.log(&format!("flush warning: {err}")),
    }
    reg_res?;

    args.log(&format!(
        "installed {APP_NAME} {version} in {} ms",
        started.elapsed().as_millis()
    ));
    Ok(())
}

pub fn launch(root: &Path, args: &Args) -> i32 {
    let exe = root.join(EXE_NAME);
    match veyance_win_install::launch_detached(&exe) {
        Ok(pid) => {
            args.log(&format!("launched {} (pid {pid})", exe.display()));
            0
        }
        Err(err) => {
            args.log(&err);
            1
        }
    }
}

use std::env;
use std::io;
use std::process::{Command, ExitCode};

fn launch() -> io::Result<ExitCode> {
    let binary = env::current_exe()?.with_file_name(format!("crapy{}", env::consts::EXE_SUFFIX));
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|arg| arg == "crapy") {
        args.next();
    }
    let mut command = Command::new(binary);
    command.args(args);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec())
    }
    #[cfg(not(unix))]
    {
        Ok(ExitCode::from(command.status()?.code().unwrap_or(2) as u8))
    }
}

fn main() -> ExitCode {
    launch().unwrap_or_else(|error| {
        eprintln!("Cannot start the adjacent crapy executable ({error}). Run cargo install crapy --locked to install both commands.");
        ExitCode::from(2)
    })
}

use numera_gen_mcp::{
    devtools::supervisor::{Bounds, run},
    logging::Logger,
};
use std::{
    io::{self, Write},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

fn execute() -> io::Result<i32> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|arg| arg == "protect-secret") {
        let values = args[1..]
            .iter()
            .map(|value| {
                value
                    .to_str()
                    .map(str::to_owned)
                    .ok_or_else(|| io::Error::other("Protection options must be valid Unicode."))
            })
            .collect::<io::Result<Vec<_>>>()?;
        numera_gen_mcp::devtools::protect_secret::execute(&values)?;
        return Ok(0);
    }
    if args.first().is_some_and(|arg| arg == "identity") {
        let mut values = args[1..]
            .iter()
            .map(|value| {
                value
                    .to_str()
                    .map(str::to_owned)
                    .ok_or_else(|| io::Error::other("Identity options must be valid Unicode."))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let roots = values
            .iter()
            .enumerate()
            .filter(|(_, value)| value.as_str() == "--root")
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if roots.len() != 1 {
            return Err(io::Error::other(
                "Exactly one explicit identity root is required.",
            ));
        }
        let index = roots[0];
        let root = std::path::PathBuf::from(
            values
                .get(index + 1)
                .filter(|value| !value.starts_with("--"))
                .ok_or_else(|| io::Error::other("Explicit identity root is required."))?,
        );
        if !root.is_absolute() {
            return Err(io::Error::other("Identity root must be absolute."));
        }
        values.drain(index..index + 2);
        numera_gen_mcp::devtools::private_files::verify_ancestors(&root)?;
        if !root.is_dir() {
            return Err(io::Error::other(
                "Existing identity root directory required.",
            ));
        }
        let options = numera_gen_mcp::devtools::identity::Options::parse(&values)?;
        let metadata_only = options.action == "inspect" || options.dry_run;
        let report = if metadata_only {
            numera_gen_mcp::devtools::identity::execute(&root, &values, None)?
        } else {
            let logger = Logger::new(&root.join("logs"), "INFO");
            numera_gen_mcp::devtools::identity::execute(&root, &values, Some(&logger))?
        };
        println!("{report}");
        return Ok(0);
    }
    if args.first().is_some_and(|arg| arg == "setup") {
        let values = args[1..]
            .iter()
            .map(|value| {
                value.to_str().map(str::to_owned).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Setup options must be valid Unicode.",
                    )
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        let root = values
            .windows(2)
            .find(|pair| pair[0] == "--root")
            .map(|pair| std::path::PathBuf::from(&pair[1]))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Explicit installation root is required.",
                )
            })?;
        let root = root.canonicalize()?;
        let current = root
            .join("bin")
            .join(numera_gen_mcp::devtools::cargo_output::Binary::Server.filename());
        let previous = root.join("bin").join(if cfg!(windows) {
            "numera-gen-mcp.exe"
        } else {
            "numera-gen-mcp"
        });
        let legacy = root.join("bin").join(if cfg!(windows) {
            "numera-image-gen-mcp.exe"
        } else {
            "numera-image-gen-mcp"
        });
        // Signed historical installations retain their original distribution-owned filename.
        let executable = if current.is_file() {
            current
        } else if previous.is_file() {
            previous
        } else if legacy.is_file() {
            legacy
        } else {
            current
        };
        let report = numera_gen_mcp::devtools::setup::execute(
            &values,
            &executable,
            &std::env::vars().collect(),
        )
        .map_err(|err| {
            io::Error::other(format!(
                "Native setup failed ({}): {}",
                err.code, err.message
            ))
        })?;
        println!("{}", report.value);
        return Ok(0);
    }
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected bounded WALL_MS IDLE_MS --exec PROGRAM [ARGS...].",
        )
    };
    if args.len() < 5 || args[0] != "bounded" || args[3] != "--exec" {
        return Err(invalid());
    }
    let parse = |value: &std::ffi::OsStr| -> io::Result<u64> {
        let value = value.to_str().ok_or_else(invalid)?;
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(invalid());
        }
        value.parse().map_err(|_| invalid())
    };
    let bounds = Bounds::new(parse(&args[1])?, parse(&args[2])?)?;
    let root = std::env::current_dir()?.canonicalize()?;
    let logger = Logger::new(&root.join("logs"), "DEBUG");
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = runtime.spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal as unix_signal};
            let mut terminate = unix_signal(SignalKind::terminate())?;
            tokio::select! { result = tokio::signal::ctrl_c() => result?, _ = terminate.recv() => {} }
        }
        #[cfg(windows)]
        tokio::signal::ctrl_c().await?;
        signal.store(true, Ordering::Release);
        Ok::<(), io::Error>(())
    });
    let outcome = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            run(
                Command::new(&args[4]).args(&args[5..]),
                &root,
                bounds,
                &stop,
                &logger,
            )
        });
        runtime.block_on(async {
            while !worker.is_finished() {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        });
        worker
            .join()
            .map_err(|_| io::Error::other("Owned command supervisor failed."))?
    });
    listener.abort();
    let _ = runtime.block_on(listener);
    let outcome = outcome?;
    io::stdout().write_all(&outcome.stdout)?;
    io::stderr().write_all(&outcome.stderr)?;
    Ok(outcome.code)
}

pub(super) fn dispatch() -> ! {
    let code = execute()
        .and_then(|code| {
            io::stdout().flush()?;
            io::stderr().flush()?;
            Ok(code)
        })
        .unwrap_or_else(|error| {
            eprintln!(
                "Maintenance command failed ({:?}, OS code {:?}).",
                error.kind(),
                error.raw_os_error()
            );
            1
        });
    std::process::exit(code);
}

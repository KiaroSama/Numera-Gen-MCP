#[path = "devtools/main.rs"]
mod maintenance;

use numera_gen_mcp::{
    compat::value::json,
    config::{self, ConfigReload},
    error::{NumeraError, Result},
    logging::Logger,
    mcp::{application::Application, handler::Handler, transport::Stdio},
    runtime_paths::RuntimePaths,
};
use rmcp::ServiceExt;
use std::{
    collections::HashMap,
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio_util::sync::CancellationToken;

fn installation_root(executable: &Path) -> Result<PathBuf> {
    let directory = executable.parent().ok_or_else(NumeraError::runtime)?;
    // Ready releases can live at the installation root or its explicit bin subdirectory.
    let root = if directory.file_name().is_some_and(|n| n == "bin") {
        directory.parent().ok_or_else(NumeraError::runtime)?
    } else {
        directory
    };
    std::fs::canonicalize(root).map_err(|_| {
        NumeraError::new(
            "invalid_configuration",
            "Cannot resolve the installed application root.",
        )
    })
}

fn application(
    args: Vec<String>,
    root: &Path,
    env: HashMap<String, String>,
    runtime: RuntimePaths,
) -> Result<Arc<Application>> {
    let mut file = config::config_file(&args, &env, root)?;
    if !args
        .iter()
        .any(|a| a == "--config" || a.starts_with("--config="))
        && env.get("NUMERA_CONFIG").is_none_or(String::is_empty)
        && file.as_deref().is_some_and(|p| !p.exists())
    {
        file = Some(config::managed::initialize(root)?);
    }
    let mut pinned = args;
    if let Some(file) = &file {
        pinned.extend(["--config".into(), file.to_string_lossy().into_owned()]);
    }
    let config = config::load_config(&pinned, &env, root)?;
    let logger = Arc::new(Logger::with_retention(
        Path::new(
            config.value["logging"]["directory"]
                .as_str()
                .ok_or_else(NumeraError::runtime)?,
        ),
        config.value["logging"]["level"].as_str().unwrap_or("INFO"),
        config.value["logging"]["retentionDays"]
            .as_u64()
            .unwrap_or(14),
    ));
    let reload = file.map(|file| ConfigReload::new(config.clone(), file, pinned, env.clone()));
    Ok(Arc::new(Application::new(
        config,
        reload,
        logger,
        runtime,
        env,
        CancellationToken::new(),
    )?))
}

pub const DEFAULT_STUDIO_PORT: u16 = 22500;

fn split_open_args(args: &[String]) -> (bool, Vec<String>) {
    let mut open = false;
    let mut rest = Vec::with_capacity(args.len());
    for arg in args {
        match arg.as_str() {
            "--open" => open = true,
            "--no-open" | "--no-browser" => open = false,
            _ => rest.push(arg.clone()),
        }
    }
    (open, rest)
}

fn open_browser(url: &str, logger: &Logger) {
    let ok = url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "http" && matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
    });
    if !ok {
        return;
    }
    #[cfg(windows)]
    let status = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if status.is_err() {
        logger.log(
            "WARNING",
            "studio",
            "Could not launch the default browser automatically; open the printed URL manually.",
            json!({}),
        );
    }
}

async fn studio(
    args: &[String],
    root: &Path,
    env: HashMap<String, String>,
    runtime: RuntimePaths,
) -> Result<()> {
    let (should_open, cleaned) = split_open_args(args);
    let (port, params) = numera_gen_mcp::cli::http_settings::split_port_args(&cleaned)?;
    let listener = tokio::net::TcpListener::bind((
        std::net::Ipv4Addr::LOCALHOST,
        port.unwrap_or(DEFAULT_STUDIO_PORT),
    ))
    .await
    .map_err(|_| {
        NumeraError::new(
            "network_error",
            "Studio cannot bind to this local port. Choose a free port with --port.",
        )
    })?;
    let port = listener
        .local_addr()
        .map_err(|_| NumeraError::runtime())?
        .port();
    let app = application(params, root, env, runtime)?;
    let stop = app.stop.clone();
    let logger = app.logger.clone();
    let studio = numera_gen_mcp::studio::Studio::new(app, port)?;
    let entry = studio.entry();
    // Print a real OSC-8 Ctrl+Click hyperlink in interactive terminals without exposing a bare root URL trap.
    let is_tty = std::io::stdout().is_terminal();
    let use_color = is_tty && std::env::var_os("NO_COLOR").is_none();
    if use_color {
        let _ = writeln!(
            std::io::stdout().lock(),
            "\x1b]8;;{entry}\x1b\\{entry}\x1b]8;;\x1b\\"
        );
        let _ = writeln!(
            std::io::stdout().lock(),
            "\x1b[38;2;229;172;130m\x1b[1mNumera Gen {}\x1b[0m \x1b[32mStudio ready\x1b[0m — Ctrl+Click to open: \x1b]8;;{entry}\x1b\\\x1b[36mOpen Studio (127.0.0.1:{port})\x1b[0m\x1b]8;;\x1b\\ \x1b[2m— Press Ctrl+C to stop\x1b[0m",
            env!("CARGO_PKG_VERSION")
        );
    } else {
        writeln!(std::io::stdout().lock(), "{entry}").map_err(|_| NumeraError::runtime())?;
    }
    std::io::stdout()
        .flush()
        .map_err(|_| NumeraError::runtime())?;
    if should_open {
        open_browser(&entry, &logger);
    }
    let running = studio.serve(listener);
    tokio::pin!(running);
    tokio::select! {
        result=&mut running=>result,
        _=numera_gen_mcp::mcp::http_server::shutdown_signal()=>{stop.cancel();running.await}
    }
}

async fn http(
    args: Vec<String>,
    root: &Path,
    env: HashMap<String, String>,
    runtime: RuntimePaths,
) -> Result<()> {
    use numera_gen_mcp::{cli::http_settings, mcp::http_server};
    let port = http_settings::port(root, &args, &env)?;
    let (_, args) = http_settings::split_port_args(&args)?;
    let token = http_settings::token(root, &env)?;
    let application = application(args, root, env, runtime)?;
    let stop = application.stop.clone();
    let listener = http_server::bind(port).await?;
    eprintln!("Local MCP HTTP: http://127.0.0.1:{port}/mcp (authentication required).");
    let service = http_server::serve(
        listener,
        application,
        http_server::Options::new(port, token),
        stop.clone(),
    );
    tokio::pin!(service);
    tokio::select! {
        result = service.as_mut() => result,
        _ = http_server::shutdown_signal() => {stop.cancel(); service.await}
    }
}

async fn menu(root: &Path, env: &HashMap<String, String>, runtime: &RuntimePaths) -> Result<()> {
    use numera_gen_mcp::cli::menu::{MenuAction, step};
    let logger = Logger::new(&root.join("logs"), "INFO");
    loop {
        let action = step(
            root,
            env,
            &mut std::io::stdin().lock(),
            &mut std::io::stdout().lock(),
        )?;
        logger.log(
            "INFO",
            "menu",
            "Native menu action selected.",
            json!({"action":format!("{action:?}")}),
        );
        match action {
            MenuAction::Exit => return Ok(()),
            MenuAction::Continue => {}
            MenuAction::StartHttp { port } => {
                http(
                    vec!["--port".into(), port.to_string()],
                    root,
                    env.clone(),
                    runtime.clone(),
                )
                .await?;
            }
        }
    }
}

async fn bridge(
    args: Vec<String>,
    root: PathBuf,
    env: HashMap<String, String>,
    runtime: RuntimePaths,
) -> Result<()> {
    let application = application(args, &root, env, runtime)?;
    let logger = application.logger.clone();
    let stop = application.stop.clone();
    let handler = Handler::new(application.clone())?;
    let transport = Stdio::new(128 * 1024 * 1024, stop.clone());
    let service = handler
        .serve_with_ct(transport, stop.clone())
        .await
        .map_err(|_| {
            NumeraError::new("invalid_input", "MCP initialization failed.").stage("protocol")
        })?;
    logger.log(
        "INFO",
        "MCP",
        "Stdio server ready.",
        json!({"runtime":"Rust","version":env!("CARGO_PKG_VERSION")}),
    );
    let cancellation = service.cancellation_token();
    let mut waiting = Box::pin(service.waiting());
    tokio::select! {
        result=&mut waiting=>{result.map_err(|_|NumeraError::runtime())?;},
        _=tokio::signal::ctrl_c()=>{
            application.shutdown();cancellation.cancel();
            tokio::time::timeout(Duration::from_secs(8),&mut waiting).await.map_err(|_|NumeraError::new("request_timeout","MCP shutdown deadline exceeded."))?.map_err(|_|NumeraError::runtime())?;
        }
    }
    application.shutdown();
    logger.log("INFO", "MCP", "Server stopped.", json!({}));
    Ok(())
}

fn main() {
    if matches!(
        std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(|s| s.to_str()),
        Some("setup" | "protect-secret" | "identity" | "bounded")
    ) {
        maintenance::dispatch();
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if matches!(
        args.first().map(String::as_str),
        Some("--version" | "version")
    ) {
        println!("{}", numera_gen_mcp::build_identity::version("Numera-Gen"));
        return;
    }
    // The embedded logo is exposed as real output: referencing only its length lets the linker
    // drop the megabyte of image data, so `--logo` keeps the bytes genuinely present in the binary.
    if matches!(args.first().map(String::as_str), Some("--logo")) {
        match std::io::stdout().write_all(numera_gen_mcp::build_identity::LOGO) {
            Ok(()) => std::io::stdout().flush().ok(),
            Err(_) => std::process::exit(1),
        };
        return;
    }
    if matches!(args.first().map(String::as_str), Some("--help" | "help")) {
        println!(
            "Numera Gen {}\nUsage: Numera-Gen COMMAND [OPTIONS]\n  studio           Open the local browser workspace (default port 22500; --port N, --open, --no-open, --no-browser)\n  usage            Inspect costs, balances, and budget caps (--balance, --set-daily N, --set-monthly N, --enforce true|false)\n  gif              Build an animated GIF from Library images (--outputs id1,id2 | --spritesheet id --cols N --rows N, --fps N, --loop N, --width N)\n  gflow            Manage optional Google Flow CLI (status | install | update | login | models)\n  bridge           Serve MCP over stdio\n  http             Serve MCP on 127.0.0.1 at /mcp\n  call TOOL        Read a JSON object from stdin\n  readiness        Check configuration and MCP startup\n  cloudflare-relay Deploy or check a Cloudflare Worker relay (deploy | check)\n  menu             Manage local HTTP settings\n  register         Update a selected client's MCP entry\n  setup ACTION --root ABSOLUTE_ROOT [--dry-run] [OPTIONS]\n  protect-secret --path ABSOLUTE_FILE [--dry-run]\n  identity inspect|create|check --root ABSOLUTE_ROOT [OPTIONS]\n  bounded WALL_MS IDLE_MS --exec PROGRAM [ARGS...]\n  --version | --logo | --help\nUse --config ABSOLUTE_PATH or NUMERA_CONFIG to select a router file.",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    let is_subcommand = matches!(
        args.first().map(String::as_str),
        Some("call" | "gif" | "usage" | "gflow" | "cloudflare-relay" | "register")
    );
    let outcome = (|| {
        let executable = std::env::current_exe().map_err(|_| NumeraError::runtime())?;
        let root = installation_root(&executable)?;
        let runtime = RuntimePaths::new(&root)?;
        let mut env = std::env::vars().collect::<HashMap<_, _>>();
        for (key, value) in runtime.child_environment() {
            env.insert(key, value);
        }
        if args.first().is_some_and(|s| s == "register") {
            return numera_gen_mcp::cli::maintenance::register(&args[1..], &root, &executable);
        }
        // No target compiler/build/install or helper subprocess is required in production.
        let executor = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|_| NumeraError::runtime())?;
        if args
            .first()
            .is_some_and(|s| s == "readiness" || s == "diagnose")
        {
            let (report, ready) = executor.block_on(numera_gen_mcp::cli::readiness::run(
                &args[1..],
                &root,
                &env,
                &runtime,
                &executable,
            ))?;
            println!("{report}");
            return if ready {
                Ok(())
            } else {
                Err(NumeraError::new(
                    "readiness_blocked",
                    "Read-only readiness has unresolved blockers.",
                ))
            };
        }
        if args.first().is_some_and(|s| s == "cloudflare-relay") {
            let output = executor.block_on(numera_gen_mcp::cli::relay::run(
                &args[1..],
                &root,
                &env,
                &runtime,
            ))?;
            println!("{output}");
            return Ok(());
        }
        if args.first().is_some_and(|s| s == "gflow") {
            let output = executor.block_on(numera_gen_mcp::cli::gflow::run(&args[1..], &root))?;
            println!("{output}");
            return Ok(());
        }
        if args.first().is_some_and(|s| s == "usage") {
            let output = executor.block_on(numera_gen_mcp::cli::usage::run(
                &args[1..],
                &root,
                &env,
                &runtime,
            ))?;
            println!("{output}");
            return Ok(());
        }
        if args.first().is_some_and(|s| s == "gif") {
            let output = numera_gen_mcp::cli::gif::run(&args[1..], &root, &env)?;
            println!("{output}");
            return Ok(());
        }
        if args.first().is_some_and(|s| s == "studio") {
            return executor.block_on(studio(&args[1..], &root, env, runtime));
        }
        if args.first().is_some_and(|s| s == "call") {
            use std::io::Read;
            let name = args.get(1).ok_or_else(|| {
                NumeraError::new(
                    "invalid_input",
                    "Use call TOOL and supply a JSON object on stdin.",
                )
            })?;
            let mut raw = String::new();
            let cap = 128 * 1024 * 1024;
            std::io::stdin()
                .take(cap as u64 + 1)
                .read_to_string(&mut raw)
                .map_err(|_| NumeraError::new("invalid_input", "Supply a UTF-8 JSON object."))?;
            let input = numera_gen_mcp::compat::value::Value::parse_with_limit(&raw, cap)?;
            let app = application(args[2..].to_vec(), &root, env, runtime)?;
            let response = executor.block_on(app.call(name, input, &app.stop));
            app.shutdown();
            let response = response?;
            writeln!(std::io::stdout().lock(), "{response}").map_err(|_| NumeraError::runtime())?;
            return Ok(());
        }
        if args.first().is_some_and(|s| s == "http") {
            return executor.block_on(http(args[1..].to_vec(), &root, env, runtime));
        }
        if args.first().is_some_and(|s| s == "menu")
            || (args.is_empty() && std::io::stdin().is_terminal())
        {
            return executor.block_on(menu(&root, &env, &runtime));
        }
        let args = if args.first().is_some_and(|s| s == "bridge") {
            args[1..].to_vec()
        } else {
            args
        };
        executor.block_on(bridge(args, root, env, runtime))
    })();
    if let Err(error) = outcome {
        let msg = if is_subcommand {
            "Command failed."
        } else {
            "Server cannot start."
        };
        eprintln!(
            "{}",
            json!({"level":"ERROR","component":"startup","message":msg,"error":error})
        );
        std::process::exit(if error.code == "readiness_blocked" {
            2
        } else {
            1
        });
    }
}

#[cfg(test)]
mod launcher_tests {
    use super::*;

    #[test]
    fn default_studio_port_and_open_flags() {
        assert_eq!(DEFAULT_STUDIO_PORT, 22500);
        assert_eq!(
            split_open_args(&["--open".into(), "--port".into(), "21500".into()]),
            (true, vec!["--port".into(), "21500".into()])
        );
        assert_eq!(
            split_open_args(&["--open".into(), "--no-open".into()]),
            (false, vec![])
        );
        assert_eq!(
            split_open_args(&["--open".into(), "--no-browser".into()]),
            (false, vec![])
        );
        assert_eq!(
            split_open_args(&["--no-browser".into(), "--port".into(), "21500".into()]),
            (false, vec!["--port".into(), "21500".into()])
        );
        assert_eq!(split_open_args(&[]), (false, vec![]));
    }
}

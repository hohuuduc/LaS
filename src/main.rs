mod api;
mod assistant;
mod audio;
mod library;
mod library_api;
mod nemo;
mod recording;
mod settings;
mod transcript;

use std::{
    env, fs,
    io::{self, Write},
    net::Ipv4Addr,
    path::Path,
    thread,
};

use anyhow::{Context, Result, ensure};
use tokio::{net::TcpListener, sync::oneshot};

fn main() {
    if let Err(error) = run() {
        eprintln!("LaS: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let mut port = None;
    let mut desktop = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                let value = args.next().context("Missing value for --port")?.parse()?;
                ensure!(value != 0, "Port must be between 1 and 65535");
                port = Some(value);
            }
            "--desktop" => desktop = true,
            "--help" | "-h" => {
                println!(
                    "LaS [--port PORT]  Windows system-audio transcription with a local interface and API"
                );
                return Ok(());
            }
            _ => anyhow::bail!("Unknown argument {arg}"),
        }
    }
    ensure!(
        !desktop || port.is_none(),
        "--desktop uses a dynamic port and cannot be combined with --port"
    );
    let bind_port = if desktop { 0 } else { port.unwrap_or(8765) };

    let executable = env::current_exe()?.canonicalize()?;
    let root = executable
        .parent()
        .context("Executable has no parent folder")?;
    let temp = local_directory(root, "data/temp")?;
    let cuda_cache = local_directory(root, "data/cache/cuda")?;
    // These process-local settings are set before any thread or NVIDIA code starts.
    unsafe {
        env::set_var("TEMP", &temp);
        env::set_var("TMP", &temp);
        env::set_var("CUDA_CACHE_PATH", cuda_cache);
    }
    let root = root.to_path_buf();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async move {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, bind_port))
                .await
                .with_context(|| format!("Bind localhost:{bind_port}"))?;
            let address = listener.local_addr().context("Read local server address")?;
            let library = library::Library::open(&root)?;
            let settings = settings::Settings::open(&root)?;
            let desktop_shutdown = desktop.then(stdin_closed).transpose()?;
            let (state, worker) = recording::launch(root, temp, library.clone())?;
            if desktop {
                let mut stdout = io::stdout().lock();
                writeln!(stdout, "LAS_DESKTOP_READY http://{address}")?;
                stdout.flush()?;
            } else {
                println!("LaS is listening at http://{address}");
            }
            let shutdown_state = state.clone();
            let server = axum::serve(
                listener,
                api::router(state.clone(), library, settings, address.port()),
            )
            .with_graceful_shutdown(async move {
                if let Some(stdin) = desktop_shutdown {
                    tokio::select! {
                        _ = tokio::signal::ctrl_c() => {}
                        _ = stdin => {}
                    }
                } else {
                    let _ = tokio::signal::ctrl_c().await;
                }
                shutdown_state.stop_active();
            })
            .await;
            state.stop_active();
            drop(state);
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("Inference worker panicked"))?;
            server?;
            Ok(())
        })
}

fn stdin_closed() -> Result<oneshot::Receiver<()>> {
    let (closed, wait) = oneshot::channel();
    thread::Builder::new()
        .name("desktop-parent".into())
        .spawn(move || {
            let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
            let _ = closed.send(());
        })
        .context("Watch desktop parent stdin")?;
    Ok(wait)
}

fn local_directory(root: &Path, relative: &str) -> Result<std::path::PathBuf> {
    let mut directory = root.to_path_buf();
    for component in Path::new(relative).components() {
        directory.push(component);
        if !directory.exists() {
            fs::create_dir(&directory)
                .with_context(|| format!("Create {}", directory.display()))?;
        }
        directory = directory.canonicalize()?;
        ensure!(
            directory.is_dir() && directory.starts_with(root),
            "Directory must stay inside the portable folder: {}",
            directory.display()
        );
    }
    Ok(directory)
}

use clap::Parser;
use std::env;
use std::io::Write;

#[derive(Parser, Debug)]
#[command(name = "kubeli")]
#[command(author, version, about, long_about = None)]
pub struct Args {
    /// Run as MCP (Model Context Protocol) server for IDE integration
    #[arg(long)]
    pub mcp: bool,
}

pub fn initialize() -> Args {
    install_macos_panic_hook();
    configure_linux_webview();
    extend_path_with_common_cli_dirs();
    Args::parse()
}

/// Work around WebKitGTK EGL crashes on Linux.
///
/// Two separate failure modes exist:
///
/// 1. **Compositing mode** — WebKitGTK tries to create a hardware-accelerated
///    EGL display and aborts with `EGL_BAD_PARAMETER` when the GPU driver is
///    missing or incompatible. Fixed by `WEBKIT_DISABLE_COMPOSITING_MODE=1`.
///
/// 2. **DMA-BUF renderer** (WebKitGTK 2.42+) — A newer renderer allocates
///    buffers via GBM. On NVIDIA proprietary drivers with Wayland, GBM
///    support is often broken, causing `Could not create GBM EGL display:
///    EGL_SUCCESS` followed by SIGABRT. Fixed by
///    `WEBKIT_DISABLE_DMABUF_RENDERER=1`.
///
/// Both variables are only set when the user hasn't already provided them,
/// so users with working GPU setups can opt back in via the environment.
///
/// What this does **not** cover: an AppImage carries the WebKitGTK of the
/// machine that built it. If that copy is older than the host's Mesa, it
/// aborts during EGL setup before rendering is ever configured, so neither
/// variable helps — the abort happens no matter what they are set to. That
/// is a packaging problem, fixed by the second AppImage built on a newer
/// base (see `.github/workflows/publish.yml`) or by the .deb/.rpm, which
/// link against the system WebKitGTK. See #429.
///
/// See: https://github.com/nicbarker/clay/issues/224
///      https://bugs.webkit.org/show_bug.cgi?id=297921
///      https://bugs.webkit.org/show_bug.cgi?id=302796
fn configure_linux_webview() {
    #[cfg(target_os = "linux")]
    {
        // Direct stderr write: no tracing subscriber is installed yet. The
        // result is ignored because stderr may already be a closed pipe in
        // --mcp mode, and eprintln! would panic on that.
        if env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
            env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
            let _ = writeln!(
                std::io::stderr(),
                "Set WEBKIT_DISABLE_COMPOSITING_MODE=1 to prevent EGL display errors"
            );
        }
        if env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            let _ = writeln!(
                std::io::stderr(),
                "Set WEBKIT_DISABLE_DMABUF_RENDERER=1 to prevent GBM EGL display errors"
            );
        }
    }
}

pub fn install_rustls_provider() {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("Failed to install rustls crypto provider");
}

pub fn run_mcp_server() {
    let rt = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
    rt.block_on(async {
        if let Err(error) = crate::mcp::run_mcp_server().await {
            let _ = writeln!(std::io::stderr(), "MCP server error: {}", error);
            std::process::exit(1);
        }
    });
}

fn extend_path_with_common_cli_dirs() {
    use std::path::PathBuf;

    let mut paths: Vec<PathBuf> =
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();

    #[cfg(target_os = "macos")]
    const EXTRA_PATHS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin"];
    #[cfg(target_os = "linux")]
    const EXTRA_PATHS: &[&str] = &["/usr/local/bin"];
    #[cfg(target_os = "windows")]
    const EXTRA_PATHS: &[&str] = &[];

    let mut updated = false;
    for dir in EXTRA_PATHS {
        let candidate = PathBuf::from(dir);
        if candidate.exists() && !paths.iter().any(|path| path == &candidate) {
            paths.push(candidate);
            updated = true;
        }
    }

    if updated {
        if let Ok(joined) = env::join_paths(paths.clone()) {
            env::set_var("PATH", &joined);
            // Direct stderr write, result ignored: see configure_linux_webview.
            let _ = writeln!(
                std::io::stderr(),
                "Extended PATH with common CLI directories to support exec auth"
            );
        }
    }
}

fn install_macos_panic_hook() {
    #[cfg(target_os = "macos")]
    {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let msg = info.payload().downcast_ref::<&str>().copied().unwrap_or("");
            let loc = info
                .location()
                .map(|location| location.file())
                .unwrap_or("");

            if msg.contains("cannot unwind")
                || loc.contains("app_delegate")
                || (crate::app::tray::app_quit_requested() && loc.contains("panicking"))
            {
                extern "C" {
                    fn _exit(status: i32) -> !;
                }
                unsafe { _exit(0) };
            }

            default_hook(info);
        }));
    }
}

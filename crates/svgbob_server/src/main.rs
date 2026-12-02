use std::net::SocketAddr;
use svgbob_server::config::Config;

fn main() {
    if std::env::args().nth(1).as_deref() == Some(svgbob_server::worker::FLAG) {
        std::process::exit(svgbob_server::worker::main());
    }
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(serve(config));
}

async fn serve(config: Config) {
    let addr: SocketAddr = ([0, 0, 0, 0], config.port).into();
    eprintln!(
        "svgmark-server {} on http://{addr}, {} render slots, timeout {:?}, fonts {:?}",
        env!("CARGO_PKG_VERSION"),
        config.max_concurrent_renders,
        config.render_timeout,
        config.fonts.keys().collect::<Vec<_>>(),
    );
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind");
    axum::serve(listener, svgbob_server::app(config))
        .with_graceful_shutdown(shutdown())
        .await
        .expect("serve");
}

async fn shutdown() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM handler");
        tokio::select! {
            _ = ctrl_c => {},
            _ = term.recv() => {},
        }
    }
    #[cfg(not(unix))]
    let _ = ctrl_c.await;
}

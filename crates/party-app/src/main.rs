#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use std::env;
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::Arc;

    use axum::routing::get;
    use axum::Router;
    use leptos::logging::log;
    use leptos::prelude::*;
    use leptos_axum::{generate_route_list, LeptosRoutes};
    use party_app::app::{shell, App, AppState};
    use party_app::hub::Hub;
    use party_app::realtime::{player_ws, screen_ws};
    use party_app::register::game_modules;
    use party_core::Platform;

    let conf = get_configuration(None).unwrap();
    let mut leptos_options = conf.leptos_options;
    if let Ok(port) = env::var("PORT") {
        if let Ok(port) = port.parse::<u16>() {
            leptos_options.site_addr = SocketAddr::from(([0, 0, 0, 0], port));
        }
    }
    let addr = leptos_options.site_addr;
    let routes = generate_route_list(App);

    let database_path = env::var("DATABASE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("data/party.sqlite"));
    let (modules, question_store) = game_modules(&database_path);
    let platform = Arc::new(
        Platform::open(&database_path, modules).expect("abrir sqlite"),
    );
    let hub = Arc::new(Hub::new());
    // The scheduler is independent of browser connections; deadlines are
    // recovered from SQLite on the first tick after a process restart.
    let _deadline_worker = party_app::realtime::spawn_deadline_worker(platform.clone(), hub.clone());
    let state = AppState {
        leptos_options: leptos_options.clone(),
        platform: platform.clone(),
        hub: hub.clone(),
    };

    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/ws/player", get(player_ws))
        .route("/ws/screen", get(screen_ws))
        .nest_service(
            "/internal/amigos-de-merda",
            amigos_de_merda::admin::router(question_store),
        )
        .leptos_routes_with_context(
            &state,
            routes,
            {
                let platform = platform.clone();
                let hub = hub.clone();
                move || {
                    provide_context(platform.clone());
                    provide_context(hub.clone());
                }
            },
            {
                let leptos_options = leptos_options.clone();
                move || shell(leptos_options.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler::<AppState, _>(shell))
        .with_state(state);

    log!("listening on http://{addr}");
    log!("sqlite em {}", database_path.display());
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app.into_make_service())
        .await
        .unwrap();
}

#[cfg(not(feature = "ssr"))]
fn main() {}

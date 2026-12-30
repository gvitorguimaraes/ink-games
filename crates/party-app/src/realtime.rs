use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use futures_util::{SinkExt, StreamExt};
use party_types::WsServerMessage;
use serde::Deserialize;

use crate::app::AppState;
use crate::hub::Hub;
use party_core::Platform;

pub fn spawn_deadline_worker(
    platform: Arc<Platform>,
    hub: Arc<Hub>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(250));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let platform = platform.clone();
            match tokio::task::spawn_blocking(move || platform.advance_due()).await {
                Ok(Ok(batch)) => {
                    for mutation in batch.mutations {
                        hub.publish(&mutation);
                    }
                    for (room, err) in batch.errors {
                        eprintln!("deadline room {room}: {err}");
                    }
                }
                Ok(Err(err)) => eprintln!("deadline scan: {err}"),
                Err(err) => eprintln!("deadline worker: {err}"),
            }
        }
    })
}

#[derive(Deserialize)]
pub struct PlayerQuery {
    token: String,
}

#[derive(Deserialize)]
pub struct ScreenQuery {
    code: String,
}

pub async fn player_ws(
    ws: WebSocketUpgrade,
    Query(query): Query<PlayerQuery>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_player(socket, state, query.token))
}

pub async fn screen_ws(
    ws: WebSocketUpgrade,
    Query(query): Query<ScreenQuery>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_screen(socket, state, query.code))
}

async fn handle_player(socket: WebSocket, state: AppState, token: String) {
    let (view, mut rx) = match state.hub.connect_player(&state.platform, &token) {
        Ok(connected) => connected,
        Err(err) => {
            send_error(socket, err.to_string()).await;
            return;
        }
    };
    socket_loop_player(socket, view, &mut rx).await;
    drop(rx);
    if let Err(err) = state.hub.disconnect_player(&state.platform, &token) {
        eprintln!("player disconnect: {err}");
    }
}

async fn handle_screen(socket: WebSocket, state: AppState, code: String) {
    // Validate the code before creating a channel; then read again after subscribing.
    let initial = match state.platform.public_view(&code) {
        Ok(view) => view,
        Err(err) => {
            send_error(socket, err.to_string()).await;
            return;
        }
    };
    let room_code = initial.room_code.clone();
    let mut rx = state.hub.subscribe_screen(room_code.clone());
    let view = state.platform.public_view(&room_code).unwrap_or(initial);
    socket_loop_screen(socket, view, &mut rx).await;
    drop(rx);
    state.hub.release_screen(&room_code);
}

async fn send_error(mut socket: WebSocket, message: String) {
    if let Ok(payload) = serde_json::to_string(&WsServerMessage::Error { message }) {
        let _ = socket.send(Message::Text(payload.into())).await;
    }
}

async fn socket_loop_player(
    socket: WebSocket,
    initial: party_types::PlayerView,
    rx: &mut tokio::sync::watch::Receiver<Option<party_types::PlayerView>>,
) {
    let (mut sender, mut receiver) = socket.split();
    let mut revision = initial.public.revision;
    let payload =
        serde_json::to_string(&WsServerMessage::Player { view: initial }).unwrap_or_default();
    if sender.send(Message::Text(payload.into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            incoming = receiver.next() => {
                match incoming { None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return, _ => {} }
            }
            event = rx.changed() => {
                if event.is_err() { return; }
                let next = rx.borrow_and_update().clone();
                if let Some(view) = next {
                    if view.public.revision <= revision { continue; }
                    revision = view.public.revision;
                    let payload = serde_json::to_string(&WsServerMessage::Player { view }).unwrap_or_default();
                    if sender.send(Message::Text(payload.into())).await.is_err() { return; }
                }
            }
        }
    }
}

async fn socket_loop_screen(
    socket: WebSocket,
    initial: party_types::PublicView,
    rx: &mut tokio::sync::watch::Receiver<Option<party_types::PublicView>>,
) {
    let (mut sender, mut receiver) = socket.split();
    let mut revision = initial.revision;
    let payload =
        serde_json::to_string(&WsServerMessage::Public { view: initial }).unwrap_or_default();
    if sender.send(Message::Text(payload.into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            incoming = receiver.next() => {
                match incoming { None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return, _ => {} }
            }
            event = rx.changed() => {
                if event.is_err() { return; }
                let next = rx.borrow_and_update().clone();
                if let Some(view) = next {
                    if view.revision <= revision { continue; }
                    revision = view.revision;
                    let payload = serde_json::to_string(&WsServerMessage::Public { view }).unwrap_or_default();
                    if sender.send(Message::Text(payload.into())).await.is_err() { return; }
                }
            }
        }
    }
}

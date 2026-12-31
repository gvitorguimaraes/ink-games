use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::components::{Route, Router, Routes, A};
use leptos_router::hooks::use_params_map;
use leptos_router::path;
#[cfg(not(feature = "ssr"))]
use party_types::WsServerMessage;
use party_types::{GameInfo, PlayerView, PublicView};
use serde_json::json;

use crate::api::{
    create_room, fetch_player_view, fetch_public_view, join_room, list_games, submit_player_action,
};
use crate::games::amigos::{
    is_amigos, view_reveal_round_key, view_should_hold_reveal, AmigosHostManage, AmigosLobbyHost,
    AmigosPlayer, AmigosResults, AmigosScreen, AmigosScreenResults,
};
use crate::games::amigos_ui::{
    is_socios_landing, landing_shows_player_range, nickname_confirmed_message, should_open_results,
    REVEAL_HOLD_MS,
};
use crate::games::resenha_ui::{
    is_resenha, same_panel, same_screen, ResenhaHostActions, ResenhaLobbyHost, ResenhaPlayer,
    ResenhaScreen, TextDraft,
};
#[cfg(not(feature = "ssr"))]
use crate::session::ws_url;
use crate::session::{load_token, save_token};
use crate::theme::{game_icon_src, APP_LOGO_ALT, APP_LOGO_SRC, HOME_SUBTITLE, HOME_TITLE};

#[cfg(feature = "ssr")]
#[derive(Clone)]
pub struct AppState {
    pub leptos_options: leptos::config::LeptosOptions,
    pub platform: std::sync::Arc<party_core::Platform>,
    pub hub: std::sync::Arc<crate::hub::Hub>,
}

#[cfg(feature = "ssr")]
impl axum::extract::FromRef<AppState> for leptos::config::LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos_options.clone()
    }
}

pub fn shell(options: leptos::config::LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="pt-BR">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Stylesheet id="leptos" href="/pkg/party-app.css"/>
        <Title text="InkGames"/>
        <Router>
            <header class="top">
                <A href="/">
                    <img class="logo" src=APP_LOGO_SRC alt=APP_LOGO_ALT/>
                </A>
            </header>
            <main>
                <Routes fallback=|| view! { <p>"Página não encontrada."</p> }>
                    <Route path=path!("/") view=HomePage/>
                    <Route path=path!("/jogo/:path") view=GameLanding/>
                    <Route path=path!("/sala/:code") view=PlayerRoom/>
                    <Route path=path!("/sala/:code/resultado") view=ResultsRoom/>
                    <Route path=path!("/sala/:code/tela") view=GameScreen/>
                </Routes>
            </main>
        </Router>
    }
}

#[component]
fn HomePage() -> impl IntoView {
    let games = Resource::new(|| (), |_| async move { list_games().await });
    view! {
        <section class="panel">
            <h1>{HOME_TITLE}</h1>
            <p class="lead">{HOME_SUBTITLE}</p>
            <Suspense fallback=move || view! { <p>"Carregando jogos..."</p> }>
                {move || match games.get() {
                    Some(Ok(list)) if list.is_empty() => view! {
                        <p class="empty">"Nenhum jogo registrado. Adicione um módulo e registre-o em register.rs."</p>
                    }.into_any(),
                    Some(Ok(list)) => view! { <GameList games=list/> }.into_any(),
                    Some(Err(err)) => view! { <p class="error">{err.to_string()}</p> }.into_any(),
                    None => view! { <p>"Carregando jogos..."</p> }.into_any(),
                }}
            </Suspense>
        </section>
    }
}

#[component]
fn GameList(games: Vec<GameInfo>) -> impl IntoView {
    view! {
        <ul class="games">
            {games.into_iter().map(|game| {
                let href = format!("/jogo/{}", game.path);
                let icon = game_icon_src(&game.path);
                view! {
                    <li>
                        <A href=href>
                            <img class="game-icon" src=icon alt=""/>
                            <span class="game-copy">
                                <strong>{game.name}</strong>
                                <span>{format!("{}–{} jogadores", game.min_players, game.max_players)}</span>
                            </span>
                        </A>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn GameLanding() -> impl IntoView {
    let params = use_params_map();
    let games = Resource::new(|| (), |_| async move { list_games().await });
    let join_code = RwSignal::new(String::new());
    let error = RwSignal::new(Option::<String>::None);
    let create = Action::new(move |game_id: &String| {
        let game_id = game_id.clone();
        async move { create_room(game_id).await }
    });
    let join = Action::new(move |code: &String| {
        let code = code.clone();
        async move { join_room(code).await }
    });

    Effect::new(move |_| {
        if let Some(Ok(response)) = create.value().get() {
            save_token(&response.room_code, &response.token);
            let url = format!("/sala/{}", response.room_code);
            let _ = window().location().set_href(&url);
        }
        if let Some(Err(err)) = create.value().get() {
            error.set(Some(err.to_string()));
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(response)) = join.value().get() {
            save_token(&response.room_code, &response.token);
            let url = format!("/sala/{}", response.room_code);
            let _ = window().location().set_href(&url);
        }
        if let Some(Err(err)) = join.value().get() {
            error.set(Some(err.to_string()));
        }
    });

    view! {
        <Suspense fallback=move || view! { <p>"Carregando..."</p> }>
            {move || {
                let path = params.read().get("path").unwrap_or_default();
                let game = games.get().and_then(|r| r.ok()).and_then(|list| {
                    list.into_iter().find(|g| g.path == path)
                });
                match game {
                    None => view! { <p class="error">"Jogo não encontrado."</p> }.into_any(),
                    Some(game) => {
                        let game_id = game.id.clone();
                        let path = game.path.clone();
                        if is_socios_landing(&path) {
                            let create_id = game_id.clone();
                            view! {
                                <section class="panel game-landing">
                                    <h1>{game.name.clone()}</h1>
                                    <section class="landing-join">
                                        <h2>"Entrar em uma sala"</h2>
                                        <form
                                            class="join"
                                            on:submit=move |ev| {
                                                ev.prevent_default();
                                                join.dispatch(join_code.get());
                                            }
                                        >
                                            <label>
                                                "Código da sala"
                                                <input
                                                    type="text"
                                                    maxlength="3"
                                                    prop:value=move || join_code.get()
                                                    on:input=move |ev| join_code.set(event_target_value(&ev))
                                                />
                                            </label>
                                            <button type="submit">"Entrar"</button>
                                        </form>
                                    </section>
                                    <hr class="landing-divider"/>
                                    <section class="landing-create">
                                        <h2>"Criar sala"</h2>
                                        <button
                                            type="button"
                                            on:click=move |_| { create.dispatch(create_id.clone()); }
                                        >
                                            "Criar sala (você será o host)"
                                        </button>
                                    </section>
                                    <Show when=move || error.get().is_some()>
                                        <p class="error">{move || error.get().unwrap_or_default()}</p>
                                    </Show>
                                </section>
                            }.into_any()
                        } else {
                            let show_range = landing_shows_player_range(&path);
                            view! {
                                <section class="panel">
                                    <h1>{game.name.clone()}</h1>
                                    {show_range.then(|| view! {
                                        <p>{format!("{} a {} jogadores", game.min_players, game.max_players)}</p>
                                    })}
                                    <button
                                        type="button"
                                        on:click=move |_| { create.dispatch(game_id.clone()); }
                                    >
                                        "Criar sala (você será o host)"
                                    </button>
                                    <form
                                        class="join"
                                        on:submit=move |ev| {
                                            ev.prevent_default();
                                            join.dispatch(join_code.get());
                                        }
                                    >
                                        <label>
                                            "Código da sala"
                                            <input
                                                type="text"
                                                maxlength="3"
                                                prop:value=move || join_code.get()
                                                on:input=move |ev| join_code.set(event_target_value(&ev))
                                            />
                                        </label>
                                        <button type="submit">"Entrar"</button>
                                    </form>
                                    <Show when=move || error.get().is_some()>
                                        <p class="error">{move || error.get().unwrap_or_default()}</p>
                                    </Show>
                                </section>
                            }.into_any()
                        }
                    }
                }
            }}
        </Suspense>
    }
}

#[component]
fn PlayerRoom() -> impl IntoView {
    let params = use_params_map();
    let view = RwSignal::new(Option::<PlayerView>::None);
    let error = RwSignal::new(Option::<String>::None);
    let nickname = RwSignal::new(String::new());
    let nickname_ok = RwSignal::new(false);
    let token = RwSignal::new(Option::<String>::None);
    let reveal_unlocked = RwSignal::new(Option::<i64>::None);
    let reveal_armed = RwSignal::new(Option::<i64>::None);
    let resenha_text = RwSignal::new(TextDraft::default());
    let resenha_settings = RwSignal::new(None::<resenha::Settings>);
    let standings_open = RwSignal::new(false);
    let scored_open = RwSignal::new(false);
    let last_scroll_key = RwSignal::new(Option::<String>::None);
    let panel_view = Memo::new(move |previous: Option<&Option<PlayerView>>| {
        let next = view.get();
        if let (Some(Some(old)), Some(new)) = (previous, next.as_ref()) {
            if is_resenha(&new.public.game.id) && same_panel(old, new) {
                return Some(old.clone());
            }
        }
        next
    });

    Effect::new(move |_| {
        let code = params.read().get("code").unwrap_or_default();
        if code.is_empty() {
            return;
        }
        if let Some(saved) = load_token(&code) {
            token.set(Some(saved.clone()));
            leptos::task::spawn_local(async move {
                match fetch_player_view(saved).await {
                    Ok(v) => apply_player_view(view, v),
                    Err(err) => error.set(Some(err.to_string())),
                }
            });
        }
    });

    #[cfg(not(feature = "ssr"))]
    {
        Effect::new(move |_| {
            let Some(tok) = token.get() else { return };
            let Some(url) = ws_url(&format!("/ws/player?token={tok}")) else {
                return;
            };
            connect_ws(url, view, error);
        });
    }

    Effect::new(move |_| {
        let Some(current) = view.get() else { return };
        if !is_amigos(&current.public.game.id) {
            return;
        }
        arm_reveal_hold(
            &current.public.game_public,
            current.public.players.len(),
            reveal_unlocked,
            reveal_armed,
        );
        if is_amigos(&current.public.game.id) && should_open_results(&current.public.phase) {
            let url = format!("/sala/{}/resultado", current.public.room_code);
            let _ = window().location().set_href(&url);
        }
    });

    view! {
        <section class="panel">
            {move || match (token.get(), panel_view.get()) {
                (None, _) => {
                    let code = params.read().get("code").unwrap_or_default();
                    view! { <JoinExisting code=code error=error token=token view=view/> }.into_any()
                }
                (Some(_), None) => view! { <p>"Entrando na sala..."</p> }.into_any(),
                (Some(tok), Some(current)) => {
                    let hold_reveal = amigos_hold_reveal(&current.public, reveal_unlocked.get());
                    view! {
                        <PlayerPanel
                            current=current
                            token=tok
                            nickname=nickname
                            nickname_ok=nickname_ok
                            error=error
                            view=view
                            hold_reveal=hold_reveal
                            resenha_text=resenha_text
                            resenha_settings=resenha_settings
                            standings_open=standings_open
                            scored_open=scored_open
                            last_scroll_key=last_scroll_key
                        />
                    }.into_any()
                },
            }}
        </section>
    }
}

#[component]
fn JoinExisting(
    code: String,
    error: RwSignal<Option<String>>,
    token: RwSignal<Option<String>>,
    view: RwSignal<Option<PlayerView>>,
) -> impl IntoView {
    let join = Action::new(move |code: &String| {
        let code = code.clone();
        async move { join_room(code).await }
    });
    Effect::new(move |_| {
        if let Some(Ok(response)) = join.value().get() {
            save_token(&response.room_code, &response.token);
            token.set(Some(response.token.clone()));
            let t = response.token;
            leptos::task::spawn_local(async move {
                if let Ok(v) = fetch_player_view(t).await {
                    apply_player_view(view, v);
                }
            });
        }
        if let Some(Err(err)) = join.value().get() {
            error.set(Some(err.to_string()));
        }
    });
    view! {
        <h1>"Sala " {code.clone()}</h1>
        <p>"Você ainda não está nesta sala neste aparelho."</p>
        <button type="button" on:click=move |_| { join.dispatch(code.clone()); }>"Entrar"</button>
        <Show when=move || error.get().is_some()>
            <p class="error">{move || error.get().unwrap_or_default()}</p>
        </Show>
    }
}

#[component]
fn PlayerPanel(
    current: PlayerView,
    token: String,
    nickname: RwSignal<String>,
    nickname_ok: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    view: RwSignal<Option<PlayerView>>,
    hold_reveal: bool,
    resenha_text: RwSignal<TextDraft>,
    resenha_settings: RwSignal<Option<resenha::Settings>>,
    standings_open: RwSignal<bool>,
    scored_open: RwSignal<bool>,
    last_scroll_key: RwSignal<Option<String>>,
) -> AnyView {
    let code = current.public.room_code.clone();
    let screen_href = format!("/sala/{code}/tela");
    let phase_label = format!("{:?}", current.public.phase);
    let players = current.public.players.clone();
    let actions = current.available_actions.clone();
    let private = serde_json::to_string_pretty(&current.game_private).unwrap_or_default();
    let results = current
        .public
        .results
        .as_ref()
        .map(|v| serde_json::to_string_pretty(v).unwrap_or_default());
    let public_game = serde_json::to_string_pretty(&current.public.game_public).unwrap_or_default();
    let token_for_nick = token.clone();
    let token_for_actions = token.clone();
    let amigos = is_amigos(&current.public.game.id);
    let amigos_current = current.clone();
    let token_amigos = token.clone();
    let in_lobby = current.public.phase == party_types::PlatformPhase::Lobby;
    let is_host = current.is_host;

    let nickname_form = view! {
        <form
            class="nickname-form"
            on:submit=move |ev| {
                ev.prevent_default();
                let tok = token_for_nick.clone();
                let nick = nickname.get();
                nickname_ok.set(false);
                leptos::task::spawn_local(async move {
                    match submit_player_action(tok, "platform:nickname".into(), json!({ "nickname": nick })).await {
                        Ok(v) => {
                            error.set(None);
                            nickname_ok.set(true);
                            apply_player_view(view, v);
                        }
                        Err(err) => {
                            nickname_ok.set(false);
                            error.set(Some(err.to_string()));
                        }
                    }
                });
            }
        >
            <label>
                "Apelido"
                <input
                    type="text"
                    maxlength="20"
                    prop:value=move || nickname.get()
                    on:input=move |ev| nickname.set(event_target_value(&ev))
                />
            </label>
            <button type="submit">"Confirmar apelido"</button>
        </form>
    };

    let player_list = view! {
        <section class="lobby-players">
            <h2>"Jogadores"</h2>
            <ul class="players styled">
                {players.into_iter().map(|p| {
                    let nick = p.nickname.clone().unwrap_or_else(|| "(sem apelido)".into());
                    let flags = format!(
                        "{}{}",
                        if p.is_host { " host" } else { "" },
                        if p.connected { "" } else { " offline" }
                    );
                    view! { <li class="player-row">{nick}{flags}</li> }
                }).collect_view()}
            </ul>
        </section>
    };

    if is_resenha(&current.public.game.id) {
        if in_lobby {
            return view! {
                <h1>"Resenha · Sala " {code.clone()}</h1>
                <Show when=move || is_host>
                    <ResenhaLobbyHost current=current.clone() token=token.clone()
                        settings_draft=resenha_settings view=view error=error/>
                </Show>
                <section class="nickname-section"><h2>"Seu apelido"</h2>{nickname_form}</section>
                {player_list}
                <Show when=move || is_host>
                    <p class="host-screen-link"><A href=screen_href.clone()>"Abrir tela compartilhada"</A></p>
                </Show>
                <Show when=move || error.get().is_some()><p class="error">{move || error.get().unwrap_or_default()}</p></Show>
            }.into_any();
        }
        return view! {
            <h1>"Resenha · Sala " {code.clone()}</h1>
            <ResenhaPlayer current=current.clone() token=token.clone() text_draft=resenha_text view=view error=error/>
            <Show when=move || is_host>
                <ResenhaHostActions current=current.clone() token=token.clone() view=view error=error/>
                <p class="host-screen-link"><A href=screen_href.clone()>"Abrir tela compartilhada"</A></p>
            </Show>
            <Show when=move || error.get().is_some()><p class="error">{move || error.get().unwrap_or_default()}</p></Show>
        }.into_any();
    }

    if amigos && in_lobby {
        return view! {
            <h1>"Sala " {code.clone()}</h1>
            <Show when=move || is_host>
                <AmigosLobbyHost
                    current=amigos_current.clone()
                    token=token_amigos.clone()
                    view=view
                    error=error
                />
            </Show>
            <section class="nickname-section">
                <h2>"Seu apelido"</h2>
                {nickname_form}
            </section>
            <Show when=move || nickname_ok.get()>
                <p class="snackbar" role="status">{nickname_confirmed_message()}</p>
            </Show>
            {player_list}
            <Show when=move || is_host>
                <p class="host-screen-link">
                    <A href=screen_href.clone()>"Abrir tela compartilhada"</A>
                </p>
            </Show>
            <Show when=move || error.get().is_some()>
                <p class="error">{move || error.get().unwrap_or_default()}</p>
            </Show>
        }
        .into_any();
    }

    if amigos {
        return view! {
            <h1>"Sala " {code.clone()}</h1>
            <AmigosPlayer
                current=amigos_current.clone()
                token=token_amigos.clone()
                view=view
                error=error
                hold_reveal=hold_reveal
                standings_open=standings_open
                scored_open=scored_open
                last_scroll_key=last_scroll_key
            />
            <Show when=move || is_host>
                <AmigosHostManage
                    current=amigos_current.clone()
                    token=token_amigos.clone()
                    view=view
                    error=error
                />
            </Show>
            <Show when=move || is_host>
                <p class="host-screen-link">
                    <A href=screen_href.clone()>"Abrir tela compartilhada"</A>
                </p>
            </Show>
            <Show when=move || error.get().is_some()>
                <p class="error">{move || error.get().unwrap_or_default()}</p>
            </Show>
        }
        .into_any();
    }

    view! {
        <h1>"Sala " {code.clone()}</h1>
        <p class="meta">
            <span>{current.public.game.name.clone()}</span>
            " · "
            <span>{phase_label}</span>
        </p>
        <p>
            <A href=screen_href>"Abrir tela compartilhada"</A>
        </p>
        {player_list}
        {nickname_form}
        <div class="actions">
            {actions.into_iter().filter(|a| a.id != "platform:nickname" && a.id != "platform:settings").map(|action| {
                let id = action.id.clone();
                let label = action.label.clone();
                let tok = token_for_actions.clone();
                view! {
                    <button
                        type="button"
                        on:click=move |_| {
                            let id = id.clone();
                            let tok = tok.clone();
                            leptos::task::spawn_local(async move {
                                match submit_player_action(tok, id, json!({})).await {
                                    Ok(v) => { error.set(None); apply_player_view(view, v); }
                                    Err(err) => error.set(Some(err.to_string())),
                                }
                            });
                        }
                    >
                        {label}
                    </button>
                }
            }).collect_view()}
        </div>
        <h2>"Sua tela"</h2>
        <pre class="secret">{private.clone()}</pre>
        <h2>"Público do jogo"</h2>
        <pre>{public_game.clone()}</pre>
        {results.clone().map(|text| view! { <h2>"Resultados"</h2><pre>{text}</pre> })}
        <Show when=move || error.get().is_some()>
            <p class="error">{move || error.get().unwrap_or_default()}</p>
        </Show>
    }.into_any()
}

#[component]
fn ResultsRoom() -> impl IntoView {
    let params = use_params_map();
    let view = RwSignal::new(Option::<PlayerView>::None);
    let error = RwSignal::new(Option::<String>::None);
    let token = RwSignal::new(Option::<String>::None);
    let resenha_text = RwSignal::new(TextDraft::default());

    Effect::new(move |_| {
        let code = params.read().get("code").unwrap_or_default();
        if code.is_empty() {
            return;
        }
        if let Some(saved) = load_token(&code) {
            token.set(Some(saved.clone()));
            leptos::task::spawn_local(async move {
                match fetch_player_view(saved).await {
                    Ok(v) => apply_player_view(view, v),
                    Err(err) => error.set(Some(err.to_string())),
                }
            });
        }
    });

    #[cfg(not(feature = "ssr"))]
    {
        Effect::new(move |_| {
            let Some(tok) = token.get() else { return };
            let Some(url) = ws_url(&format!("/ws/player?token={tok}")) else {
                return;
            };
            connect_ws(url, view, error);
        });
    }

    Effect::new(move |_| {
        let Some(current) = view.get() else { return };
        if (is_amigos(&current.public.game.id) || is_resenha(&current.public.game.id))
            && !should_open_results(&current.public.phase) {
            let url = format!("/sala/{}", current.public.room_code);
            let _ = window().location().set_href(&url);
        }
    });

    view! {
        <section class="panel">
            {move || match (token.get(), view.get()) {
                (None, _) => view! { <p>"Entre na sala para ver o resultado."</p> }.into_any(),
                (Some(_), None) => view! { <p>"Carregando resultados..."</p> }.into_any(),
                (Some(tok), Some(current)) => {
                    let is_host = current.is_host;
                    let code = current.public.room_code.clone();
                    let screen_href = format!("/sala/{code}/tela");
                    if is_resenha(&current.public.game.id) {
                        return view! {
                            <ResenhaPlayer current=current.clone() token=tok.clone() text_draft=resenha_text view=view error=error/>
                            <Show when=move || is_host>
                                <ResenhaHostActions current=current.clone() token=tok.clone() view=view error=error/>
                                <p class="host-screen-link"><A href=screen_href.clone()>"Abrir tela compartilhada"</A></p>
                            </Show>
                        }.into_any();
                    }
                    view! {
                        <AmigosResults current=current.clone()/>
                        <Show when=move || is_host>
                            <AmigosHostManage
                                current=current.clone()
                                token=tok.clone()
                                view=view
                                error=error
                            />
                        </Show>
                        <Show when=move || is_host>
                            <p class="host-screen-link">
                                <A href=screen_href.clone()>"Abrir tela compartilhada"</A>
                            </p>
                        </Show>
                    }.into_any()
                }
            }}
            <Show when=move || error.get().is_some()>
                <p class="error">{move || error.get().unwrap_or_default()}</p>
            </Show>
        </section>
    }
}

#[component]
fn GameScreen() -> impl IntoView {
    let params = use_params_map();
    let view = RwSignal::new(Option::<PublicView>::None);
    let error = RwSignal::new(Option::<String>::None);
    let reveal_unlocked = RwSignal::new(Option::<i64>::None);
    let reveal_armed = RwSignal::new(Option::<i64>::None);
    let screen_view = Memo::new(move |previous: Option<&Option<PublicView>>| {
        let next = view.get();
        if let (Some(Some(old)), Some(new)) = (previous, next.as_ref()) {
            if is_resenha(&new.game.id) && same_screen(old, new) {
                return Some(old.clone());
            }
        }
        next
    });

    Effect::new(move |_| {
        let code = params.read().get("code").unwrap_or_default();
        if code.is_empty() {
            return;
        }
        leptos::task::spawn_local(async move {
            match fetch_public_view(code).await {
                Ok(v) => apply_public_view(view, v),
                Err(err) => error.set(Some(err.to_string())),
            }
        });
    });

    #[cfg(not(feature = "ssr"))]
    {
        Effect::new(move |_| {
            let code = params.read().get("code").unwrap_or_default();
            if code.is_empty() {
                return;
            }
            let Some(url) = ws_url(&format!("/ws/screen?code={code}")) else {
                return;
            };
            connect_public_ws(url, view, error);
        });
    }

    Effect::new(move |_| {
        let Some(current) = view.get() else { return };
        if !is_amigos(&current.game.id) {
            return;
        }
        arm_reveal_hold(
            &current.game_public,
            current.players.len(),
            reveal_unlocked,
            reveal_armed,
        );
    });

    view! {
        <section class="screen">
            {move || match screen_view.get() {
                None => view! { <p>"Carregando tela compartilhada..."</p> }.into_any(),
                Some(current) => {
                    if is_resenha(&current.game.id) {
                        view! { <ResenhaScreen current=current/> }.into_any()
                    } else if is_amigos(&current.game.id) {
                        if should_open_results(&current.phase) {
                            view! { <AmigosScreenResults current=current/> }.into_any()
                        } else {
                            let hold_reveal = amigos_hold_reveal(&current, reveal_unlocked.get());
                            view! { <AmigosScreen current=current hold_reveal=hold_reveal/> }.into_any()
                        }
                    } else {
                        let players = current.players.clone();
                        let public_game = serde_json::to_string_pretty(&current.game_public).unwrap_or_default();
                        let results = current.results.as_ref().map(|v| serde_json::to_string_pretty(v).unwrap_or_default());
                        view! {
                            <p class="eyebrow">{current.game.name.clone()}</p>
                            <h1>"Sala " {current.room_code.clone()}</h1>
                            <p class="phase">{format!("{:?}", current.phase)}</p>
                            <ul class="players big">
                                {players.into_iter().map(|p| {
                                    let nick = p.nickname.unwrap_or_else(|| "(sem apelido)".into());
                                    view! { <li>{nick}</li> }
                                }).collect_view()}
                            </ul>
                            <pre>{public_game}</pre>
                            {results.map(|text| view! { <pre class="results">{text}</pre> })}
                        }.into_any()
                    }
                }
            }}
            <Show when=move || error.get().is_some()>
                <p class="error">{move || error.get().unwrap_or_default()}</p>
            </Show>
        </section>
    }
}

/// HTTP action responses and WebSocket snapshots may arrive out of order.
/// Only accept snapshots at least as recent as the one already displayed.
pub(crate) fn apply_player_view(view: RwSignal<Option<PlayerView>>, next: PlayerView) {
    if view.with_untracked(|current| current.as_ref().is_none_or(|v| {
        v.public.room_code != next.public.room_code || v.public.revision <= next.public.revision
    })) {
        view.set(Some(next));
    }
}

fn apply_public_view(view: RwSignal<Option<PublicView>>, next: PublicView) {
    if view.with_untracked(|current| current.as_ref().is_none_or(|v| {
        v.room_code != next.room_code || v.revision <= next.revision
    })) {
        view.set(Some(next));
    }
}

#[cfg(not(feature = "ssr"))]
fn connect_ws(url: String, view: RwSignal<Option<PlayerView>>, error: RwSignal<Option<String>>) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    use web_sys::{MessageEvent, WebSocket};

    let Ok(ws) = WebSocket::new(&url) else { return };
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        let Some(text) = event.data().as_string() else {
            return;
        };
        match serde_json::from_str::<WsServerMessage>(&text) {
            Ok(WsServerMessage::Player { view: next }) => {
                error.set(None);
                apply_player_view(view, next);
            }
            Ok(WsServerMessage::Error { message }) => error.set(Some(message)),
            _ => {}
        }
    });
    ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
}

#[cfg(not(feature = "ssr"))]
fn connect_public_ws(
    url: String,
    view: RwSignal<Option<PublicView>>,
    error: RwSignal<Option<String>>,
) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    use web_sys::{MessageEvent, WebSocket};

    let Ok(ws) = WebSocket::new(&url) else { return };
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        let Some(text) = event.data().as_string() else {
            return;
        };
        match serde_json::from_str::<WsServerMessage>(&text) {
            Ok(WsServerMessage::Public { view: next }) => {
                error.set(None);
                apply_public_view(view, next);
            }
            Ok(WsServerMessage::Error { message }) => error.set(Some(message)),
            _ => {}
        }
    });
    ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
}

fn amigos_hold_reveal(public: &PublicView, unlocked: Option<i64>) -> bool {
    view_should_hold_reveal(&public.game_public, public.players.len())
        && unlocked != Some(view_reveal_round_key(&public.game_public))
}

fn arm_reveal_hold(
    game_public: &serde_json::Value,
    player_count: usize,
    unlocked: RwSignal<Option<i64>>,
    armed: RwSignal<Option<i64>>,
) {
    if !view_should_hold_reveal(game_public, player_count) {
        return;
    }
    let round_key = view_reveal_round_key(game_public);
    if unlocked.get_untracked() == Some(round_key) || armed.get_untracked() == Some(round_key) {
        return;
    }
    armed.set(Some(round_key));
    #[cfg(not(feature = "ssr"))]
    {
        use wasm_bindgen::closure::Closure;
        use wasm_bindgen::JsCast;
        let cb = Closure::once(move || {
            unlocked.set(Some(round_key));
        });
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            REVEAL_HOLD_MS as i32,
        );
        cb.forget();
    }
    #[cfg(feature = "ssr")]
    {
        let _ = (unlocked, REVEAL_HOLD_MS);
    }
}

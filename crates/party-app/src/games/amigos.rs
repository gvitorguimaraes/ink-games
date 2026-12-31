use crate::app::apply_player_view;
use leptos::prelude::*;
use party_types::{AvailableAction, PlatformPhase, PlayerPublic, PlayerView, PublicView};
use serde_json::{json, Value};

use crate::api::submit_player_action;
use crate::games::amigos_ui::{
    host_action_class, is_host_manage_action, leader_headline, match_scroll_key,
    match_scroll_target, ranking_rows, reveal_round_key, round_result_order, scored_question_lines,
    should_hold_reveal, show_question_card, string_list, winner_ids,
};
use amigos_de_merda::engine::{ACTION_VOTE, DEFAULT_ROUNDS};

pub fn is_amigos(game_id: &str) -> bool {
    game_id == amigos_de_merda::GAME_ID
}

pub fn view_should_hold_reveal(game_public: &Value, player_count: usize) -> bool {
    let stage = game_public
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("");
    let pending = string_list(&game_public["pending"]);
    let voted = string_list(&game_public["voted"]);
    should_hold_reveal(stage, &pending, &voted, player_count)
}

pub fn view_reveal_round_key(game_public: &Value) -> i64 {
    reveal_round_key(game_public)
}

#[component]
pub fn AmigosLobbyHost(
    current: PlayerView,
    token: String,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    let rounds = current_rounds(&current.public.settings);
    let rounds_signal = RwSignal::new(rounds);
    let token_settings = token.clone();
    let token_start = token.clone();
    let start_action = current
        .available_actions
        .iter()
        .find(|a| a.id == "platform:start")
        .cloned();
    let close_room = current
        .available_actions
        .iter()
        .find(|a| a.id == "platform:close")
        .cloned();

    view! {
        <section class="host-manage">
            <h2>"Gerenciamento"</h2>
            <label>
                "Rodadas (10 a 50)"
                <input
                    type="number"
                    min="10"
                    max="50"
                    prop:value=move || rounds_signal.get().to_string()
                    on:input=move |ev| {
                        if let Ok(n) = event_target_value(&ev).parse::<u32>() {
                            rounds_signal.set(n);
                        }
                    }
                />
            </label>
            <button
                type="button"
                on:click=move |_| {
                    let tok = token_settings.clone();
                    let n = rounds_signal.get();
                    leptos::task::spawn_local(async move {
                        match submit_player_action(tok, "platform:settings".into(), json!({ "rounds": n })).await {
                            Ok(v) => { error.set(None); apply_player_view(view, v); }
                            Err(err) => error.set(Some(err.to_string())),
                        }
                    });
                }
            >
                "Salvar rodadas"
            </button>
            {start_action.map(|action| {
                let tok = token_start.clone();
                let id = action.id.clone();
                view! {
                    <button
                        type="button"
                        on:click=move |_| {
                            let tok = tok.clone();
                            let id = id.clone();
                            leptos::task::spawn_local(async move {
                                match submit_player_action(tok, id, json!({})).await {
                                    Ok(v) => { error.set(None); apply_player_view(view, v); }
                                    Err(err) => error.set(Some(err.to_string())),
                                }
                            });
                        }
                    >
                        {action.label}
                    </button>
                }
            })}
            {close_room.map(|action| host_action_button(action, token, view, error))}
        </section>
    }
}

#[component]
pub fn AmigosHostManage(
    current: PlayerView,
    token: String,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    let phase = current.public.phase.clone();
    let actions: Vec<AvailableAction> = current
        .available_actions
        .iter()
        .filter(|a| is_host_manage_action(&a.id, &phase))
        .cloned()
        .collect();
    let next_round = actions
        .iter()
        .find(|a| a.id == amigos_de_merda::engine::ACTION_NEXT_ROUND)
        .cloned();
    let rest = actions
        .into_iter()
        .filter(|a| a.id != amigos_de_merda::engine::ACTION_NEXT_ROUND)
        .map(|action| host_action_button(action, token.clone(), view, error))
        .collect_view();
    view! {
        <hr class="match-divider host-scored-divider"/>
        <section class="host-manage compact">
            <h2>"Gerenciamento"</h2>
            {next_round.map(|action| {
                view! {
                    <div class="next-round-slot">
                        {host_action_button(action, token.clone(), view, error)}
                    </div>
                }
            })}
            <div class="actions">{rest}</div>
        </section>
    }
}

fn host_action_button(
    action: AvailableAction,
    token: String,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    let id = action.id.clone();
    let label = action.label.clone();
    let class = host_action_class(&action.id);
    view! {
        <button
            type="button"
            class=class
            on:click=move |_| {
                let id = id.clone();
                let tok = token.clone();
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
}

#[component]
pub fn AmigosPlayer(
    current: PlayerView,
    token: String,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
    hold_reveal: bool,
    standings_open: RwSignal<bool>,
    scored_open: RwSignal<bool>,
    last_scroll_key: RwSignal<Option<String>>,
) -> impl IntoView {
    let public = current.public.clone();
    let nick_by_id = nick_map(&public.players);
    let question = public
        .game_public
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let stage = public
        .game_public
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let submitted = current
        .game_private
        .get("submitted")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let pending = string_list(&public.game_public["pending"]);
    let voted = string_list(&public.game_public["voted"]);
    let standings = public
        .game_public
        .get("standings")
        .cloned()
        .unwrap_or(json!([]));
    let leaders = string_list(&public.game_public["round_leaders"]);
    let tally = public
        .game_public
        .get("round_tally")
        .cloned()
        .unwrap_or(json!({}));
    let others: Vec<PlayerPublic> = public
        .players
        .iter()
        .filter(|p| p.id != current.player_id)
        .cloned()
        .collect();
    let token_vote = token;
    let scored = scored_question_lines(&current.game_private);
    let players = public.players.clone();
    let round = public
        .game_public
        .get("round")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let rounds_total = public
        .game_public
        .get("rounds_total")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let card_visible = show_question_card(&question, &stage, hold_reveal);
    let question_view = if card_visible {
        view! { <QuestionCard question=question round=round rounds_total=rounds_total/> }.into_any()
    } else {
        view! { <></> }.into_any()
    };
    schedule_player_scroll(card_visible, hold_reveal, &stage, round, last_scroll_key);

    let body = if hold_reveal {
        reveal_loading()
    } else if stage == "voting" {
        let pending_items = pending
            .iter()
            .map(|id| {
                let name = nick_by_id.get(id).cloned().unwrap_or_else(|| id.clone());
                view! { <li>{name}" — pendente"</li> }
            })
            .collect_view();
        let vote_ui = if submitted {
            view! { <p class="vote-status">"Seu voto foi registrado."</p> }.into_any()
        } else {
            let buttons = others
                .into_iter()
                .map(|p| {
                    let tok = token_vote.clone();
                    let target = p.id.clone();
                    let name = p.nickname.clone().unwrap_or_else(|| "(sem apelido)".into());
                    view! {
                        <button
                            type="button"
                            on:click=move |_| {
                                let tok = tok.clone();
                                let target = target.clone();
                                leptos::task::spawn_local(async move {
                                    match submit_player_action(tok, ACTION_VOTE.into(), json!({ "target_id": target })).await {
                                        Ok(v) => { error.set(None); apply_player_view(view, v); }
                                        Err(err) => error.set(Some(err.to_string())),
                                    }
                                });
                            }
                        >
                            {name}
                        </button>
                    }
                })
                .collect_view();
            view! { <div class="votes game-actions">{buttons}</div> }.into_any()
        };
        view! {
            <div class="turn-stage">
                <p>{format!("Votos: {} feitos, {} pendentes", voted.len(), pending.len())}</p>
                <ul class="pending">{pending_items}</ul>
                {vote_ui}
            </div>
        }
        .into_any()
    } else if stage == "reveal" {
        reveal_board(&players, &tally, &leaders)
    } else {
        view! { <></> }.into_any()
    };

    view! {
        {question_view}
        {body}
        <hr class="match-divider"/>
        <Standings
            standings=standings
            players=players
            open=Some(standings_open)
        />
        <ScoredQuestions items=scored open=Some(scored_open)/>
    }
}

#[component]
pub fn AmigosScreen(current: PublicView, hold_reveal: bool) -> impl IntoView {
    let question = current
        .game_public
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let stage = current
        .game_public
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let pending = string_list(&current.game_public["pending"]);
    let voted = string_list(&current.game_public["voted"]);
    let leaders = string_list(&current.game_public["round_leaders"]);
    let tally = current
        .game_public
        .get("round_tally")
        .cloned()
        .unwrap_or(json!({}));
    let standings = current
        .game_public
        .get("standings")
        .cloned()
        .unwrap_or(json!([]));
    let nick_by_id = nick_map(&current.players);
    let results = current.results.clone();
    let players = current.players.clone();
    let name = current.game.name.clone();
    let round = current
        .game_public
        .get("round")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let rounds_total = current
        .game_public
        .get("rounds_total")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let stage_view = if hold_reveal {
        reveal_loading()
    } else if stage == "voting" {
        let items = pending
            .iter()
            .map(|id| {
                let n = nick_by_id.get(id).cloned().unwrap_or_else(|| id.clone());
                view! { <li>{n}" — pendente"</li> }
            })
            .collect_view();
        view! {
            <div class="turn-stage">
                <p>{format!("{} votaram · {} pendentes", voted.len(), pending.len())}</p>
                <ul class="players big">{items}</ul>
            </div>
        }
        .into_any()
    } else if stage == "reveal" {
        reveal_board(&players, &tally, &leaders)
    } else {
        view! { <></> }.into_any()
    };

    view! {
        <p class="eyebrow">{name}</p>
        {if show_question_card(&question, &stage, hold_reveal) {
            view! { <QuestionCard question=question round=round rounds_total=rounds_total/> }.into_any()
        } else {
            view! { <></> }.into_any()
        }}
        {stage_view}
        <hr class="match-divider"/>
        <Standings standings=standings players=players.clone() open=None/>
        {results.map(|r| view! { <FinalResults results=r players=players/> })}
    }
}

#[component]
pub fn AmigosScreenResults(current: PublicView) -> impl IntoView {
    let results = current.results.clone().unwrap_or(json!({}));
    let standings = current
        .game_public
        .get("standings")
        .cloned()
        .unwrap_or(json!([]));
    let ranking = ranking_rows(&results, &standings);
    let winners = winner_ids(&results, &ranking);
    let nick_by_id = nick_map(&current.players);
    let winner_names = winners
        .iter()
        .map(|id| nick_by_id.get(id).cloned().unwrap_or_else(|| id.clone()))
        .collect::<Vec<_>>();
    let headline = match winner_names.len() {
        0 => "Sem pontuação nesta partida".to_string(),
        1 => format!("Mais pontos: {}", winner_names[0]),
        _ => format!("Mais pontos: {}", winner_names.join(", ")),
    };
    let items = ranking
        .into_iter()
        .enumerate()
        .map(|(index, (id, score))| {
            let name = nick_by_id.get(&id).cloned().unwrap_or(id.clone());
            let class = if winners.contains(&id) {
                "score-card leader"
            } else {
                "score-card"
            };
            view! {
                <article class=class>
                    <span class="score-name">{format!("{}. {name}", index + 1)}</span>
                    <strong class="score-value">{format!("{score}")}</strong>
                    <span class="score-label">"pontos"</span>
                </article>
            }
        })
        .collect_view();
    view! {
        <section class="results-screen">
            <h1>"Resultados"</h1>
            <p class="leader-highlight">{headline}</p>
            <h2>"Ranking"</h2>
            <div class="score-cards">{items}</div>
        </section>
    }
}

#[component]
pub fn AmigosResults(current: PlayerView) -> impl IntoView {
    let results = current.public.results.clone().unwrap_or(json!({}));
    let standings = current
        .public
        .game_public
        .get("standings")
        .cloned()
        .unwrap_or(json!([]));
    let ranking = ranking_rows(&results, &standings);
    let winners = winner_ids(&results, &ranking);
    let nick_by_id = nick_map(&current.public.players);
    let closed = current.public.phase == PlatformPhase::Closed;
    let winner_names = winners
        .iter()
        .map(|id| nick_by_id.get(id).cloned().unwrap_or_else(|| id.clone()))
        .collect::<Vec<_>>();
    let headline = match winner_names.len() {
        0 => "Sem pontuação nesta partida".to_string(),
        1 => format!("Mais pontos: {}", winner_names[0]),
        _ => format!("Mais pontos: {}", winner_names.join(", ")),
    };
    let items = ranking
        .into_iter()
        .enumerate()
        .map(|(index, (id, score))| {
            let name = nick_by_id.get(&id).cloned().unwrap_or(id.clone());
            let class = if winners.contains(&id) {
                "score-card leader"
            } else {
                "score-card"
            };
            view! {
                <article class=class>
                    <span class="score-name">{format!("{}. {name}", index + 1)}</span>
                    <strong class="score-value">{format!("{score}")}</strong>
                    <span class="score-label">"pontos"</span>
                </article>
            }
        })
        .collect_view();
    let scored = scored_question_lines(&current.game_private);
    view! {
        <section class="results-screen">
            <h1>"Resultados"</h1>
            {closed.then(|| view! { <p class="meta">"Sala encerrada"</p> })}
            <p class="leader-highlight">{headline}</p>
            <h2>"Ranking"</h2>
            <div class="score-cards">{items}</div>
            <ScoredQuestions items=scored open=None/>
        </section>
    }
}

fn scored_questions_body(items: Vec<String>) -> AnyView {
    if items.is_empty() {
        view! { <p class="empty">"Nenhuma pergunta pontuada ainda."</p> }.into_any()
    } else {
        let rows = items
            .into_iter()
            .map(|line| view! { <li class="player-row">{line}</li> })
            .collect_view();
        view! { <ul class="players styled">{rows}</ul> }.into_any()
    }
}

#[component]
fn ScoredQuestions(items: Vec<String>, open: Option<RwSignal<bool>>) -> impl IntoView {
    match open {
        Some(open) => {
            let items_for_body = StoredValue::new(items.clone());
            view! {
                <section class="scored-questions">
                    <button
                        type="button"
                        class="dropdown-toggle"
                        aria-expanded=move || open.get().to_string()
                        on:click=move |_| open.update(|value| *value = !*value)
                    >
                        "Perguntas em que você pontuou"
                    </button>
                    <Show when=move || open.get()>
                        {move || scored_questions_body(items_for_body.get_value())}
                    </Show>
                </section>
            }
            .into_any()
        }
        None => view! {
            <section class="scored-questions">
                <h2>"Perguntas em que você pontuou"</h2>
                {scored_questions_body(items)}
            </section>
        }
        .into_any(),
    }
}

#[component]
fn QuestionCard(question: String, round: u64, rounds_total: u64) -> impl IntoView {
    let index = round.to_string();
    view! {
        <article id="question-card" class="question-card turn-stage" aria-label="Carta da pergunta">
            <div class="card-corner top">
                <span class="card-index">{index.clone()}</span>
                <span class="card-suit">"♠"</span>
            </div>
            <div class="card-face">
                <img class="card-mark" src="/sociosmerda_logo.png" alt=""/>
                <p class="card-kicker">{format!("Rodada {round} de {rounds_total}")}</p>
                <h2 class="question">{question}</h2>
            </div>
            <div class="card-corner bottom">
                <span class="card-index">{index}</span>
                <span class="card-suit">"♠"</span>
            </div>
        </article>
    }
}

fn reveal_loading() -> AnyView {
    view! {
        <div class="reveal-loading turn-stage" role="status">
            <div class="spinner"></div>
            <p>"Contando os votos..."</p>
        </div>
    }
    .into_any()
}

fn reveal_board(players: &[PlayerPublic], tally: &Value, leaders: &[String]) -> AnyView {
    let headline = leader_headline(leaders, players);
    let items = round_result_order(players, tally)
        .into_iter()
        .map(|p| {
            let count = tally.get(&p.id).and_then(Value::as_u64).unwrap_or(0);
            let name = p.nickname.clone().unwrap_or_else(|| "(sem apelido)".into());
            let leader = leaders.contains(&p.id);
            let class = if leader {
                "score-card leader"
            } else {
                "score-card"
            };
            view! {
                <article class=class>
                    <span class="score-name">{name}</span>
                    <strong class="score-value">{format!("{count}")}</strong>
                    <span class="score-label">"votos"</span>
                </article>
            }
        })
        .collect_view();
    view! {
        <div id="round-results" class="turn-stage reveal-board">
            <h2>"Revelação"</h2>
            <p class="leader-highlight">{headline}</p>
            <div class="score-cards">{items}</div>
        </div>
    }
    .into_any()
}

#[component]
fn Standings(
    standings: Value,
    players: Vec<PlayerPublic>,
    open: Option<RwSignal<bool>>,
) -> impl IntoView {
    match open {
        Some(open) => {
            let standings_for_cards = StoredValue::new(standings.clone());
            let players_for_cards = StoredValue::new(players.clone());
            view! {
                <section class="standings-dropdown">
                    <button
                        type="button"
                        class="dropdown-toggle"
                        aria-expanded=move || open.get().to_string()
                        on:click=move |_| open.update(|value| *value = !*value)
                    >
                        "Placar"
                    </button>
                    <Show when=move || open.get()>
                        {move || {
                            standings_cards(
                                standings_for_cards.get_value(),
                                players_for_cards.get_value(),
                            )
                        }}
                    </Show>
                </section>
            }
            .into_any()
        }
        None => view! {
            <h2>"Placar"</h2>
            {standings_cards(standings, players)}
        }
        .into_any(),
    }
}

fn standings_cards(standings: Value, players: Vec<PlayerPublic>) -> impl IntoView {
    let nick_by_id = nick_map(&players);
    let rows = standings.as_array().cloned().unwrap_or_default();
    let items = rows
        .into_iter()
        .map(|row| {
            let id = row
                .get("player_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let score = row.get("score").and_then(Value::as_u64).unwrap_or(0);
            let name = nick_by_id.get(&id).cloned().unwrap_or(id);
            view! {
                <article class="score-card">
                    <span class="score-name">{name}</span>
                    <strong class="score-value">{format!("{score}")}</strong>
                    <span class="score-label">"pontos"</span>
                </article>
            }
        })
        .collect_view();
    view! { <div class="score-cards">{items}</div> }
}

fn schedule_player_scroll(
    show_card: bool,
    hold_reveal: bool,
    stage: &str,
    round: u64,
    last_scroll_key: RwSignal<Option<String>>,
) {
    let Some(key) = match_scroll_key(show_card, hold_reveal, stage, round) else {
        return;
    };
    if last_scroll_key.get_untracked().as_deref() == Some(key.as_str()) {
        return;
    }
    last_scroll_key.set(Some(key));
    let Some(target) = match_scroll_target(show_card, hold_reveal, stage) else {
        return;
    };
    #[cfg(not(feature = "ssr"))]
    {
        use wasm_bindgen::closure::Closure;
        use wasm_bindgen::JsCast;
        let target = target.to_string();
        let cb = Closure::once(move || {
            if let Some(document) = window().document() {
                if let Some(element) = document.get_element_by_id(&target) {
                    element.scroll_into_view();
                }
            }
        });
        let _ = window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), 0);
        cb.forget();
    }
    #[cfg(feature = "ssr")]
    {
        let _ = target;
    }
}

#[component]
fn FinalResults(results: Value, players: Vec<PlayerPublic>) -> impl IntoView {
    let nick_by_id = nick_map(&players);
    let winners = results
        .get("winners")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let prefix = if winners.len() > 1 {
        "Vencedores: "
    } else {
        "Vencedor: "
    };
    let names = winners
        .into_iter()
        .map(|row| {
            let id = row
                .get("player_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            nick_by_id.get(&id).cloned().unwrap_or(id)
        })
        .collect::<Vec<_>>()
        .join(", ");
    view! {
        <h2>"Resultado final"</h2>
        <p class="winners leader-highlight">{prefix}{names}</p>
    }
}

fn current_rounds(settings: &Value) -> u32 {
    settings
        .get("rounds")
        .and_then(Value::as_u64)
        .map(|n| n as u32)
        .unwrap_or(DEFAULT_ROUNDS)
}

fn nick_map(players: &[PlayerPublic]) -> std::collections::HashMap<String, String> {
    players
        .iter()
        .map(|p| {
            (
                p.id.clone(),
                p.nickname.clone().unwrap_or_else(|| "(sem apelido)".into()),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::amigos_ui::{public_hides_vote_targets, REVEAL_HOLD_MS};
    use serde_json::json;

    #[test]
    fn hold_uses_public_pending_and_voted() {
        let voting = json!({
            "stage": "voting",
            "pending": ["b"],
            "voted": ["a"],
            "question_id": 3
        });
        assert!(!view_should_hold_reveal(&voting, 2));
        let closed_by_host = json!({
            "stage": "reveal",
            "pending": ["b"],
            "voted": ["a"],
            "question_id": 3,
            "round_tally": { "a": 0, "b": 1 }
        });
        assert!(!view_should_hold_reveal(&closed_by_host, 2));
        let all_voted = json!({
            "stage": "reveal",
            "pending": [],
            "voted": ["a", "b"],
            "question_id": 3,
            "round_tally": { "a": 1, "b": 1 }
        });
        assert!(view_should_hold_reveal(&all_voted, 2));
        assert_eq!(view_reveal_round_key(&all_voted), 3);
        assert_eq!(REVEAL_HOLD_MS, 2000);
        assert!(public_hides_vote_targets(&all_voted));
    }

    #[test]
    fn player_and_screen_use_question_card() {
        let src = include_str!("amigos.rs");
        assert!(src.contains("fn QuestionCard"));
        assert!(src.contains("class=\"question-card turn-stage\""));
        assert!(src.contains("show_question_card(&question, &stage, hold_reveal)"));
        assert!(src.contains("host-scored-divider"));
    }
}

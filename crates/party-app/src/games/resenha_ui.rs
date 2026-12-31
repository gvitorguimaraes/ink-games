use leptos::prelude::*;
use party_types::{PlatformPhase, PlayerPublic, PlayerView, PublicView};
use resenha::{
    Settings, ACTION_ANSWER, ACTION_CONTINUE, ACTION_DRAFT, ACTION_SKIP, ACTION_VOTE, SCORE_SCALE,
};
use serde_json::{json, Value};

use crate::{api::submit_player_action, app::apply_player_view};

pub fn is_resenha(id: &str) -> bool {
    id == resenha::GAME_ID
}

/// Kept in the room owner, not in the frequently refreshed player panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextDraft {
    phase_id: String,
    sequence: u64,
    text: String,
}

impl TextDraft {
    fn restore(phase_id: &str, private: &Value, local: Self) -> Self {
        let acknowledged = private["draft"]["sequence"].as_u64().unwrap_or(0);
        if local.phase_id == phase_id && local.sequence >= acknowledged {
            local
        } else {
            Self {
                phase_id: phase_id.to_owned(),
                sequence: acknowledged,
                text: private["draft"]["text"].as_str().unwrap_or("").to_owned(),
            }
        }
    }

    fn replace(&mut self, text: String, acknowledged: u64) {
        self.sequence = self.sequence.max(acknowledged).saturating_add(1);
        self.text = text;
    }
}

/// Keep the active text field mounted when only another player's progress
/// or an autosaved draft changes. The authoritative view is still updated.
pub fn same_panel(old: &PlayerView, new: &PlayerView) -> bool {
    let mut old = old.clone();
    let mut new = new.clone();
    for view in [&mut old, &mut new] {
        view.public.revision = 0;
        view.public.server_now_ms = 0;
        if let Some(data) = view.public.game_public.as_object_mut() {
            data.remove("submitted");
        }
        if let Some(data) = view.game_private.as_object_mut() {
            data.remove("draft");
        }
    }
    old == new
}

/// Don't rebuild the shared display (and its clock) for a private draft save.
pub fn same_screen(old: &PublicView, new: &PublicView) -> bool {
    let mut old = old.clone();
    let mut new = new.clone();
    for view in [&mut old, &mut new] {
        view.revision = 0;
        view.server_now_ms = 0;
    }
    old == new
}

#[cfg(not(feature = "ssr"))]
fn flush_draft(
    token: &str,
    phase_id: &str,
    draft: RwSignal<TextDraft>,
    view: RwSignal<Option<PlayerView>>,
    last_attempt: RwSignal<(u64, f64)>,
    urgent: bool,
) {
    let local = draft.get_untracked();
    if local.phase_id != phase_id || local.sequence == 0 {
        return;
    }
    let pending = view.with_untracked(|current| {
        current.as_ref().is_some_and(|current| {
            current
                .public
                .timer
                .as_ref()
                .is_some_and(|timer| timer.id == phase_id)
                && current
                    .available_actions
                    .iter()
                    .any(|action| action.id == ACTION_DRAFT)
                && local.sequence
                    > current.game_private["draft"]["sequence"]
                        .as_u64()
                        .unwrap_or(0)
        })
    });
    if !pending {
        return;
    }
    let now = js_sys::Date::now();
    let (sent_sequence, sent_at) = last_attempt.get_untracked();
    let elapsed = now - sent_at;
    // Coalesce frequent keystrokes, retry an unacknowledged version, and
    // flush every last-second edit without waiting for the interval.
    if (sent_sequence == local.sequence && elapsed < 750.0)
        || (sent_sequence != local.sequence && !urgent && elapsed < 180.0)
    {
        return;
    }
    last_attempt.set((local.sequence, now));
    let token = token.to_owned();
    let payload = json!({"_phase_id":phase_id,"sequence":local.sequence,"text":local.text});
    leptos::task::spawn_local(async move {
        // Expiration and manual submission can race with a draft request.
        // The server rejects it; the phase snapshot remains authoritative.
        if let Ok(next) = submit_player_action(token, ACTION_DRAFT.into(), payload).await {
            apply_player_view(view, next);
        }
    });
}

fn send(
    token: String,
    id: String,
    payload: Value,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
) {
    leptos::task::spawn_local(async move {
        match submit_player_action(token, id, payload).await {
            Ok(v) => {
                error.set(None);
                apply_player_view(view, v);
            }
            Err(err) => error.set(Some(err.to_string())),
        }
    });
}

fn number_field(
    label: &'static str,
    min: &'static str,
    max: &'static str,
    step: &'static str,
    draft: RwSignal<Option<Settings>>,
    default: Settings,
    get: fn(&Settings) -> f64,
    set: fn(&mut Settings, f64),
) -> AnyView {
    let fallback = default.clone();
    view! {
        <label>
            {label}
            <input type="number" min=min max=max step=step
                prop:value=move || get(&draft.get().unwrap_or_else(|| fallback.clone())).to_string()
                on:input=move |ev| {
                    if let Ok(value) = event_target_value(&ev).parse::<f64>() {
                        draft.update(|d| set(d.get_or_insert_with(|| default.clone()), value));
                    }
                }
            />
        </label>
    }
    .into_any()
}

#[component]
pub fn ResenhaLobbyHost(
    current: PlayerView,
    token: String,
    settings_draft: RwSignal<Option<Settings>>,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
) -> AnyView {
    let actual: Settings =
        serde_json::from_value(current.public.settings.clone()).unwrap_or_default();
    let saved = actual.clone();
    let players = current.public.players.len();
    let draft = settings_draft;
    let estimate_default = actual.clone();
    let validation_default = actual.clone();
    let save_default = actual.clone();
    let start_token = token.clone();
    let save_token = token.clone();
    let can_start = current
        .available_actions
        .iter()
        .any(|a| a.id == "platform:start");
    let n = |label, min, max, get: fn(&Settings) -> u32, set: fn(&mut Settings, u32)| {
        // Each field uses its own controlled signal, with integer parsing.
        let initial = actual.clone();
        let fallback = actual.clone();
        view! {
            <label>{label}
                <input type="number" min=min max=max step="1"
                    prop:value=move || get(&draft.get().unwrap_or_else(|| fallback.clone())).to_string()
                    on:input=move |ev| {
                        if let Ok(value) = event_target_value(&ev).parse::<u32>() {
                            draft.update(|d| set(d.get_or_insert_with(|| initial.clone()), value));
                        }
                    }
                />
            </label>
        }.into_any()
    };
    view! {
        <section class="host-manage resenha-settings">
            <h2>"Configurações"</h2>
            {n("Rodadas", "5", "50", |s| s.rounds, |s,v| s.rounds=v)}
            <details>
                <summary>"Configurações avançadas"</summary>
                <div class="resenha-config-grid">
                    {n("Resposta curta (s)", "15", "180", |s| s.short_seconds, |s,v| s.short_seconds=v)}
                    {n("Resposta longa (s)", "15", "240", |s| s.long_seconds, |s,v| s.long_seconds=v)}
                    {n("Votação (s)", "15", "120", |s| s.vote_seconds, |s,v| s.vote_seconds=v)}
                    {n("Cada etapa do Porque... (s)", "15", "180", |s| s.special_seconds, |s,v| s.special_seconds=v)}
                    {n("Revelação (s)", "3", "30", |s| s.reveal_seconds, |s,v| s.reveal_seconds=v)}
                    {n("Caracteres por resposta", "50", "500", |s| s.max_chars, |s,v| s.max_chars=v)}
                    {n("Eventos especiais (%)", "0", "50", |s| s.special_percent, |s,v| s.special_percent=v)}
                    {number_field("Multiplicador especial", "1", "2", "0.05", draft, actual.clone(), |s| s.special_multiplier, |s,v| s.special_multiplier=v)}
                    {number_field("Pontos por voto", "0.1", "10", "0.1", draft, actual.clone(), |s| s.points_per_vote, |s,v| s.points_per_vote=v)}
                    {number_field("Peso proporcional", "0", "5", "0.1", draft, actual.clone(), |s| s.preference_weight, |s,v| s.preference_weight=v)}
                    {n("Preferência para bônus (%)", "50", "100", |s| s.bonus_threshold, |s,v| s.bonus_threshold=v)}
                    {number_field("Bônus de preferência", "0", "10", "0.1", draft, actual.clone(), |s| s.preference_bonus, |s,v| s.preference_bonus=v)}
                    {n("Mínimo de eleitores para bônus", "1", "14", |s| s.bonus_min_eligible, |s,v| s.bonus_min_eligible=v)}
                </div>
                <button type="button" class="resenha-secondary" on:click=move |_| draft.set(Some(Settings::default()))>
                    "Restaurar padrões"
                </button>
            </details>
            <p class="meta">{move || {
                let s = draft.get().unwrap_or_else(|| estimate_default.clone());
                if !s.is_valid() { return "Confira os limites das configurações.".into(); }
                format!("{} especiais · até {} min", s.special_count(players), s.max_duration_seconds(players).div_ceil(60))
            }}</p>
            <button type="button" disabled=move || !draft.get().unwrap_or_else(|| validation_default.clone()).is_valid() on:click=move |_| {
                let selected = draft.get_untracked().unwrap_or_else(|| save_default.clone());
                send(save_token.clone(), "platform:settings".into(), json!(selected), view, error);
            }>"Salvar configurações"</button>
            <button type="button" disabled=move || !can_start || draft.get().is_some_and(|d| d != saved)
                on:click=move |_| {
                    send(start_token.clone(), "platform:start".into(), json!({}), view, error);
                }>"Iniciar partida"</button>
            <button type="button" class="btn-danger" on:click=move |_| {
                send(token.clone(), "platform:close".into(), json!({}), view, error);
            }>"Encerrar sala"</button>
        </section>
    }.into_any()
}

#[component]
pub fn PhaseCountdown(current: PublicView) -> impl IntoView {
    let initial = current
        .timer
        .as_ref()
        .map(|t| (t.deadline_at_ms - current.server_now_ms).max(0))
        .unwrap_or(0);
    let remaining = RwSignal::new(initial);
    #[cfg(not(feature = "ssr"))]
    {
        let started = js_sys::Date::now();
        if let Ok(handle) = set_interval_with_handle(
            move || {
                let elapsed = (js_sys::Date::now() - started).max(0.0) as i64;
                remaining.set((initial - elapsed).max(0));
            },
            std::time::Duration::from_millis(200),
        ) {
            on_cleanup(move || handle.clear());
        }
    }
    view! {
        <p class="resenha-clock" role="timer">
            {move || {
                let seconds = (remaining.get() + 999) / 1000;
                format!("{:02}:{:02}", seconds / 60, seconds % 60)
            }}
        </p>
    }
}

fn name(players: &[PlayerPublic], id: &str) -> String {
    players
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.nickname.clone())
        .unwrap_or_else(|| "Jogador".into())
}

fn fmt_score(points: i64, detailed: bool) -> String {
    let value = points as f64 / SCORE_SCALE as f64;
    if detailed {
        format!("{value:.6}").replace('.', ",")
    } else {
        format!("{value:.2}").replace('.', ",")
    }
}

#[component]
fn Scoreboard(current: PublicView) -> impl IntoView {
    let mut scores: Vec<(String, i64)> = current.game_public["scores"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, score)| Some((id.clone(), score.as_i64()?)))
        .collect();
    if let Some(ranking) = current
        .results
        .as_ref()
        .and_then(|v| v["ranking"].as_array())
    {
        scores = ranking
            .iter()
            .filter_map(|r| Some((r["player_id"].as_str()?.to_owned(), r["points"].as_i64()?)))
            .collect();
    }
    scores.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let detailed = scores
        .windows(2)
        .any(|w| w[0].1 != w[1].1 && fmt_score(w[0].1, false) == fmt_score(w[1].1, false));
    let winners: Vec<_> = current
        .results
        .as_ref()
        .and_then(|v| v["winners"].as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|id| name(&current.players, id))
        .collect();
    let headline = if winners.is_empty() {
        None
    } else {
        Some(format!(
            "{}: {}",
            if winners.len() == 1 {
                "Vencedor"
            } else {
                "Vencedores"
            },
            winners.join(", ")
        ))
    };
    view! {
        <section class="resenha-score">
            <h2>"Placar"</h2>
            {headline.map(|text| view! { <h3>{text}</h3> })}
            <ul class="players styled">
                {scores.into_iter().map(|(id, points)| {
                    let nick = name(&current.players, &id);
                    let rounded = fmt_score(points, detailed);
                    let round_points = current.game_public["round_points"][&id].as_i64().map(|n| format!(" (+{})", fmt_score(n, detailed)));
                    view! { <li class="player-row resenha-score-row"><span>{nick}</span><strong>{rounded}{round_points}</strong></li> }
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn RoundHeader(current: PublicView) -> impl IntoView {
    let data = &current.game_public;
    let round = format!("Rodada {} de {}", data["round"], data["rounds"]);
    let stage = data["stage"].as_str().unwrap_or("");
    let header = match stage {
        "answer" => "Escreva sua resposta",
        "because_start" => "Porque... · início da frase",
        "because_continuation" => "Porque... · continuação",
        "vote" => "Votação",
        "reveal" => "Revelação",
        _ => "",
    };
    let question = data["question"].as_str().map(str::to_owned);
    view! {
        <div class="resenha-round-header">
            <p class="meta">{round}</p>
            <PhaseCountdown current=current.clone()/>
            <h2>{header}</h2>
            {question.map(|q| view! { <p class="resenha-question">{q}</p> })}
        </div>
    }
}

#[component]
fn RevealedEntries(current: PublicView) -> impl IntoView {
    let data = &current.game_public;
    let reason = data["skipped_reason"].as_str().map(|r| match r {
        "insufficient_entries" => "Respostas completas insuficientes. Rodada sem pontos.",
        "no_eligible_voters" => "Nenhum eleitor elegível. Rodada sem pontos.",
        _ => "Rodada sem pontuação.",
    });
    let entries = data["entries"].as_array().cloned().unwrap_or_default();
    view! {
        {reason.map(|t| view! { <p class="meta">{t}</p> })}
        <div class="resenha-entries">
            {entries.into_iter().map(|e| {
                let text = e["text"].as_str().unwrap_or("").to_owned();
                let authors = e["authors"].as_array().into_iter().flatten().filter_map(Value::as_str)
                    .map(|id| name(&current.players, id)).collect::<Vec<_>>().join(" + ");
                let votes = e["votes"].as_u64().unwrap_or(0);
                let eligible = e["eligible_votes"].as_u64().unwrap_or(0);
                let points = fmt_score(e["points_per_author"].as_i64().unwrap_or(0), false);
                view! {
                    <article class="resenha-entry">
                        <p>{text}</p><strong>{authors}</strong>
                        <small>{format!("{votes}/{eligible} votos elegíveis · {points} pontos por autor")}</small>
                    </article>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn ResenhaPlayer(
    current: PlayerView,
    token: String,
    text_draft: RwSignal<TextDraft>,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
) -> AnyView {
    if current.public.phase == PlatformPhase::Closed {
        return view! { <p>"Sala encerrada."</p> }.into_any();
    }
    if current.public.phase == PlatformPhase::Results {
        return view! { <h2>"Resultado final"</h2><Scoreboard current=current.public/> }.into_any();
    }
    let data = &current.public.game_public;
    let stage = data["stage"].as_str().unwrap_or("");
    let phase_id = current
        .public
        .timer
        .as_ref()
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let available = |id: &str| current.available_actions.iter().any(|a| a.id == id);
    let busy = RwSignal::new(false);
    let send_action = {
        let token = token.clone();
        let phase_id = phase_id.clone();
        move |id: &'static str, mut payload: Value| {
            if busy.get_untracked() {
                return;
            }
            busy.set(true);
            payload["_phase_id"] = json!(phase_id);
            let token = token.clone();
            leptos::task::spawn_local(async move {
                match submit_player_action(token, id.into(), payload).await {
                    Ok(v) => {
                        error.set(None);
                        apply_player_view(view, v);
                    }
                    Err(err) => {
                        error.set(Some(err.to_string()));
                    }
                }
                // A new phase/snapshot may have disposed this local signal.
                let _ = busy.try_set(false);
            });
        }
    };
    let skip = available(ACTION_SKIP).then(|| {
        let submit = send_action.clone();
        view! { <button class="resenha-secondary" type="button" disabled=move || busy.get()
        on:click=move |_| submit(ACTION_SKIP, json!({}))>"Pular"</button> }
    });
    let content = match stage {
        "answer" | "because_start" | "because_continuation" => {
            let words = current.game_private["words"].as_array().map(|words| {
                words
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" · ")
            });
            let action = if stage == "because_continuation" {
                ACTION_CONTINUE
            } else {
                ACTION_ANSWER
            };
            let connector = stage == "because_start";
            let max = data["max_chars"].as_u64().unwrap_or(300) as usize;
            let submit = send_action.clone();
            if available(action) {
                let restored = TextDraft::restore(
                    &phase_id,
                    &current.game_private,
                    text_draft.get_untracked(),
                );
                if restored != text_draft.get_untracked() {
                    text_draft.set(restored);
                }
                let input_key = phase_id.clone();
                let submit_key = phase_id.clone();
                let draft_key = phase_id.clone();
                let count_key = phase_id.clone();
                let sync_key = phase_id.clone();
                let sync_token = token.clone();
                let autosave = {
                    #[cfg(not(feature = "ssr"))]
                    let (last_attempt, started_at, initial_remaining) = (
                        RwSignal::new((0u64, 0.0f64)),
                        js_sys::Date::now(),
                        current
                            .public
                            .timer
                            .as_ref()
                            .map(|t| t.deadline_at_ms - current.public.server_now_ms)
                            .unwrap_or(0),
                    );
                    move || {
                        #[cfg(not(feature = "ssr"))]
                        {
                            let remaining =
                                initial_remaining as f64 - (js_sys::Date::now() - started_at);
                            if remaining > 0.0 {
                                flush_draft(
                                    &sync_token,
                                    &sync_key,
                                    text_draft,
                                    view,
                                    last_attempt,
                                    remaining <= 1500.0,
                                );
                            }
                        }
                        #[cfg(feature = "ssr")]
                        let _ = (&sync_token, &sync_key);
                    }
                };
                #[cfg(not(feature = "ssr"))]
                {
                    let tick = autosave.clone();
                    if let Ok(handle) =
                        set_interval_with_handle(tick, std::time::Duration::from_millis(100))
                    {
                        on_cleanup(move || handle.clear());
                    }
                }
                view! {
                    {words.map(|w| view! { <p class="resenha-words">{w}</p> })}
                    <form on:submit=move |ev| {
                        ev.prevent_default();
                        let draft = text_draft.get_untracked();
                        if draft.phase_id == submit_key { submit(action, json!({"text":draft.text})); }
                    }>
                        <label>"Sua resposta"
                            <textarea rows="4"
                                prop:value=move || { let draft = text_draft.get(); if draft.phase_id == draft_key { draft.text } else { String::new() } }
                                on:input=move |ev| {
                                    let text = event_target_value(&ev).chars().take(max).collect::<String>();
                                    let acknowledged = view.with_untracked(|v| v.as_ref().and_then(|v| v.game_private["draft"]["sequence"].as_u64()).unwrap_or(0));
                                    text_draft.update(|draft| {
                                        if draft.phase_id != input_key {
                                            *draft = TextDraft { phase_id: input_key.clone(), ..TextDraft::default() };
                                        }
                                        draft.replace(text, acknowledged);
                                    });
                                    autosave();
                                }
                            />
                        </label>
                        {connector.then(|| view! { <p class="resenha-connector">"porque..."</p> })}
                        <p class="meta">{move || {
                            let draft = text_draft.get();
                            format!("{}/{max} caracteres", if draft.phase_id == count_key { draft.text.chars().count() } else { 0 })
                        }}</p>
                        <p class="meta" aria-live="polite">{move || {
                            let local = text_draft.get();
                            let acknowledged = view.with(|v| v.as_ref().and_then(|v| v.game_private["draft"]["sequence"].as_u64()).unwrap_or(0));
                            if local.sequence == 0 {
                                "Seu texto será enviado quando o tempo acabar."
                            } else if acknowledged >= local.sequence {
                                "Rascunho salvo. Envio automático ao fim do tempo."
                            } else {
                                "Salvando rascunho..."
                            }
                        }}</p>
                        <button type="submit" disabled=move || busy.get()>"Confirmar resposta"</button>
                    </form>
                    {skip}
                }.into_any()
            } else {
                view! { <p class="meta">"Aguardando os demais jogadores..."</p> }.into_any()
            }
        }
        "vote" => {
            let entries = data["entries"].as_array().cloned().unwrap_or_default();
            let eligible = current.game_private["eligible_entry_ids"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let can_vote = available(ACTION_VOTE);
            view! {
                <p class="meta">{if can_vote {"Escolha a resposta mais engraçada."} else {"Aguardando o resultado da votação."}}</p>
                <div class="resenha-entries">
                    {entries.into_iter().map(|e| {
                        let id = e["id"].as_str().unwrap_or("").to_owned();
                        let text = e["text"].as_str().unwrap_or("").to_owned();
                        let allowed = eligible.contains(&json!(id));
                        let submit = send_action.clone();
                        view! {
                            <button type="button" class="resenha-vote" disabled=move || !can_vote || !allowed || busy.get()
                                on:click=move |_| submit(ACTION_VOTE, json!({"entry_id": id}))>
                                {text}{(!allowed).then(|| view! { <small>"Sua colaboração"</small> })}
                            </button>
                        }
                    }).collect_view()}
                </div>
                {skip}
            }.into_any()
        }
        "reveal" => view! { <RevealedEntries current=current.public.clone()/> }.into_any(),
        _ => view! { <p>"Aguardando início."</p> }.into_any(),
    };
    view! {
        <RoundHeader current=current.public.clone()/>
        {content}
        <Scoreboard current=current.public/>
    }
    .into_any()
}

#[component]
pub fn ResenhaHostActions(
    current: PlayerView,
    token: String,
    view: RwSignal<Option<PlayerView>>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <section class="host-manage compact">
            <h2>"Gerenciamento"</h2>
            {current.available_actions.into_iter().filter(|a| matches!(a.id.as_str(), "platform:end" | "platform:restart" | "platform:close"))
                .map(|a| {
                    let id = a.id.clone();
                    let tok = token.clone();
                    view! { <button type="button" class=if a.id == "platform:close" { "btn-danger" } else { "" }
                        on:click=move |_| send(tok.clone(), id.clone(), json!({}), view, error)>{a.label}</button> }
                }).collect_view()}
        </section>
    }
}

#[component]
pub fn ResenhaScreen(current: PublicView) -> AnyView {
    match current.phase {
        PlatformPhase::Lobby => view! {
            <h1>"Resenha · " {current.room_code.clone()}</h1>
            <p>"Entre pelo celular com o código da sala."</p>
            <ul class="players big">
                {current.players.into_iter().map(|p| view! { <li>{p.nickname.unwrap_or_else(|| "Sem apelido".into())}</li> }).collect_view()}
            </ul>
        }.into_any(),
        PlatformPhase::Closed => view! { <h1>"Sala encerrada"</h1> }.into_any(),
        PlatformPhase::Results => view! { <h1>"Resultado final"</h1><Scoreboard current=current/> }.into_any(),
        PlatformPhase::Playing => {
            let stage = current.game_public["stage"].as_str().unwrap_or("");
            let entries = current.game_public["entries"].as_array().cloned().unwrap_or_default();
            let content = match stage {
                "vote" => view! { <div class="resenha-entries">
                    {entries.into_iter().map(|e| view! { <article class="resenha-entry">{e["text"].as_str().unwrap_or("").to_owned()}</article> }).collect_view()}
                </div> }.into_any(),
                "reveal" => view! { <RevealedEntries current=current.clone()/> }.into_any(),
                _ => view! { <p class="meta">{format!("{} de {} jogadores concluíram", current.game_public["submitted"].as_u64().unwrap_or(0), current.players.len())}</p> }.into_any(),
            };
            view! { <RoundHeader current=current.clone()/> {content} <Scoreboard current=current/> }.into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_keep_six_decimal_places_when_display_would_tie() {
        assert_eq!(fmt_score(4_650_000, false), "4,65");
        assert_eq!(fmt_score(4_650_010, true), "4,650010");
    }

    #[test]
    fn progress_updates_do_not_remount_text_input() {
        let mut view: PlayerView = serde_json::from_value(json!({
            "public": {
                "room_code": "ABCDEF", "phase": "playing",
                "game": {"id":"resenha","name":"Resenha","path":"resenha","min_players":3,"max_players":16},
                "players": [], "game_public":{"stage":"answer","submitted":0},
                "results": null,"revision":1,"server_now_ms":1000,
                "timer":{"id":"phase-1","deadline_at_ms":61000}
            },
            "player_id":"p1","is_host":false,"nickname":"Um",
            "available_actions":[],"game_private":{"acted":false}
        })).unwrap();
        let initial = view.clone();
        view.public.revision += 1;
        view.public.server_now_ms += 100;
        view.public.game_public["submitted"] = json!(1);
        assert!(same_panel(&initial, &view));
        view.game_private["draft"] = json!({"sequence":1,"text":"começo"});
        assert!(same_panel(&initial, &view));
        view.game_private["acted"] = json!(true);
        assert!(!same_panel(&initial, &view));
    }

    #[test]
    fn draft_recovers_from_server_and_keeps_local_newer_text() {
        let saved = json!({"draft":{"sequence":4,"text":"frase salva"}});
        let mut local = TextDraft::restore("phase-1", &saved, TextDraft::default());
        assert_eq!(local.text, "frase salva");
        local.replace("edição local".into(), 4);
        assert_eq!(local.sequence, 5);
        assert_eq!(TextDraft::restore("phase-1", &saved, local.clone()), local);
        let next = TextDraft::restore("phase-2", &json!({}), local);
        assert_eq!(next.sequence, 0);
        assert!(next.text.is_empty());
    }
}

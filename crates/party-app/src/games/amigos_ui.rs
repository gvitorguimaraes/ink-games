use party_types::{PlatformPhase, PlayerPublic};
use serde_json::Value;

use amigos_de_merda::engine::{ACTION_CLOSE_VOTING, ACTION_NEXT_ROUND, ACTION_VOTE};

pub const REVEAL_HOLD_MS: u64 = 2000;
pub const SOCIOS_PATH: &str = "amigos-de-merda";

pub fn is_socios_landing(path: &str) -> bool {
    path == SOCIOS_PATH
}

pub fn landing_shows_player_range(path: &str) -> bool {
    !is_socios_landing(path)
}

pub fn landing_section_order(path: &str) -> Vec<&'static str> {
    if is_socios_landing(path) {
        vec!["join", "divider", "create"]
    } else {
        vec!["create", "join"]
    }
}

pub fn lobby_section_order(is_host: bool) -> Vec<&'static str> {
    if is_host {
        vec!["host_manage", "nickname", "players"]
    } else {
        vec!["nickname", "players"]
    }
}

pub fn show_host_manage(is_host: bool) -> bool {
    is_host
}

pub fn show_end_match(phase: &PlatformPhase) -> bool {
    *phase == PlatformPhase::Playing
}

pub fn is_vote_action(action_id: &str) -> bool {
    action_id == ACTION_VOTE
}

pub fn is_host_manage_action(action_id: &str, phase: &PlatformPhase) -> bool {
    match phase {
        PlatformPhase::Lobby => action_id == "platform:start" || action_id == "platform:close",
        PlatformPhase::Playing => {
            action_id == ACTION_CLOSE_VOTING
                || action_id == ACTION_NEXT_ROUND
                || action_id == "platform:end"
                || action_id == "platform:close"
        }
        PlatformPhase::Results => action_id == "platform:restart" || action_id == "platform:close",
        PlatformPhase::Closed => false,
    }
}

pub fn should_hold_reveal(
    stage: &str,
    pending: &[String],
    voted: &[String],
    player_count: usize,
) -> bool {
    stage == "reveal" && pending.is_empty() && player_count > 0 && voted.len() == player_count
}

pub fn show_question_card(question: &str, stage: &str, hold_reveal: bool) -> bool {
    !question.is_empty() && !hold_reveal && stage != "reveal"
}

pub fn reveal_round_key(game_public: &Value) -> i64 {
    game_public
        .get("question_id")
        .and_then(Value::as_i64)
        .or_else(|| game_public.get("round").and_then(Value::as_i64))
        .unwrap_or(0)
}

pub fn string_list(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

pub fn leader_names(leaders: &[String], players: &[PlayerPublic]) -> Vec<String> {
    leaders
        .iter()
        .map(|id| {
            players
                .iter()
                .find(|p| p.id == *id)
                .and_then(|p| p.nickname.clone())
                .unwrap_or_else(|| "(sem apelido)".into())
        })
        .collect()
}

pub fn leader_headline(leaders: &[String], players: &[PlayerPublic]) -> String {
    let names = leader_names(leaders, players);
    match names.len() {
        0 => "Ninguém liderou a rodada".into(),
        1 => format!("Mais votado: {}", names[0]),
        _ => format!("Mais votados: {}", names.join(", ")),
    }
}

pub fn public_hides_vote_targets(game_public: &Value) -> bool {
    let encoded = game_public.to_string();
    game_public.get("votes").is_none()
        && game_public.get("choices").is_none()
        && !encoded.contains("target_id")
}

pub fn should_open_results(phase: &PlatformPhase) -> bool {
    matches!(phase, PlatformPhase::Results | PlatformPhase::Closed)
}

pub fn host_action_class(action_id: &str) -> &'static str {
    match action_id {
        "platform:close" => "btn-danger",
        ACTION_CLOSE_VOTING => "btn-warn",
        ACTION_NEXT_ROUND => "btn-next",
        _ => "",
    }
}

pub fn nickname_confirmed_message() -> &'static str {
    "Apelido confirmado."
}

pub fn match_scroll_target(
    show_card: bool,
    hold_reveal: bool,
    stage: &str,
) -> Option<&'static str> {
    if show_card {
        Some("question-card")
    } else if !hold_reveal && stage == "reveal" {
        Some("round-results")
    } else {
        None
    }
}

pub fn match_scroll_key(
    show_card: bool,
    hold_reveal: bool,
    stage: &str,
    round: u64,
) -> Option<String> {
    match_scroll_target(show_card, hold_reveal, stage).map(|target| format!("{target}-{round}"))
}

pub fn round_result_order(players: &[PlayerPublic], tally: &Value) -> Vec<PlayerPublic> {
    let mut rows = players.to_vec();
    rows.sort_by(|a, b| {
        let votes_a = tally.get(&a.id).and_then(Value::as_u64).unwrap_or(0);
        let votes_b = tally.get(&b.id).and_then(Value::as_u64).unwrap_or(0);
        votes_b.cmp(&votes_a)
    });
    rows
}

pub fn scored_question_lines(game_private: &Value) -> Vec<String> {
    game_private
        .get("scored_questions")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let question = row.get("question").and_then(Value::as_str)?;
                    let round = row.get("round").and_then(Value::as_u64).unwrap_or(0);
                    Some(format!("Rodada {round}: {question}"))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn ranking_rows(results: &Value, standings: &Value) -> Vec<(String, u64)> {
    let source = results
        .get("standings")
        .cloned()
        .unwrap_or_else(|| standings.clone());
    source
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            let id = row.get("player_id").and_then(Value::as_str)?.to_string();
            let score = row.get("score").and_then(Value::as_u64).unwrap_or(0);
            Some((id, score))
        })
        .collect()
}

pub fn winner_ids(results: &Value, ranking: &[(String, u64)]) -> Vec<String> {
    if let Some(winners) = results.get("winners").and_then(Value::as_array) {
        return winners
            .iter()
            .filter_map(|row| {
                row.get("player_id")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
            })
            .collect();
    }
    let max = ranking.iter().map(|(_, score)| *score).max().unwrap_or(0);
    ranking
        .iter()
        .filter(|(_, score)| *score == max && max > 0)
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use party_types::PlayerPublic;
    use serde_json::json;

    fn player(id: &str, nick: &str) -> PlayerPublic {
        PlayerPublic {
            id: id.into(),
            nickname: Some(nick.into()),
            is_host: id == "a",
            connected: true,
        }
    }

    #[test]
    fn socios_landing_joins_first_then_divider_then_create() {
        assert_eq!(
            landing_section_order(SOCIOS_PATH),
            vec!["join", "divider", "create"]
        );
        assert!(!landing_shows_player_range(SOCIOS_PATH));
    }

    #[test]
    fn lobby_order_is_manage_then_nickname_then_players() {
        assert_eq!(
            lobby_section_order(true),
            vec!["host_manage", "nickname", "players"]
        );
        assert_eq!(lobby_section_order(false), vec!["nickname", "players"]);
        assert!(show_host_manage(true));
        assert!(!show_host_manage(false));
    }

    #[test]
    fn end_match_only_after_start() {
        assert!(!show_end_match(&PlatformPhase::Lobby));
        assert!(show_end_match(&PlatformPhase::Playing));
        assert!(!is_host_manage_action(
            "platform:end",
            &PlatformPhase::Lobby
        ));
        assert!(is_host_manage_action(
            "platform:end",
            &PlatformPhase::Playing
        ));
        assert!(is_host_manage_action(
            "platform:start",
            &PlatformPhase::Lobby
        ));
        assert!(is_vote_action(ACTION_VOTE));
        assert!(!is_host_manage_action(ACTION_VOTE, &PlatformPhase::Playing));
        assert!(is_host_manage_action(
            ACTION_CLOSE_VOTING,
            &PlatformPhase::Playing
        ));
    }

    #[test]
    fn hold_reveal_only_when_everyone_voted() {
        let voted = vec!["a".into(), "b".into()];
        assert!(should_hold_reveal("reveal", &[], &voted, 2));
        assert!(!should_hold_reveal(
            "reveal",
            &["b".into()],
            &["a".into()],
            2
        ));
        assert!(!should_hold_reveal("voting", &[], &voted, 2));
        assert_eq!(REVEAL_HOLD_MS, 2000);
        assert!(show_question_card("Quem some na festa?", "voting", false));
        assert!(!show_question_card("Quem some na festa?", "voting", true));
        assert!(!show_question_card("Quem some na festa?", "reveal", false));
        assert!(!show_question_card("", "voting", false));
    }

    #[test]
    fn leaders_highlight_ties() {
        let players = vec![player("a", "Ana"), player("b", "Bia"), player("c", "Caio")];
        assert_eq!(leader_headline(&["b".into()], &players), "Mais votado: Bia");
        assert_eq!(
            leader_headline(&["a".into(), "c".into()], &players),
            "Mais votados: Ana, Caio"
        );
        assert_eq!(leader_headline(&[], &players), "Ninguém liderou a rodada");
    }

    #[test]
    fn public_reveal_does_not_expose_who_voted_whom() {
        let public = json!({
            "stage": "reveal",
            "voted": ["a", "b"],
            "pending": [],
            "round_tally": { "a": 1, "b": 1 },
            "round_leaders": ["a", "b"]
        });
        assert!(public_hides_vote_targets(&public));
        let leaked = json!({
            "votes": { "a": "b" },
            "target_id": "b"
        });
        assert!(!public_hides_vote_targets(&leaked));
    }

    #[test]
    fn module_css_keeps_shell_and_adds_game_visuals() {
        let css = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("style/main.css"),
        )
        .unwrap();
        assert!(css.contains("#121015"));
        assert!(css.contains("#175daf"));
        assert!(css.contains("#7EB6FF"));
        assert!(css.contains(".landing-divider"));
        assert!(css.contains(".host-manage"));
        assert!(css.contains(".score-card"));
        assert!(css.contains(".reveal-loading"));
        assert!(css.contains("@keyframes turn-in"));
        assert!(css.contains("@keyframes spin"));
        assert!(css.contains(".btn-danger"));
        assert!(css.contains(".btn-warn"));
        assert!(css.contains(".match-divider"));
        assert!(css.contains(".next-round-slot"));
        assert!(css.contains(".question-card"));
        assert!(css.contains(".card-corner"));
        assert!(css.contains("@keyframes card-deal"));
        assert!(css.contains(".host-scored-divider"));
        assert!(css.contains("width: 4.6rem"));
        assert!(css.contains("height: 4.6rem"));
    }

    #[test]
    fn question_is_rendered_as_playing_card() {
        let src = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/games/amigos.rs"),
        )
        .unwrap();
        assert!(src.contains("question-card"));
        assert!(src.contains("card-corner"));
        assert!(src.contains("QuestionCard"));
        assert_eq!(src.matches("<QuestionCard").count(), 2);
        assert!(src.contains("show_question_card"));
        assert!(src.contains("host-scored-divider"));
    }

    #[test]
    fn socios_landing_markup_puts_join_before_create() {
        let src = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
        )
        .unwrap();
        let landing = src
            .split("if is_socios_landing(&path)")
            .nth(1)
            .expect("landing socios");
        let join_at = landing.find("landing-join").expect("seção entrar");
        let divider_at = landing.find("landing-divider").expect("divider");
        let create_at = landing.find("landing-create").expect("seção criar");
        assert!(join_at < divider_at && divider_at < create_at);
        let socios_block = landing.split("} else {").next().unwrap();
        assert!(!socios_block.contains("jogadores"));
        assert!(!socios_block.contains("min_players"));
        assert!(socios_block.contains("maxlength=\"3\""));
        assert!(!socios_block.contains("maxlength=\"6\""));
    }

    #[test]
    fn results_open_when_match_or_room_ends() {
        assert!(should_open_results(&PlatformPhase::Results));
        assert!(should_open_results(&PlatformPhase::Closed));
        assert!(!should_open_results(&PlatformPhase::Playing));
        assert!(!should_open_results(&PlatformPhase::Lobby));
    }

    #[test]
    fn host_buttons_have_distinct_colors() {
        assert_eq!(host_action_class("platform:close"), "btn-danger");
        assert_eq!(host_action_class(ACTION_CLOSE_VOTING), "btn-warn");
        assert_eq!(host_action_class(ACTION_NEXT_ROUND), "btn-next");
    }

    #[test]
    fn scored_questions_are_listed_for_the_player() {
        let private = json!({
            "submitted": true,
            "scored_questions": [
                { "round": 1, "question": "Quem some na festa?", "points": 2 }
            ]
        });
        assert_eq!(
            scored_question_lines(&private),
            vec!["Rodada 1: Quem some na festa?"]
        );
    }

    #[test]
    fn nickname_success_message_is_visible_copy() {
        assert_eq!(nickname_confirmed_message(), "Apelido confirmado.");
        let src = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
        )
        .unwrap();
        assert!(src.contains("nickname_confirmed_message()"));
        assert!(src.contains("nickname_ok.set(true)"));
        assert!(src.contains("nickname_ok.set(false)"));
        assert!(src.contains("class=\"snackbar\""));
    }

    #[test]
    fn match_sections_start_collapsed_on_player_screen() {
        let src = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/games/amigos.rs"),
        )
        .unwrap();
        assert!(src.contains("standings_open"));
        assert!(src.contains("scored_open"));
        assert!(src.contains("dropdown-toggle"));
        let screen = src.split("pub fn AmigosScreen").nth(1).unwrap();
        let screen = screen.split("pub fn AmigosScreenResults").next().unwrap();
        assert!(!screen.contains("dropdown-toggle"));
        let results = src.split("pub fn AmigosResults").nth(1).unwrap();
        let results = results.split("fn ScoredQuestions").next().unwrap();
        assert!(!results.contains("dropdown-toggle"));
    }

    #[test]
    fn player_scrolls_to_results_and_new_card() {
        assert_eq!(
            match_scroll_target(true, false, "voting"),
            Some("question-card")
        );
        assert_eq!(match_scroll_target(false, true, "reveal"), None);
        assert_eq!(
            match_scroll_target(false, false, "reveal"),
            Some("round-results")
        );
        assert_eq!(
            match_scroll_key(true, false, "voting", 2).as_deref(),
            Some("question-card-2")
        );
        assert_eq!(
            match_scroll_key(false, false, "reveal", 2).as_deref(),
            Some("round-results-2")
        );
        let src = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/games/amigos.rs"),
        )
        .unwrap();
        assert!(src.contains("scroll_into_view"));
        assert!(src.contains("id=\"question-card\"") || src.contains("id=\"question-card\""));
        assert!(src.contains("question-card"));
        assert!(src.contains("round-results"));
    }

    #[test]
    fn round_results_sort_most_voted_first() {
        let players = vec![player("a", "Ana"), player("b", "Bia"), player("c", "Caio")];
        let tally = json!({ "a": 1, "b": 3, "c": 0 });
        let ordered = round_result_order(&players, &tally);
        assert_eq!(
            ordered.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["b", "a", "c"]
        );
        let tied = json!({ "a": 2, "b": 2, "c": 1 });
        let ordered = round_result_order(&players, &tied);
        assert_eq!(
            ordered.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
        let src = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/games/amigos.rs"),
        )
        .unwrap();
        assert!(src.contains("round_result_order"));
        assert_eq!(src.matches("round_result_order").count(), 2);
    }

    #[test]
    fn usability_css_covers_snackbar_and_dropdown() {
        let css = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("style/main.css"),
        )
        .unwrap();
        assert!(css.contains(".snackbar"));
        assert!(css.contains(".dropdown-toggle"));
        assert!(css.contains("#121015"));
        assert!(css.contains("#175daf"));
    }
}

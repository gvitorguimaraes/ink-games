//! Ponto único de registro dos jogos.
//! Incluir um jogo novo: adicionar o crate nas dependências e uma linha aqui.
//! O núcleo (`party-core`) não recebe ramificações específicas de jogo.

use amigos_de_merda::{GAME_ID, GAME_PATH};

#[cfg(feature = "ssr")]
use party_core::GameRegistry;

pub fn game_uis() -> Vec<GameUiMeta> {
    vec![GameUiMeta {
        id: GAME_ID,
        path: GAME_PATH,
    }, GameUiMeta {
        id: resenha::GAME_ID,
        path: resenha::GAME_PATH,
    }]
}

#[derive(Clone, Copy)]
pub struct GameUiMeta {
    pub id: &'static str,
    pub path: &'static str,
}

#[cfg(feature = "ssr")]
pub fn game_modules(
    database_path: &std::path::Path,
) -> (GameRegistry, std::sync::Arc<amigos_de_merda::store::QuestionStore>) {
    use std::sync::Arc;

    use amigos_de_merda::module::AmigosDeMerda;

    let game = AmigosDeMerda::new(database_path.to_path_buf()).expect("módulo Sócios de merda");
    let store = game.store();
    let mut games = GameRegistry::new();
    games.register(Arc::new(game));
    games.register(Arc::new(resenha::catalog::catalog_module()));
    (games, store)
}

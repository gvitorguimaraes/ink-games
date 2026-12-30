use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("jogo não encontrado")]
    UnknownGame,
    #[error("sala não encontrada")]
    RoomNotFound,
    #[error("sessão inválida")]
    InvalidSession,
    #[error("apelido inválido")]
    InvalidNickname,
    #[error("apelido já usado nesta sala")]
    NicknameTaken,
    #[error("ação não permitida nesta fase")]
    WrongPhase,
    #[error("o prazo desta fase terminou")]
    DeadlineExpired,
    #[error("a fase foi alterada; atualize sua tela")]
    StalePhase,
    #[error("somente o host pode fazer isso")]
    NotHost,
    #[error("ação já confirmada")]
    DuplicateAction,
    #[error("jogadores insuficientes")]
    TooFewPlayers,
    #[error("muitos jogadores")]
    TooManyPlayers,
    #[error("todos os jogadores precisam de apelido")]
    NicknameRequired,
    #[error("a sala está encerrada")]
    RoomClosed,
    #[error("a sala não aceita novos jogadores agora")]
    JoinNotAllowed,
    #[error("não é possível votar em si mesmo")]
    SelfTarget,
    #[error("configuração da partida inválida")]
    InvalidSettings,
    #[error("{0}")]
    Game(String),
    #[error("banco de dados: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

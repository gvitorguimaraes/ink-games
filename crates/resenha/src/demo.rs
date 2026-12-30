//! Original temporary catalog for exercising the complete game.
//! The final curated bank and generation strategy are intentionally separate.
use crate::{
    engine::{Question, WordPair},
    module::Resenha,
};

pub fn preview_module() -> Resenha {
    let subjects = [
        "uma reunião de condomínio",
        "uma academia",
        "um elevador",
        "uma padaria",
        "um festival de música",
        "uma biblioteca",
        "uma viagem de ônibus",
        "um salão de beleza",
        "uma pizzaria",
        "uma festa surpresa",
        "um museu",
        "um parque aquático",
    ];
    let templates = [
        ("Qual seria a regra mais absurda para {}?", false),
        ("Invente um slogan péssimo para {}.", false),
        ("Qual seria o motivo mais ridículo para cancelar {}?", false),
        ("Que objeto ninguém deveria levar para {}?", false),
        (
            "Qual seria a desculpa mais improvável para chegar atrasado a {}?",
            true,
        ),
        (
            "Escreva o título de uma notícia sobre o pior incidente imaginável em {}.",
            true,
        ),
        (
            "Crie uma avaliação de uma estrela para {} escrita por um extraterrestre.",
            true,
        ),
        (
            "Imagine uma lei inventada por uma criança de cinco anos para {}. Qual seria?",
            true,
        ),
    ];
    let questions = templates
        .iter()
        .enumerate()
        .flat_map(|(t, (template, long))| {
            subjects
                .iter()
                .enumerate()
                .map(move |(s, subject)| Question {
                    id: format!("preview-{t}-{s}"),
                    text: template.replace("{}", subject),
                    long: *long,
                })
        })
        .collect();
    let words = [
        ["farofa", "satélite"],
        ["chinelo", "furacão"],
        ["pinguim", "garagem"],
        ["abacaxi", "tribunal"],
        ["fantasma", "geladeira"],
        ["tartaruga", "karaokê"],
        ["vassoura", "princesa"],
        ["cacto", "elevador"],
        ["galo", "internet"],
        ["abóbora", "bicicleta"],
        ["sabonete", "vulcão"],
        ["pombo", "planilha"],
        ["morcego", "pipoca"],
        ["cortina", "astronauta"],
        ["pastel", "detetive"],
        ["sereia", "capacete"],
        ["capivara", "impressora"],
        ["jacaré", "microfone"],
        ["caracol", "teclado"],
        ["girafa", "panqueca"],
        ["cogumelo", "sirene"],
        ["bússola", "sorvete"],
        ["sacola", "pirata"],
        ["violão", "trovão"],
    ];
    let pairs = words
        .into_iter()
        .enumerate()
        .map(|(i, words)| WordPair {
            id: format!("preview-pair-{i}"),
            words: words.map(str::to_owned),
        })
        .collect();
    Resenha::new(questions, pairs)
}

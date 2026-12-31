//! Curated questions in a data file, independent from game rules.
use crate::{
    engine::{Question, WordPair},
    module::Resenha,
};

pub fn questions() -> Vec<Question> {
    include_str!("../content/questions.tsv")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut fields = line.splitn(3, '\t');
            let id = fields.next().expect("question id");
            let long = match fields.next() {
                Some("short") => false,
                Some("long") => true,
                _ => panic!("invalid question duration: {id}"),
            };
            let text = fields.next().expect("question text");
            Question {
                id: format!("catalog-{id}"),
                text: text.to_owned(),
                long,
            }
        })
        .collect()
}

pub fn catalog_module() -> Resenha {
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
    Resenha::new(questions(), pairs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn curated_catalog_has_100_distinct_questions() {
        let catalog = questions();
        assert_eq!(catalog.len(), 100);
        assert_eq!(catalog.iter().filter(|q| q.long).count(), 40);
        assert_eq!(
            catalog.iter().map(|q| &q.id).collect::<BTreeSet<_>>().len(),
            100
        );
        assert_eq!(
            catalog
                .iter()
                .map(|q| &q.text)
                .collect::<BTreeSet<_>>()
                .len(),
            100
        );
        for (i, question) in catalog.iter().enumerate() {
            assert_eq!(question.id, format!("catalog-{}", i + 1));
            assert!(!question.text.trim().is_empty());
        }
    }
}

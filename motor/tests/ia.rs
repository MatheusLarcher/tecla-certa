//! O filtro da IA contra as respostas gravadas da API, e o que nunca pode sair do aparelho.

use serde_json::Value;
use std::collections::BTreeMap;
use tecla_certa::{Motor, ia};

fn revisa(frase: &str, resposta: &str) -> (String, Vec<(String, String)>) {
    let r = Motor::abrir(None).filtrar(frase, resposta, &[]);
    (r.texto, r.sugestoes.into_iter().map(|m| (m.velho, m.novo)).collect())
}

fn enviado(frase: &str) -> String {
    ia::envio(frase).texto.replace("<texto>", "").replace("</texto>", "")
}

#[test]
fn entra_so_o_que_e_erro() {
    for (frase, resposta, certo) in [
        ("tentei ligar mais nada", "Tentei ligar, mas nada.", "tentei ligar mas nada"),
        ("vc vai hj?", "Você vai hoje?", "vc vai hj?"),
        ("caiu denovo", "<texto>caiu de novo</texto>", "caiu de novo"),
        ("isso não tem haver", "isso não tem a ver", "isso não tem a ver"),
        ("não ta funciona", "não ta funcionando", "não ta funcionando"),
        ("o ip do server", "o ip do servidor", "o ip do server"),
        ("a Rayssa casou", "a Raissa casou", "a Rayssa casou"),
        ("to indo pra facul", "O texto já está correto.", "to indo pra facul"),
        ("põe sal", "põe sal. O texto está certo.", "põe sal"),
        ("Esta frio, com, migo não", "está frio, comigo não", "Está frio, com, migo não"),
        ("o cpf e 123.456.789-00", "o cpf é 000.000.000-00", "o cpf é 123.456.789-00"),
        ("ele esta\u{301} aqui", "ele está aqui", "ele está aqui"),
    ] {
        assert_eq!(revisa(frase, resposta), (certo.to_owned(), vec![]), "{frase}");
    }
}

#[test]
fn o_resto_vira_sugestao() {
    for (frase, resposta, velho, novo) in [
        ("eles foi embora", "eles foram embora", "foi", "foram"),
        ("ele esta aqui", "ele está bem aqui", "esta", "está bem"),
        ("um churras hoje", "um churrasco hoje", "churras", "churrasco"),
        ("na padoca", "na padaria", "padoca", "padaria"),
    ] {
        assert_eq!(revisa(frase, resposta), (frase.to_owned(), vec![(velho.to_owned(), novo.to_owned())]));
    }
}

#[test]
fn palavra_ensinada_ou_desfeita_nao_muda() {
    let mut motor = Motor::abrir(None);
    assert_eq!(motor.filtrar("quero sabe mais", "quero saber mais", &[]).texto, "quero saber mais");
    assert_eq!(motor.filtrar("quero Sabe mais", "quero saber mais", &["sabe"]).texto, "quero Sabe mais");
    motor.ensinadas.ensinar("sabe").unwrap();
    assert_eq!(motor.filtrar("quero sabe mais", "quero saber mais", &[]).texto, "quero sabe mais");
}

#[test]
fn posicoes_contam_letras_do_original() {
    let r = Motor::abrir(None).filtrar("é, vou compra pão às 8", "é, vou comprar pão às 8", &[]);
    assert_eq!((r.trocas[0].inicio, r.trocas[0].fim, r.trocas[0].novo.as_str()), (7, 13, "comprar"));
}

#[test]
fn dado_pessoal_nao_sai() {
    for (frase, certo) in [
        ("liga 11 98765-4321 às 8", "liga 00 00000-0000 às 8"),
        ("a@b.com, casa2024azul e 50 conto em 3x", "x@x.xxx, xxxx0000xxxx e 50 conto em 3x"),
        ("ve em https://loja.exemplo/item e Www.loja.xyz", "ve em xxxxx://xxxx.xxxxxxx/xxxx e xxx.xxxx.xxx"),
        ("o site é exemplo.com.br", "o site é xxxxxxx.xxx.xx"),
        ("um ponto.comum, @fulano e 3 de 4 em 12", "um ponto.comum, @fulano e 3 de 4 em 12"),
    ] {
        assert_eq!(enviado(frase), certo);
        assert_eq!(enviado(certo), certo);
    }
}

#[test]
fn so_vao_as_40_ultimas_palavras() {
    let frase = format!("{}Ana Maria chegou {}", "oi ".repeat(30), "sim ".repeat(39));
    let envio = ia::envio(&frase);
    assert_eq!(envio.inicio, 100); // o corte cairia em "chegou"
    assert_eq!(envio.texto.split_whitespace().count(), 40);
    let envio = ia::envio(&format!("{}Ana chegou {}", "oi ".repeat(30), "sim ".repeat(38)));
    assert_eq!((envio.inicio, envio.texto.starts_with("<texto>chegou")), (94, true)); // cairia no nome
    assert_eq!((ia::envio("Ana foi").inicio, ia::envio("").texto.as_str()), (0, "<texto></texto>"));
}

/// Decide igual ao protótipo que mediu o acerto. Os totais são os da conferência: 40 frases com erro e 40 certas.
#[test]
fn respostas_gravadas() {
    let gravado: Value = serde_json::from_str(include_str!("ia.json")).unwrap();
    let motor = Motor::abrir(None);
    let mut totais: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    let respostas = gravado["respostas"].as_array().unwrap();
    assert_eq!(respostas.len(), 268 + 88);
    for r in respostas {
        let campo = |c: &str| r[c].as_str().unwrap();
        let (frase, conjunto) = (campo("frase"), campo("conjunto"));
        let saiu = motor.filtrar(frase, campo("resposta"), &[]);
        let sugestoes: Vec<_> = saiu.sugestoes.iter().map(|m| [&m.velho, &m.novo].map(|t| t.to_lowercase())).collect();
        let esperadas: Vec<[String; 2]> = serde_json::from_value(r["sugestoes"].clone()).unwrap();
        let esperadas: Vec<_> = esperadas.iter().map(|par| par.each_ref().map(|t| t.to_lowercase())).collect();
        assert_eq!((saiu.texto.as_str(), sugestoes), (campo("texto"), esperadas), "{frase}");

        if conjunto == "dado" {
            for dado in ["98765", "123.456", "joana", "1500", "exemplo.com", "884213", "4567", "casa2024"] {
                assert!(!ia::envio(frase).texto.contains(dado), "{frase}");
            }
        }
        if conjunto == "conferencia" {
            let total = totais.entry(campo("origem")).or_default();
            match gravado["aceitas"].get(frase) {
                Some(aceitas) if aceitas.as_array().unwrap().contains(&saiu.texto.as_str().into()) => total[0] += 1,
                Some(_) => total[1] += usize::from(saiu.texto != frase),
                None => total[2] += usize::from(saiu.texto != frase),
            }
        }
    }
    println!("certas, troca errada, frase certa mexida: {totais:?}");
    assert_eq!(totais["api"], [34, 1, 0]);
    assert_eq!(totais["local sem"], [33, 1, 1]);
}

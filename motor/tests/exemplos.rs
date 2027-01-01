//! Exemplos inventados, digitados palavra por palavra como uma pessoa faria.

use std::{env, fs, process};
use tecla_certa::Motor;

/// Digita a frase, com um espaço depois de cada palavra, e devolve o que ficou na tela.
fn digita(motor: &Motor, frase: &str) -> String {
    let mut tela = String::new();
    for palavra in frase.split(' ') {
        tela += palavra;
        if let Some((t, troca)) = motor.avaliar_texto(&tela).and_then(|t| Some((t.clone(), t.avaliacao.troca?))) {
            let letras: Vec<char> = tela.chars().collect();
            tela =
                letras[..t.inicio].iter().chain(&troca.chars().collect::<Vec<_>>()).chain(&letras[t.fim..]).collect();
        }
        tela.push(' ');
    }
    tela.pop();
    tela
}

fn confere(casos: &[(&str, &str)]) {
    let motor = Motor::abrir(None);
    for (digitado, certo) in casos {
        assert_eq!(digita(&motor, digitado), *certo);
    }
}

#[test]
fn corrige() {
    confere(&[
        ("amanha tem reuniao na impresora", "amanhã tem reunião na impressora"),
        ("o clientr pediu um cafe", "o cliente pediu um café"),
        ("quero um celualr novo", "quero um celular novo"),
        ("caiu denovo, concerteza", "caiu de novo, com certeza"),
        ("instalei o windwos no notebok", "instalei o windows no notebook"),
        ("a maquina parou", "a máquina parou"),
    ]);
}

#[test]
fn separa_palavras_grudadas() {
    confere(&[
        ("euquero uma pizza", "eu quero uma pizza"),
        ("Bomdia, tudobem?", "Bom dia, tudo bem?"),
        ("corrigiraspalavras grudadas", "corrigir as palavras grudadas"),
        ("vocevai amanha", "você vai amanhã"),
        ("naosei oqueeuquero", "não sei o que eu quero"),
        ("precisoq vcfaça isso", "preciso q vc faça isso"),
        ("agentevai asvezes", "a gente vai às vezes"),
        ("quandoeudigitopalavrasjuntassemespaco", "quando eu digito palavras juntas sem espaço"),
    ]);
}

#[test]
fn separa_quando_o_dedo_pega_a_tecla_de_cima_do_espaco() {
    confere(&[
        ("não tabdemorandobpra abrir", "não ta demorando pra abrir"),
        ("isso vaibpesa onde", "isso vai pesa onde"),
        ("eles veem minhabluz", "eles veem minha luz"),
        ("ela vaicser o tecladonnovo", "ela vai ser o teclado novo"),
    ]);
}

#[test]
fn a_palavra_anterior_decide() {
    confere(&[
        ("tenho muita fone", "tenho muita fome"),
        ("te ano", "te amo"),
        ("vou compra pão", "vou comprar pão"),
        ("ele esta aqui", "ele está aqui"),
        ("quanto cista", "quanto custa"),
        ("me liha", "me liga"),
    ]);
    // A mesma palavra, onde ela cabe.
    let certas = ["o fone novo", "o ano que vem", "a compra chegou", "esta semana", "um bolão", "vou para casa"];
    confere(&certas.map(|f| (f, f)));
}

#[test]
fn conserta_palavra_curta_com_as_letras_trocadas_de_lugar() {
    confere(&[
        ("acho qeu sim", "acho que sim"),
        ("tudo bme com ela", "tudo bem com ela"),
        ("ela nõa foi", "ela não foi"),
        // Trocadas e com uma delas na tecla do lado.
        ("ele vne aqui", "ele vem aqui"),
        ("era roa ser assim", "era pra ser assim"),
    ]);
}

#[test]
fn desconfia_do_erro_que_as_legendas_repetem() {
    confere(&[
        ("quero passar iso pra ela", "quero passar isso pra ela"),
        ("fala cim ela", "fala com ela"),
        ("pode sef amanha", "pode ser amanhã"),
        ("com ela nap da", "com ela não da"),
        ("Tudi certo", "Tudo certo"),
        ("ele fas tudo", "ele faz tudo"),
        ("me avisa depos", "me avisa depois"),
        ("o mapa dá errado", "o mapa dá errado"),
    ]);
    let nomes = ["abre o onedrive", "falei com edu", "o reset do led", "pelo sus", "vende na olx", "usa o kde"];
    confere(&nomes.map(|f| (f, f)));
}

#[test]
fn numero_no_lugar_da_letra_de_baixo() {
    confere(&[
        ("isso é 0ra ela", "isso é pra ela"),
        ("vou faz3r agora", "vou fazer agora"),
        ("T3nho dois. 0ra ela", "Tenho dois. Pra ela"),
        ("nao sei voc3", "não sei você"),
    ]);
    let certas = [
        "às 4h",
        "1kg de carne",
        "em 3d",
        "o a4 e o mp3",
        "uma tv 4k",
        "co2 e h2o",
        "4am",
        "são 10h30",
        "o 2o andar",
        "a sala b2",
    ];
    confere(&certas.map(|f| (f, f)));
}

#[test]
fn nao_separa_erro_de_digitacao_nem_palavra_inteira() {
    let motor = Motor::abrir(None);
    let palavras = [
        "noso",
        "semna",
        "proque",
        "teclaro",
        "obrigdo",
        "celualr",
        "impresora",
        "parada",
        "embora",
        "agora",
        "depois",
        "comigo",
        "supergênio",
        "microondas",
        "hahahahaha",
        "apura",
        "kubuntu",
        "supabase",
        "alcaios",
        "rayssa",
    ];
    for palavra in palavras {
        assert!(motor.avaliar(palavra, false).troca.is_none_or(|t| !t.contains(' ')), "{palavra}");
    }
}

#[test]
fn mantem_pontuacao_e_maiuscula() {
    confere(&[
        ("(nao) \"voce\", *preguisoso*!", "(não) \"você\", *preguiçoso*!"),
        ("Celualr novo. Voce viu?", "Celular novo. Você viu?"),
        ("fala com o Joao e com a Conceicao", "fala com o Joao e com a Conceicao"),
    ]);
}

#[test]
fn nao_mexe_no_que_esta_certo() {
    let frases = [
        "vc vai hj ou amanhã? tbm acho q ficou bom",
        "oq vc quer q eu faça pra ela",
        "blz, tava indo, tô chegando, cê vem?",
        "esta semana sai; publica isso, copia aquilo e guarda a faca",
        "vou ali na padoca, oxe, to indo pra facul de busão",
        "hehe haha kkkk rsrs vdd obg pfv muitooo bom",
        "roda o build, faz o deploy e o merge da branch",
        "resetei o llm e o linux, agora printa o exe",
        "acesse exemplo.com.br/oferta ou fale com fulana@exemplo.com",
        "a senha é casa2024azul e o pedido é 884213",
        "o iPhone e o WhatsApp da Rayssa, NAO SEI",
        "segunda-feira vou fazê-lo com d'água",
    ];
    confere(&frases.map(|f| (f, f)));
}

#[test]
fn sugere_quando_nao_tem_certeza() {
    let a = Motor::abrir(None).avaliar("cresa", false);
    assert!(!a.existe && a.troca.is_none() && a.sugestoes.contains(&"cerca".into()), "{a:?}");
    assert!(a.sugestoes.len() <= 3);
}

#[test]
fn emenda_nao_esta_no_dicionario() {
    let motor = Motor::abrir(None);
    for junta in ["denovo", "concerteza", "derrepente", "apartir", "porisso", "oque", "pelomenos", "nadaver"] {
        assert!(motor.avaliar(junta, false).troca.is_some_and(|t| t.contains(' ')), "{junta}");
    }
}

#[test]
fn palavra_ensinada_fica_gravada_e_pode_ser_esquecida() {
    let arquivo = env::temp_dir().join(format!("tecla-certa-{}/palavras.txt", process::id()));
    let mut motor = Motor::abrir(Some(&arquivo));
    assert_eq!(digita(&motor, "Voce viu"), "Você viu");
    motor.ensinadas.ensinar("Voce").unwrap();
    motor.ensinadas.ensinar("duas palavras").unwrap();
    assert_eq!(digita(&motor, "Voce viu"), "Voce viu");

    let mut outro = Motor::abrir(Some(&arquivo));
    assert_eq!(outro.ensinadas.lista().collect::<Vec<_>>(), ["voce"]);
    outro.ensinadas.esquecer("voce").unwrap();
    motor.ensinadas.recarregar();
    assert_eq!(digita(&motor, "voce viu"), "você viu");
    fs::remove_dir_all(arquivo.parent().unwrap()).unwrap();
}

#[test]
fn balao_espera_a_palavra_acabar() {
    let motor = Motor::abrir(None);
    for comeco in ["celul", "amanh", "obrig", "traba", "pesso"] {
        assert!(motor.avaliar(comeco, false).incompleta, "{comeco}");
    }
    for errada in ["celualr", "nao", "voce", "tambem", "entao", "obrigdo"] {
        assert!(!motor.avaliar(errada, false).incompleta, "{errada}");
    }
}

#[test]
fn desfazer_uma_vez_nao_ensina() {
    let mut motor = Motor::abrir(None);
    assert!(!motor.desfeita("atalizo", "atualizo"));
    assert!(!motor.avaliar("atalizo", false).existe, "um apagar sem querer não pode calar o corretor");
    assert!(motor.desfeita("Atalizo", "Atualizo"), "na segunda vez é de propósito");
    assert!(motor.avaliar("atalizo", false).existe);
}

#[test]
fn desfazer_so_o_acento_nunca_ensina() {
    let mut motor = Motor::abrir(None);
    for _ in 0..3 {
        assert!(!motor.desfeita("nao", "não"));
        assert!(!motor.desfeita("Voce", "Você"));
    }
    assert_eq!(digita(&motor, "eu nao sei"), "eu não sei");
}

#[test]
fn esquece_o_que_so_faltava_acento() {
    let mut motor = Motor::abrir(None);
    for palavra in ["nao", "voce", "playstore"] {
        motor.ensinadas.ensinar(palavra).unwrap();
    }
    motor.esquece_sem_acento().unwrap();
    assert_eq!(motor.ensinadas.lista().collect::<Vec<_>>(), ["playstore"]);
}

#[test]
fn lembra_do_conserto() {
    let mut motor = Motor::abrir(None);
    assert!(motor.aprende("larhcer", "falei com o Larcher"));
    assert!(motor.aprende("cnpg", "o CNPJ"));
    assert!(motor.aprende("Quexk", "Quero"), "a maiúscula do começo da frase não é da palavra");
    assert_eq!(digita(&motor, "o larhcer tem cnpg quexk"), "o Larcher tem CNPJ quero");
    assert_eq!(digita(&motor, "Larhcer veio"), "Larcher veio");
    assert!(motor.aprende("larhcer", "o larcher"), "o conserto mais novo vale");
    assert!(motor.avaliar("larhcer", false).aprendida);
    assert!(!motor.aprende("larcher", "o larchera"), "quem entra num conserto está certa");
    assert_eq!(motor.recusa("o Larhcer", true), Some(true), "excluiu na barra");
    assert!(!motor.avaliar("larhcer", false).aprendida);
}

/// A IA trocou `velho` por `novo` em `frase`, já corrigida, no lugar do `_`.
fn ia_troca(motor: &mut Motor, frase: &str, velho: &str, novo: &str) -> Option<String> {
    let (antes, depois) = frase.split_once('_').unwrap();
    motor.aprende_da_ia(antes, velho, novo, depois)
}

#[test]
fn lembra_do_que_a_ia_corrigiu() {
    let mut motor = Motor::abrir(None);
    for (frase, velho, novo, digitada, certa) in [
        ("comprei _ ontem", "xilofrego", "xilofone", "o xilofrego novo", "o xilofone novo"),
        ("_ chegou", "Xilofrega", "Xilofona", "a xilofrega veio", "a xilofona veio"),
        ("as _ vieram", "menina", "meninas", "falei com As menina hoje", "falei com As meninas hoje"),
        ("está _ bem agora", "todo", "tudo", "Todo bem com você", "Tudo bem com você"),
        ("vem _ agora", "com migo", "comigo", "fica com migo hoje", "fica comigo hoje"),
        ("fui na festa _ não deu", "mais", "mas", "foi a festa mais não gostei", "foi a festa mas não gostei"),
    ] {
        assert!(ia_troca(&mut motor, frase, velho, novo).is_some(), "{frase}");
        assert_eq!(digita(&motor, digitada), certa);
    }
}

#[test]
fn a_ia_nao_ensina_a_trocar_palavra_que_existe_em_qualquer_frase() {
    let mut motor = Motor::abrir(None);
    ia_troca(&mut motor, "eu queria _ não deu", "mais", "mas");
    ia_troca(&mut motor, "foi embora _ estava triste", "por que", "porque");
    ia_troca(&mut motor, "as _ vieram", "menina", "meninas");
    for certa in ["eu queria mais dinheiro", "quero mais", "por que você foi", "a menina chegou", "não quero mais não"]
    {
        assert_eq!(digita(&motor, certa), certa);
    }
    assert_eq!(ia_troca(&mut motor, "_", "mais", "mas"), None, "sem vizinha não dá para saber");
    assert_eq!(ia_troca(&mut motor, "queria _", "mais", "mas"), None, "'queria mais' é comum");
    assert_eq!(ia_troca(&mut motor, "o _ dele", "xilofrego", "x1"), None, "não é palavra");
}

#[test]
fn apagar_duas_vezes_tira_do_aprendizado() {
    let mut motor = Motor::abrir(None);
    ia_troca(&mut motor, "o _ dele", "xilofrego", "xilofone");
    ia_troca(&mut motor, "as _ vieram", "menina", "meninas");
    assert_eq!(motor.recusa("vi a menina", false), None, "não foi conserto");
    for (digitada, trocada) in [("o xilofrego ", "o xilofone "), ("as menina ", "as meninas ")] {
        assert_eq!(motor.recusa(digitada.trim_end(), false), Some(false));
        assert_eq!(digita(&motor, digitada), trocada, "a primeira pode ter sido sem querer");
        assert_eq!(motor.recusa(digitada.trim_end(), false), Some(true));
        assert_eq!(motor.recusa(digitada.trim_end(), false), None);
    }
    assert!(!motor.avaliar("xilofrego", false).aprendida);
    assert_eq!(motor.consertos.lista().count(), 0);

    assert_eq!(ia_troca(&mut motor, "o _ dele", "xilofrego", "xilofone"), None, "a IA não ensina de novo");
    assert!(motor.filtrar("o xilofrego dele", "o xilofone dele", &[]).trocas.is_empty(), "nem troca");
    assert!(motor.filtrar("vi as menina hoje", "vi as meninas hoje", &[]).trocas.is_empty());
    assert!(motor.aprende("xilofrego", "o xilofone"), "a pessoa pode ensinar de novo");
    assert!(motor.avaliar("xilofrego", false).aprendida);
}

#[test]
fn desfazer_a_ia_esquece_o_que_ela_ensinou() {
    let mut motor = Motor::abrir(None);
    let errada = ia_troca(&mut motor, "as _ vieram", "menina", "meninas").unwrap();
    motor.consertos.esquecer(&errada).unwrap();
    assert_eq!(digita(&motor, "as menina vieram"), "as menina vieram");
    assert!(ia_troca(&mut motor, "as _ vieram", "menina", "meninas").is_some(), "não é recusa");
}

#[test]
fn nao_aprende_o_que_nao_e_conserto() {
    let mut motor = Motor::abrir(None);
    for (apagada, no_lugar, por_que) in [
        ("casa", "a caixa", "casa existe"),
        ("blz", "beleza", "gíria conhecida"),
        ("obrigadao", "valeu", "mudou de ideia"),
        ("nao", "nada", "ele já põe o acento"),
        ("minhacasa", "minha", "só tirou o fim, que vem depois"),
        ("fa", "fala", "curta demais"),
        ("fazre", "fazre", "ficou igual"),
        ("fazre", "faz3", "não é palavra"),
    ] {
        assert!(!motor.aprende(apagada, no_lugar), "{por_que}");
    }
    assert_eq!(motor.consertos.lista().count(), 0);
}

#[test]
fn conserto_fica_gravado_ao_lado_das_ensinadas() {
    let pasta = env::temp_dir().join(format!("tecla-certa-consertos-{}", process::id()));
    let arquivo = pasta.join("palavras.txt");
    assert!(Motor::abrir(Some(&arquivo)).aprende("larhcer", "o Larcher"));
    let motor = Motor::abrir(Some(&arquivo));
    assert_eq!(motor.consertos.lista().collect::<Vec<_>>(), [("larhcer", "Larcher")]);
    for saiu in [false, true] {
        assert_eq!(Motor::abrir(Some(&arquivo)).recusa("o larhcer", false), Some(saiu), "a conta não recomeça");
    }
    assert_eq!(Motor::abrir(Some(&arquivo)).consertos.lista().count(), 0);
    fs::remove_dir_all(pasta).unwrap();
}

// Avisa o corretor em que programa a pessoa está: só o nome e o número do processo, nunca o que há na janela.
const CORRETOR = "com.larchertech.teclacerta";
let vigiando = false, avisado = 0;

function avisa(janela) {
    callDBus(CORRETOR, "/", CORRETOR, "janela",
             janela ? String(janela.resourceClass) : "", janela ? String(janela.pid) : "", vigia);
}

// Há programas que não contam o que se seleciona com o mouse. Só neles, o corretor fica sabendo que o mouse se mexeu.
function vigia(sim) {
    if (sim !== vigiando) {
        vigiando = sim;
        workspace.cursorPosChanged[sim ? "connect" : "disconnect"](mexeu);
    }
}

function mexeu() {
    if (Date.now() - avisado > 200) {
        avisado = Date.now();
        callDBus(CORRETOR, "/", CORRETOR, "mouse");
    }
}

workspace.windowActivated.connect(avisa);
avisa(workspace.activeWindow);

fn main() {
    let opcoes = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/janela.slint", opcoes).expect("janela.slint");
}

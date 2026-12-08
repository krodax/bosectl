fn main() {
    // "qt" draws the widgets with the desktop's Qt style (Breeze on Plasma)
    let config = slint_build::CompilerConfiguration::new().with_style("qt".into());
    slint_build::compile_with_config("ui/settings.slint", config).expect("ui/settings.slint");
}

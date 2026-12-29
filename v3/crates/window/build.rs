//! Turns ui/*.slint into Rust code.
fn main() {
    let style = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", style).expect("the window");
}

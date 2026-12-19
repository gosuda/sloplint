pub fn render(value: &str) -> String {
    format(value)
}
fn format(value: &str) -> String {
    value.to_owned()
}
fn sink<T>(item: T) {}
pub fn outer(seed: &str) {
    let render = |value: &str| format(seed);
    let held = || sink(render);
    let _again = held;
}

pub fn greet(n: &str) -> String {
    return render_greeting(n);
}

fn render_greeting(n: &str) -> String {
    return n.to_string();
}

fn log_line(n: &str) -> String {
    return render_log_line(n);
}

static LOG_LINE: fn(&str) -> String = log_line;
